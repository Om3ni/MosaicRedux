#![cfg(test)]
//! Slice 2.1 through the real binary and the real pipe: the claim, the pipe's security, the
//! handshake, and every malformed or hostile input the switchboard must survive.

mod common;

use std::ffi::OsStr;
use std::fs;
use std::process::{Command, Stdio};

use common::{Overwatch, remove_install, scratch_install, scratch_memoir, serve};
use conan_dlo::daemon::StartReport;
use conan_dlo::os::security;
use conan_dlo::watchkeeper::Orders;
use conan_dlo::protocol::Snapshot;
use mosaic_core::conduit::client::{Client, open_pipe};
use mosaic_core::conduit::frame::{Frame, read_frame};
use mosaic_core::conduit::{AnyOverwatchMessage, MAX_MESSAGE_BYTES, OverwatchMessage, Outcome, Role, code};
use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, BufReader, ReadHalf, WriteHalf};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient, ServerOptions};

type Raw = (BufReader<ReadHalf<NamedPipeClient>>, WriteHalf<NamedPipeClient>);

/// Opens the pipe the way the real client does (`open_pipe`), then says nothing, so a test
/// controls every byte.
async fn raw(pipe: &OsStr) -> Raw {
    let (read, write) = tokio::io::split(open_pipe(pipe).await.expect("open the pipe"));
    (BufReader::new(read), write)
}

async fn send_bytes(raw: &mut Raw, bytes: &[u8]) {
    raw.1.write_all(bytes).await.expect("write");
    raw.1.flush().await.expect("flush");
}

/// The next message, or None once the Overwatch has closed the connection.
async fn next(raw: &mut Raw) -> Option<AnyOverwatchMessage> {
    match read_frame(&mut raw.0, MAX_MESSAGE_BYTES).await {
        Ok(Frame::Line(line)) => Some(serde_json::from_slice(&line).expect("an Overwatch message")),
        Ok(Frame::Closed) | Err(_) => None,
        Ok(Frame::TooLarge) => panic!("the Overwatch sent an oversized message"),
    }
}

fn hello(version: u32) -> Vec<u8> {
    let mut line =
        serde_json::to_vec(&json!({"type": "hello", "client": "test", "role": "operator", "protocol_version": version}))
            .expect("hello");
    line.push(b'\n');
    line
}

fn refused_code(message: Option<AnyOverwatchMessage>) -> String {
    match message {
        Some(OverwatchMessage::Refused { error }) => error.code,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn a_second_overwatch_for_the_same_install_is_refused_even_through_a_junction() {
    let overwatch = Overwatch::start();
    let second = serve(&overwatch.install).output().expect("run a second serve");
    assert_eq!(second.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&second.stderr).contains("error[overwatch_already_running]"));
    // Its one line on stdout is the refusal, typed, for whoever started it (a GUI's shell).
    let stdout = String::from_utf8_lossy(&second.stdout);
    assert_eq!(stdout.lines().count(), 1, "one report: {stdout:?}");
    match serde_json::from_str::<StartReport>(stdout.trim()).expect("a start report") {
        StartReport::Refused(error) => assert_eq!(error.code, "overwatch_already_running"),
        serving => panic!("a second Overwatch served: {serving:?}"),
    }

    let alias = overwatch.install.with_file_name(format!(
        "{}-alias",
        overwatch.install.file_name().expect("name").to_string_lossy()
    ));
    let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&alias).arg(&overwatch.install).stdout(Stdio::null()).status();
    assert!(made.expect("run mklink").success(), "create the test junction");
    let through_alias = serve(&alias).output();
    fs::remove_dir(&alias).expect("remove the test junction");
    let through_alias = through_alias.expect("run serve through the junction");
    assert_eq!(through_alias.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&through_alias.stderr).contains("error[overwatch_already_running]"));
}

#[test]
fn a_killed_overwatch_releases_its_claim() {
    let mut first = Overwatch::start();
    first.kill();
    // The second borrows the install; the first still owns it and removes it last.
    let second = Overwatch::start_at(first.install.clone());
    assert!(!second.pipe.is_empty());
}

#[tokio::test]
async fn the_welcome_carries_the_snapshot_and_the_state_is_unknown_until_reckoned() {
    let overwatch = Overwatch::start();
    let (mut client, welcome) =
        Client::connect(&overwatch.pipe, "test", Role::Operator).await.expect("connect and say hello");
    assert_eq!(welcome.protocol_version, 2);
    let mut snapshot = welcome.snapshot;
    assert_eq!(snapshot["overwatch"]["pid"], json!(overwatch.child.id()));
    let install = conan_dlo::install::Install::open(&overwatch.install).expect("open install");
    assert_eq!(snapshot["install"], json!(install.root().display().to_string()));
    // Before the first reckoning the state is Unknown, never Stopped; after it, with no server
    // in the install, it's Stopped.
    while snapshot["state"] == json!("unknown") {
        assert_eq!(snapshot["reason"], json!("reconciling"));
        snapshot = client.next_event().await.expect("the next snapshot").1;
    }
    assert_eq!(snapshot["state"], json!("stopped"));
}

#[tokio::test]
async fn an_observer_may_ask_for_status_but_not_command() {
    let overwatch = Overwatch::start();
    let (mut client, _) = Client::connect(&overwatch.pipe, "hub", Role::Observer).await.expect("connect");
    assert!(client.call("snapshot", Value::Null).await.expect("snapshot")["state"].is_string());
    let refused = client.call("stop", Value::Null).await.expect_err("an observer can't command");
    assert_eq!(refused.code, code::OBSERVER_CANNOT_COMMAND);
    // The refusal doesn't end the connection.
    assert!(client.call("snapshot", Value::Null).await.is_ok());

    let (mut operator, _) = Client::connect(&overwatch.pipe, "cli", Role::Operator).await.expect("connect");
    assert_eq!(operator.call("reboot", Value::Null).await.expect_err("no such method").code, code::UNKNOWN_METHOD);
    // The same command an observer was refused reaches an operator's Overwatch, which refuses
    // it for its own reason: nothing runs in this install.
    assert_eq!(operator.call("stop", Value::Null).await.expect_err("nothing to stop").code, "not_running");
}

#[tokio::test]
async fn a_wrong_protocol_version_is_refused_and_closed() {
    let overwatch = Overwatch::start();
    let mut pipe = raw(&overwatch.pipe).await;
    send_bytes(&mut pipe, &hello(99)).await;
    let Some(OverwatchMessage::Refused { error }) = next(&mut pipe).await else {
        panic!("expected a refusal");
    };
    assert_eq!(error.code, code::UNSUPPORTED_PROTOCOL_VERSION);
    assert_eq!(error.params.get("requested").map(String::as_str), Some("99"));
    assert_eq!(error.params.get("supported").map(String::as_str), Some("2"));
    assert!(next(&mut pipe).await.is_none(), "the connection is closed");
}

#[tokio::test]
async fn anything_before_hello_is_refused_and_closed() {
    let overwatch = Overwatch::start();
    for first in [&br#"{"type":"request","id":1,"method":"snapshot"}"#[..], b"not json"] {
        let mut pipe = raw(&overwatch.pipe).await;
        send_bytes(&mut pipe, &[first, b"\n"].concat()).await;
        assert_eq!(refused_code(next(&mut pipe).await), code::HANDSHAKE_REQUIRED);
        assert!(next(&mut pipe).await.is_none());
    }
}

#[tokio::test]
async fn a_malformed_message_after_hello_is_answered_and_the_connection_survives() {
    let overwatch = Overwatch::start();
    let mut pipe = raw(&overwatch.pipe).await;
    send_bytes(&mut pipe, &hello(2)).await;
    assert!(matches!(next(&mut pipe).await, Some(OverwatchMessage::Welcome { .. })));
    send_bytes(&mut pipe, b"{\"type\":\"request\",\"id\":4,\"metho\n").await;
    match next(&mut pipe).await {
        Some(OverwatchMessage::Response { id: None, outcome: Outcome::Err(error) }) => {
            assert_eq!(error.code, code::MALFORMED_MESSAGE)
        }
        other => panic!("expected a malformed-message error, got {other:?}"),
    }
    send_bytes(&mut pipe, b"{\"type\":\"request\",\"id\":5,\"method\":\"snapshot\"}\n").await;
    assert!(matches!(
        next(&mut pipe).await,
        Some(OverwatchMessage::Response { id: Some(5), outcome: Outcome::Ok(_) })
    ));
}

#[tokio::test]
async fn an_oversized_message_is_refused_and_closed_before_and_after_hello() {
    let overwatch = Overwatch::start();
    let oversized = [vec![b'x'; MAX_MESSAGE_BYTES + 1], b"\n".to_vec()].concat();
    let mut before = raw(&overwatch.pipe).await;
    send_bytes(&mut before, &oversized).await;
    assert_eq!(refused_code(next(&mut before).await), code::MESSAGE_TOO_LARGE);

    let mut after = raw(&overwatch.pipe).await;
    send_bytes(&mut after, &hello(2)).await;
    assert!(matches!(next(&mut after).await, Some(OverwatchMessage::Welcome { .. })));
    send_bytes(&mut after, &oversized).await;
    assert_eq!(refused_code(next(&mut after).await), code::MESSAGE_TOO_LARGE);
    assert!(next(&mut after).await.is_none());
}

#[tokio::test]
async fn a_hello_arriving_one_byte_at_a_time_is_reassembled() {
    let overwatch = Overwatch::start();
    let mut pipe = raw(&overwatch.pipe).await;
    for byte in hello(2) {
        send_bytes(&mut pipe, &[byte]).await;
    }
    assert!(matches!(next(&mut pipe).await, Some(OverwatchMessage::Welcome { .. })));
}

#[tokio::test]
async fn a_client_lost_mid_message_costs_no_one_else() {
    let overwatch = Overwatch::start();
    let mut lost = raw(&overwatch.pipe).await;
    send_bytes(&mut lost, b"{\"type\":\"hel").await;
    drop(lost);
    let (mut client, _) = Client::connect(&overwatch.pipe, "after", Role::Operator).await.expect("connect");
    assert!(client.call("snapshot", Value::Null).await.is_ok());
}

#[tokio::test]
async fn the_pipe_admits_only_this_user() {
    let overwatch = Overwatch::start();
    let pipe = open_pipe(&overwatch.pipe).await.expect("open the pipe");
    let acl = security::dacl_sddl(&pipe).expect("read the access list");
    let sid = security::current_user_sid().expect("sid");
    // P: inherits nothing. One entry: full access (FA) for this user, no one else.
    assert_eq!(acl, format!("D:P(A;;FA;;;{sid})"));
}

/// `\\.\pipe\x` as a remote client would name it, through the loopback file share, both as
/// Windows normalizes the path and verbatim.
fn via_loopback(pipe: &str) -> [String; 2] {
    let name = pipe.strip_prefix(r"\\.\pipe\").expect("a local pipe name");
    [format!(r"\\localhost\pipe\{name}"), format!(r"\\?\UNC\localhost\pipe\{name}")]
}

/// Remote clients can't reach an Overwatch, for two independent reasons
/// (`docs/evidence/manager-pipe-security.md`): its name, which holds `:` and `/`, can't be
/// addressed over the file share at all, and the switchboard creates its pipe with
/// PIPE_REJECT_REMOTE_CLIENTS. Each is checked against a control that proves the path works.
#[tokio::test(flavor = "multi_thread")]
async fn remote_clients_are_rejected() {
    let overwatch = Overwatch::start();
    let plain = |label: &str| format!(r"\\.\pipe\MosaicTest{label}{}", std::process::id());
    // Control: a plain-named pipe that accepts remote clients is reachable both ways.
    // Tokio rejects remote clients by default, so the control turns it off explicitly.
    // One control per path: each connection takes the instance it reached.
    for form in 0..2 {
        let name = plain(&format!("Control{form}-"));
        let control =
            ServerOptions::new().reject_remote_clients(false).create(&name).expect("control pipe");
        let path = &via_loopback(&name)[form];
        let reached = ClientOptions::new().open(path);
        assert!(reached.is_ok(), "{path} must reach a remote-accepting pipe: {reached:?}");
        drop(control);
    }

    // The flag: the real switchboard under a plain name, so only the flag can refuse.
    let scratch = scratch_install("flagged");
    let flagged =
        conan_dlo::switchboard::Switchboard::open(OsStr::new(&plain("Flagged")), scratch_memoir(&scratch)).expect("switchboard");
    let bulletin = conan_dlo::bulletin::Bulletin::new(Snapshot::opening("test".into()));
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(flagged.run(bulletin.subscribe(), Orders::unheard(), async move {
        let _ = stopped.await;
    }));
    for path in via_loopback(&plain("Flagged")) {
        assert!(ClientOptions::new().open(&path).is_err(), "{path} must be rejected as remote");
    }
    assert!(ClientOptions::new().open(plain("Flagged")).is_ok(), "the same pipe stays open to local clients");
    let _ = stop.send(());
    serving.await.expect("switchboard task").expect("switchboard");
    remove_install(&scratch);

    // The Overwatch's own pipe can't even be addressed remotely.
    for path in via_loopback(&overwatch.pipe.to_string_lossy()) {
        assert!(ClientOptions::new().open(&path).is_err(), "{path} must not reach the Overwatch");
    }
}

#[tokio::test]
async fn a_client_beyond_the_limit_is_told_the_overwatch_is_busy() {
    let overwatch = Overwatch::start();
    let mut held = Vec::new();
    for n in 0..conan_dlo::switchboard::MAX_CLIENTS {
        held.push(Client::connect(&overwatch.pipe, &format!("client {n}"), Role::Observer).await.expect("connect"));
    }
    let busy = Client::connect(&overwatch.pipe, "one too many", Role::Observer).await.err().expect("refused");
    assert_eq!(busy.code, code::OVERWATCH_BUSY);
}

#[tokio::test]
async fn silent_connections_lose_their_slots_at_the_handshake_deadline() {
    let overwatch = Overwatch::start();
    // Sixteen connections that never say hello hold every slot.
    let mut silent: Vec<Raw> = Vec::new();
    for _ in 0..conan_dlo::switchboard::MAX_CLIENTS {
        silent.push(raw(&overwatch.pipe).await);
    }
    let busy = Client::connect(&overwatch.pipe, "real", Role::Operator).await.err().expect("refused while held");
    assert_eq!(busy.code, code::OVERWATCH_BUSY);

    // Each is refused at the deadline and closed, so its slot goes back.
    for pipe in &mut silent {
        let Some(OverwatchMessage::Refused { error }) = next(pipe).await else {
            panic!("expected the handshake refusal");
        };
        assert_eq!(error.code, code::HANDSHAKE_TIMED_OUT);
        assert_eq!(
            error.params.get("deadline_ms").map(String::as_str),
            Some(conan_dlo::switchboard::HANDSHAKE_DEADLINE.as_millis().to_string().as_str())
        );
        assert!(next(pipe).await.is_none(), "the connection is closed");
    }

    // A real client gets in. The slot is released a moment after the refusal is written,
    // so a bounded retry covers that window.
    let mut attempts = 0;
    let connected = loop {
        match Client::connect(&overwatch.pipe, "real", Role::Operator).await {
            Ok(connected) => break connected,
            Err(error) if error.code == code::OVERWATCH_BUSY && attempts < 1_000 => {
                attempts += 1;
                tokio::time::sleep(std::time::Duration::from_millis(1)).await;
            }
            Err(error) => panic!("a real client should get in once the silent ones are gone: {error:?}"),
        }
    };
    assert!(connected.1.snapshot["state"].is_string());
}

#[tokio::test]
async fn an_overwatch_refuses_a_pipe_name_another_process_already_holds() {
    let install = scratch_install("serve");
    let pipe = conan_dlo::install::Install::open(&install).expect("open").overwatch_pipe_name().expect("pipe name");
    let squatter = ServerOptions::new().create(&pipe).expect("squat the name");
    let refused = serve(&install).output().expect("run serve");
    drop(squatter);
    remove_install(&install);
    assert_eq!(refused.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&refused.stderr).contains("error[pipe_unavailable]"), "{refused:?}");
}
