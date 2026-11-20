#![cfg(test)]
//! Step A4.2b through the real binary, offline: the update check refuses a SteamCMD that isn't
//! Valve's and says so, never "up to date"; a second ask joins the check running; an install
//! Steam didn't make isn't checked at the Overwatch's start. What a real check reads from Steam
//! is the live proof's (`docs/evidence/`). Every Overwatch keeps its records in a scratch
//! `LOCALAPPDATA`.

mod common;
mod helm;
mod stage;

use std::fs;

use common::{Overwatch, remove_install, scratch_install};
use helm::{connect, journal_events, quarters, settle, state_is};
use serde_json::Value;

#[tokio::test]
async fn a_steamcmd_that_isnt_valve_s_is_never_run_and_the_check_says_it_failed() {
    let root = scratch_install("quartermaster");
    let overwatch = Overwatch::start_at(root.clone());
    let (mut client, first) = connect(&overwatch).await;
    let stopped = settle(&mut client, first, state_is("stopped")).await;
    assert_eq!(stopped["build"]["installed"], Value::Null, "no Steam manifest");
    assert_eq!(stopped["build"]["checked_at"], Value::Null, "an install Steam didn't make isn't checked at start");

    // A planted, unsigned program where the install's SteamCMD goes.
    let program = quarters(&root).join(r"steamcmd\steamcmd.exe");
    fs::create_dir_all(program.parent().expect("folder")).expect("folder");
    fs::write(&program, b"MZ not signed").expect("plant");
    let asked = client.call("check_updates", Value::Null).await.expect("asked");
    assert_eq!(asked["joined"], Value::Bool(false));
    let again = client.call("check_updates", Value::Null).await.expect("asked again");
    let seen = helm::snapshot(&mut client).await;
    let failed = settle(&mut client, seen, |seen| !seen["build"]["checked_at"].is_null()).await;
    let problem = failed["build"]["check_problem"].as_str().expect("a problem");
    assert!(problem.contains("trust"), "{problem}");
    assert_eq!(failed["build"]["latest"], Value::Null);
    assert_eq!(failed["build"]["update_found"], Value::Bool(false));
    let events = journal_events(&root);
    assert!(events.contains(&"update_check_failed".to_string()), "{events:?}");
    // The second ask either joined the first or, if the first had already ended, ran its own:
    // never two at once.
    let started = events.iter().filter(|event| *event == "update_check_started").count();
    assert_eq!(started, if again["joined"] == Value::Bool(true) { 1 } else { 2 });
    drop(overwatch);
    remove_install(&root);
}
