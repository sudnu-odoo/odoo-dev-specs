//! Which sessions are in use, by a chat turn or by a command changing them.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tokio::sync::oneshot;

enum Use {
    /// A chat turn, with its cancel switch (taken when cancelling).
    Turn(Option<oneshot::Sender<()>>),
    /// A command deleting, moving or reconfiguring the session.
    Busy,
}

/// Session id -> what is using it. An entry stays until its [`Reservation`] is
/// dropped, which happens also when the holder panics, so a session can never
/// stay locked until restart.
#[derive(Default, Clone)]
pub struct RunningSessions(Arc<Mutex<HashMap<String, Use>>>);

/// Holds sessions reserved by [`RunningSessions::reserve_turn`] or
/// [`RunningSessions::reserve`]; frees them when dropped.
#[must_use = "the sessions are freed as soon as the reservation is dropped"]
pub struct Reservation {
    sessions: RunningSessions,
    ids: Vec<String>,
}

impl RunningSessions {
    /// Reserve a session for a chat turn. Returns the reservation and the signal
    /// [`RunningSessions::cancel`] fires, or `None` when the session is in use.
    pub fn reserve_turn(&self, id: &str) -> Option<(Reservation, oneshot::Receiver<()>)> {
        let (cancel_tx, cancel_rx) = oneshot::channel();
        let mut cancel_tx = Some(cancel_tx);
        let reservation = self.insert(&[id.to_string()], || Use::Turn(cancel_tx.take()))?;
        Some((reservation, cancel_rx))
    }

    /// Reserve all of `ids` at once, or none when one of them is in use.
    pub fn reserve(&self, ids: &[String]) -> Option<Reservation> {
        self.insert(ids, || Use::Busy)
    }

    fn insert(&self, ids: &[String], mut make: impl FnMut() -> Use) -> Option<Reservation> {
        let mut map = self.0.lock().unwrap();
        if ids.iter().any(|id| map.contains_key(id)) {
            return None;
        }
        for id in ids {
            map.insert(id.clone(), make());
        }
        Some(Reservation {
            sessions: self.clone(),
            ids: ids.to_vec(),
        })
    }

    /// Sessions whose assistant is answering, sorted.
    pub fn turns(&self) -> Vec<String> {
        let map = self.0.lock().unwrap();
        let mut ids: Vec<String> = map
            .iter()
            .filter(|(_, using)| matches!(using, Use::Turn(_)))
            .map(|(id, _)| id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// Ask the turn running in `id` to stop. Its entry stays until the turn has
    /// really ended, so a new turn cannot start while the old process shuts down.
    pub fn cancel(&self, id: &str) {
        let cancel = match self.0.lock().unwrap().get_mut(id) {
            Some(Use::Turn(cancel)) => cancel.take(),
            _ => None,
        };
        if let Some(cancel) = cancel {
            let _ = cancel.send(());
        }
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        // A poisoned lock still holds valid data: every write is a single insert/remove.
        let mut map = self
            .sessions
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for id in &self.ids {
            map.remove(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_reserved_session_blocks_a_turn_and_other_reservations() {
        let sessions = RunningSessions::default();
        let held = sessions.reserve(&ids(&["a", "b"])).unwrap();
        assert!(sessions.reserve_turn("a").is_none());
        assert!(sessions.reserve(&ids(&["b", "c"])).is_none());
        // All or nothing: "c" was not left reserved by the failed attempt.
        assert!(sessions.reserve(&ids(&["c"])).is_some());
        drop(held);
        assert!(sessions.reserve_turn("a").is_some());
    }

    #[test]
    fn a_turn_blocks_changes_and_is_listed_until_dropped() {
        let sessions = RunningSessions::default();
        let (turn, _cancel) = sessions.reserve_turn("a").unwrap();
        let _busy = sessions.reserve(&ids(&["b"])).unwrap();
        assert!(sessions.reserve(&ids(&["a"])).is_none());
        assert_eq!(sessions.turns(), ids(&["a"]));
        drop(turn);
        assert!(sessions.turns().is_empty());
        assert!(sessions.reserve(&ids(&["a"])).is_some());
    }

    #[test]
    fn cancel_fires_the_signal_but_keeps_the_session_reserved() {
        let sessions = RunningSessions::default();
        let (_turn, mut cancel) = sessions.reserve_turn("a").unwrap();
        sessions.cancel("a");
        assert!(cancel.try_recv().is_ok());
        assert!(sessions.reserve_turn("a").is_none());
    }

    #[test]
    fn a_panicking_holder_frees_the_session() {
        let sessions = RunningSessions::default();
        let worker = sessions.clone();
        let outcome = std::thread::spawn(move || {
            let _turn = worker.reserve_turn("a").unwrap();
            panic!("turn crashed");
        })
        .join();
        assert!(outcome.is_err());
        assert!(sessions.reserve_turn("a").is_some());
    }
}
