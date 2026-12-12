use std::process::Command;
use std::time::{Duration, Instant};

use odoo_runtime::process::run_with_timeout;

#[test]
fn large_output_is_read_while_the_child_runs() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "head -c 200000 /dev/zero; echo err >&2"]);
    let started = Instant::now();
    let out = run_with_timeout(&mut cmd, Duration::from_secs(5))
        .unwrap()
        .expect("finished in time");
    assert!(started.elapsed() < Duration::from_secs(4));
    assert!(out.status.success());
    assert_eq!(out.stdout.len(), 200_000);
    assert_eq!(out.stderr, b"err\n");
}

#[test]
fn a_child_past_the_limit_is_killed_and_reaped() {
    let mut cmd = Command::new("sleep");
    cmd.arg("30");
    let started = Instant::now();
    let out = run_with_timeout(&mut cmd, Duration::from_millis(200)).unwrap();
    assert!(out.is_none());
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn a_grandchild_holding_the_pipes_does_not_block_the_timeout() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "sleep 30 & sleep 30"]);
    let started = Instant::now();
    let out = run_with_timeout(&mut cmd, Duration::from_millis(200)).unwrap();
    assert!(out.is_none());
    assert!(started.elapsed() < Duration::from_secs(5));
}
