//! Running short external programs with a time limit.

use std::io::{self, Read};
use std::process::{Child, Command, Output, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// Run `cmd` with stdin closed, capturing stdout and stderr, for at most `limit`.
///
/// Returns `Ok(None)` when the program, or a child of it still holding its output,
/// runs past the limit; the program is then killed and reaped. Output is drained
/// while the program runs, so a large output cannot fill the pipe and stall it.
///
/// # Errors
/// When the program cannot be started.
pub fn run_with_timeout(cmd: &mut Command, limit: Duration) -> io::Result<Option<Output>> {
    run_with_input(cmd, None, limit)
}

/// Like [`run_with_timeout`], with `input` written to the program's stdin, which
/// is then closed so the program knows the input is complete.
///
/// # Errors
/// When the program cannot be started.
pub fn run_with_input(
    cmd: &mut Command,
    input: Option<&[u8]>,
    limit: Duration,
) -> io::Result<Option<Output>> {
    use std::io::Write;
    let deadline = Instant::now() + limit;
    let mut child = cmd
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        // A program that exits without reading is not an error here: its output says why.
        let _ = stdin.write_all(input);
    }
    // Readers run on their own threads: a background grandchild may keep the pipes
    // open forever, so they are awaited only until the deadline, then left behind.
    let stdout = drain(child.stdout.take());
    let stderr = drain(child.stderr.take());
    let Some(status) = wait_until(&mut child, deadline)? else {
        return Ok(None);
    };
    let remaining = || deadline.saturating_duration_since(Instant::now());
    let (Ok(stdout), Ok(stderr)) = (
        stdout.recv_timeout(remaining()),
        stderr.recv_timeout(remaining()),
    ) else {
        return Ok(None);
    };
    Ok(Some(Output {
        status,
        stdout,
        stderr,
    }))
}

fn drain(pipe: Option<impl Read + Send + 'static>) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        let _ = tx.send(buf);
    });
    rx
}

fn wait_until(
    child: &mut Child,
    deadline: Instant,
) -> io::Result<Option<std::process::ExitStatus>> {
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
