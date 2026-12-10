use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;

/// Where a long setup step is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub enum TaskState {
    Running,
    Done,
    Failed,
    /// GitHub refused: the person's account cannot read that repository.
    NoAccess,
}

/// A long setup step, as the UI shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(ts_rs::TS)]
#[ts(export)]
pub struct Task {
    pub state: TaskState,
    /// 0..=100 while downloading; none while waiting on something without progress.
    pub progress: Option<u8>,
    /// What is happening, or what went wrong, in plain words.
    pub message: String,
}

#[derive(Default)]
pub(super) struct TaskRegistry {
    tasks: Mutex<HashMap<String, Task>>,
}

impl TaskRegistry {
    pub fn start(&self, key: &str, task: Task) -> bool {
        let mut tasks = self.tasks.lock().unwrap();
        if tasks
            .get(key)
            .is_some_and(|t| t.state == TaskState::Running)
        {
            return false;
        }
        tasks.insert(key.to_string(), task);
        true
    }

    pub fn update(&self, key: &str, task: Task) {
        self.tasks.lock().unwrap().insert(key.to_string(), task);
    }

    pub fn snapshot(&self) -> HashMap<String, Task> {
        self.tasks.lock().unwrap().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::setup::{finished, running};
    use std::sync::{Arc, Barrier};

    #[test]
    fn concurrent_starts_claim_a_task_once_and_allow_retry_after_failure() {
        let tasks = Arc::new(TaskRegistry::default());
        let barrier = Arc::new(Barrier::new(8));
        #[expect(
            clippy::needless_collect,
            reason = "Spawn all workers before waiting at the barrier"
        )]
        let workers: Vec<_> = (0..8)
            .map(|_| {
                let tasks = tasks.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    tasks.start("community:19.0", running(Some(0), "Downloading…"))
                })
            })
            .collect();
        let started = workers
            .into_iter()
            .map(|w| w.join().unwrap())
            .filter(|started| *started)
            .count();
        assert_eq!(started, 1);
        tasks.update("community:19.0", finished(TaskState::Failed, "Offline"));
        assert!(tasks.start("community:19.0", running(Some(0), "Retrying…")));
        assert!(tasks.start("community:18.0", running(Some(0), "Downloading…")));
    }
}
