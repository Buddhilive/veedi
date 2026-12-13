use std::path::Path;
use std::time::{Duration, Instant};

use crossbeam_channel::unbounded;
use portable_pty::CommandBuilder;
use veedi::terminal::PtyEvent;
use veedi::terminal::session::PtySession;

fn poll_until<F: FnMut() -> bool>(timeout: Duration, mut pred: F) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if pred() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    pred()
}

#[test]
fn conpty_spawn_and_echo_output() {
    let (evt_tx, _evt_rx) = unbounded();
    let mut cmd = CommandBuilder::new("cmd.exe");
    cmd.args(["/C", "echo", "VEEDI_PTY_OK"]);
    cmd.cwd(Path::new(r"C:\"));

    let session = PtySession::spawn(1, 1, cmd, 24, 80, 1000, evt_tx, None).unwrap();
    let ok = poll_until(Duration::from_secs(5), || {
        session
            .parser()
            .lock()
            .map(|p| p.screen().contents().contains("VEEDI_PTY_OK"))
            .unwrap_or(false)
    });
    assert!(ok, "expected VEEDI_PTY_OK in terminal screen");
}

#[test]
fn conpty_interactive_roundtrip_and_exit_code() {
    let (evt_tx, evt_rx) = unbounded();
    let mut cmd = CommandBuilder::new("cmd.exe");
    cmd.args(["/Q"]);
    cmd.cwd(Path::new(r"C:\"));

    let session = PtySession::spawn(1, 2, cmd, 24, 80, 1000, evt_tx, None).unwrap();
    session.write_bytes(b"echo ROUNDTRIP_123\r\n");

    let saw_output = poll_until(Duration::from_secs(5), || {
        session
            .parser()
            .lock()
            .map(|p| p.screen().contents().contains("ROUNDTRIP_123"))
            .unwrap_or(false)
    });
    assert!(saw_output, "expected ROUNDTRIP_123 in interactive session");

    session.write_bytes(b"exit 7\r\n");
    let mut exit_code = None;
    let exited = poll_until(Duration::from_secs(5), || {
        while let Ok(evt) = evt_rx.try_recv() {
            if let PtyEvent::Exited { code, .. } = evt {
                exit_code = Some(code);
                return true;
            }
        }
        false
    });
    assert!(exited, "expected PtyEvent::Exited");
    assert_eq!(exit_code, Some(7));
}

#[test]
fn conpty_resize_prevents_80_col_wrap() {
    let (evt_tx, _evt_rx) = unbounded();
    let mut cmd = CommandBuilder::new("cmd.exe");
    cmd.args(["/Q"]);
    cmd.cwd(Path::new(r"C:\"));

    let mut session = PtySession::spawn(1, 3, cmd, 24, 80, 1000, evt_tx, None).unwrap();
    session.resize(40, 130);
    assert_eq!(session.size(), (40, 130));

    let long_marker = "X".repeat(100);
    session.write_bytes(format!("echo {long_marker}\r\n").as_bytes());

    let unwrapped = poll_until(Duration::from_secs(5), || {
        session
            .parser()
            .lock()
            .map(|p| p.screen().contents().contains(&long_marker))
            .unwrap_or(false)
    });
    session.write_bytes(b"exit\r\n");
    assert!(unwrapped, "expected 100-char line without 80-col wrap");
}

#[test]
fn conpty_job_object_terminates_long_running_child() {
    let (evt_tx, evt_rx) = unbounded();
    let mut cmd = CommandBuilder::new("cmd.exe");
    cmd.args(["/C", "ping", "-n", "60", "127.0.0.1"]);
    cmd.cwd(Path::new(r"C:\"));

    let mut session = PtySession::spawn(1, 4, cmd, 24, 80, 100, evt_tx, None).unwrap();
    std::thread::sleep(Duration::from_millis(150));

    let started = Instant::now();
    session.shutdown();

    let exited = poll_until(Duration::from_secs(3), || {
        while let Ok(evt) = evt_rx.try_recv() {
            if matches!(evt, PtyEvent::Exited { .. }) {
                return true;
            }
        }
        false
    });
    assert!(exited, "JobObject shutdown should terminate child promptly");
    assert!(started.elapsed() < Duration::from_secs(3));
}
