//! The refit: what a start's update stage does, decided from the check, and whether it did it
//! (`conan-automation.md`, A4.2c's contract, items 1–4). Pure: the facts come in, the decision
//! goes out; reading Steam, running SteamCMD and taking the snapshot happen at the edges.

use crate::papers::{ServerBuild, WorkshopItem};
use crate::workshop::Published;

/// The `StateFlags` of a complete install (`papers`).
pub const COMPLETE: u32 = 4;

/// What the check found: the branch's latest server build, and Steam's word on each Workshop
/// line's item. Either may have failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Survey {
    pub server_latest: Result<String, String>,
    pub workshop: Result<Vec<Published>, String>,
}

/// One SteamCMD run's worth of work. Kept in the start's record (`ledger::RefitRecord`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    /// The server build to update to; None when the installed one is the latest.
    pub server: Option<String>,
    /// Every Workshop line's item Steam has, downloaded with `validate` (item 1).
    pub workshop: Vec<String>,
    /// The content each of those must have afterwards, for `verify`.
    pub expected: Vec<(String, String)>,
    /// Something new was found: a newer build, or an item whose content differs or is missing.
    /// Only then is a snapshot taken (item 2).
    pub found: bool,
    /// Lines Steam says it doesn't have (item 3): a warning each, never a refusal.
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// The check failed: the start goes ahead on the installed build and mods (amendment of
    /// 2026-11-18, item 4), with why.
    CheckFailed(String),
    /// Nothing to download: no newer build and no Workshop lines.
    Nothing,
    Run(Plan),
}

/// Decides the update stage. `lines`: the Workshop ids of `modlist.txt`'s lines, in order.
/// `fresh`: the install is laid and has no server yet, so the branch's latest build is downloaded
/// whatever the manifest says (`build-plan.md`, amendment of 2026-12-24).
pub fn decide(installed: Option<&ServerBuild>, lines: &[String], installed_items: &[WorkshopItem], survey: &Survey, fresh: bool) -> Decision {
    let latest = match &survey.server_latest {
        Ok(latest) => latest,
        Err(why) => return Decision::CheckFailed(format!("the server check failed: {why}")),
    };
    let published = match &survey.workshop {
        Ok(published) => published,
        Err(why) => return Decision::CheckFailed(format!("the Workshop check failed: {why}")),
    };
    // An install Steam's manifest doesn't record isn't compared, and isn't updated.
    let server = if fresh { Some(latest.clone()) } else { installed.filter(|have| &have.build != latest).map(|_| latest.clone()) };
    let mut plan = Plan { found: server.is_some(), server, workshop: Vec::new(), expected: Vec::new(), warnings: Vec::new() };
    for id in lines {
        let Some(content) = published.iter().find(|item| &item.id == id).and_then(|item| item.content.clone()) else {
            plan.warnings.push(format!("Steam has no Workshop item {id}; its line is left as it is"));
            continue;
        };
        let have = installed_items.iter().find(|item| &item.id == id).map(|item| item.manifest.as_str());
        plan.found |= have != Some(content.as_str());
        if !plan.workshop.contains(id) {
            plan.workshop.push(id.clone());
            plan.expected.push((id.clone(), content));
        }
    }
    if plan.server.is_none() && plan.workshop.is_empty() { Decision::Nothing } else { Decision::Run(plan) }
}

/// Whether the install now holds what the plan asked for (item 4). SteamCMD's exit code is
/// never part of this. Returns what didn't match.
pub fn verify(plan: &Plan, server: Option<&ServerBuild>, items: &[WorkshopItem]) -> Result<(), Vec<String>> {
    let mut wrong = Vec::new();
    match (server, &plan.server) {
        (Some(have), Some(wanted)) if &have.build != wanted => wrong.push(format!("the server is build {}, not {wanted}", have.build)),
        (None, Some(wanted)) => wrong.push(format!("Steam's manifest names no server build, not {wanted}")),
        _ => {}
    }
    if let Some(have) = server
        && have.state_flags != Some(COMPLETE)
    {
        wrong.push(format!("the server's install isn't complete (StateFlags {:?})", have.state_flags));
    }
    for (id, content) in &plan.expected {
        match items.iter().find(|item| &item.id == id) {
            Some(item) if &item.manifest == content => {}
            Some(item) => wrong.push(format!("Workshop item {id} has content {}, not {content}", item.manifest)),
            None => wrong.push(format!("Workshop item {id} isn't installed")),
        }
    }
    if wrong.is_empty() { Ok(()) } else { Err(wrong) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(id: &str) -> ServerBuild {
        ServerBuild { build: id.into(), branch: Some("public".into()), state_flags: Some(COMPLETE) }
    }
    fn item(id: &str, manifest: &str) -> WorkshopItem {
        WorkshopItem { id: id.into(), time_updated: 1, manifest: manifest.into() }
    }
    fn published(id: &str, content: Option<&str>) -> Published {
        Published { id: id.into(), content: content.map(str::to_string), title: None, result: if content.is_some() { 1 } else { 9 }, app: Some(440900), picture: None }
    }
    fn survey(latest: &str, items: Vec<Published>) -> Survey {
        Survey { server_latest: Ok(latest.into()), workshop: Ok(items) }
    }
    const LINES: fn() -> Vec<String> = || vec!["11".to_string(), "22".to_string()];

    #[test]
    fn nothing_new_still_validates_every_workshop_line_without_a_snapshot() {
        let decision = decide(Some(&build("100")), &LINES(), &[item("11", "a"), item("22", "b")], &survey("100", vec![published("11", Some("a")), published("22", Some("b"))]), false);
        let Decision::Run(plan) = decision else { panic!("validate runs: {decision:?}") };
        assert_eq!(plan.server, None);
        assert_eq!(plan.workshop, LINES());
        assert!(!plan.found, "a repair, not an update: no slot");
    }

    #[test]
    fn a_newer_build_or_changed_or_missing_content_is_found() {
        let Decision::Run(plan) = decide(Some(&build("100")), &LINES(), &[item("11", "a"), item("22", "b")], &survey("101", vec![published("11", Some("a")), published("22", Some("b"))]), false) else { panic!() };
        assert_eq!((plan.server.as_deref(), plan.found), (Some("101"), true));
        let Decision::Run(plan) = decide(Some(&build("100")), &LINES(), &[item("11", "a")], &survey("100", vec![published("11", Some("a")), published("22", Some("c"))]), false) else { panic!() };
        assert!(plan.found, "item 22 missing");
        assert_eq!(plan.expected, vec![("11".into(), "a".into()), ("22".into(), "c".into())]);
    }

    #[test]
    fn an_item_steam_lacks_is_a_warning_and_a_failed_check_lets_the_start_go_ahead() {
        let Decision::Run(plan) = decide(Some(&build("100")), &LINES(), &[item("11", "a")], &survey("100", vec![published("11", Some("a")), published("22", None)]), false) else { panic!() };
        assert_eq!(plan.workshop, vec!["11".to_string()]);
        assert_eq!(plan.warnings.len(), 1);
        let failed = Survey { server_latest: Err("no answer".into()), workshop: Ok(Vec::new()) };
        assert!(matches!(decide(Some(&build("100")), &LINES(), &[], &failed, false), Decision::CheckFailed(_)));
        let failed = Survey { server_latest: Ok("100".into()), workshop: Err("busy".into()) };
        assert!(matches!(decide(Some(&build("100")), &LINES(), &[], &failed, false), Decision::CheckFailed(_)));
        assert_eq!(decide(Some(&build("100")), &[], &[], &survey("100", Vec::new()), false), Decision::Nothing);
        let Decision::Run(plan) = decide(None, &LINES(), &[], &survey("100", vec![published("11", Some("a")), published("22", Some("b"))]), false) else { panic!() };
        assert_eq!(plan.server, None, "an install Steam didn't make isn't updated");
    }

    #[test]
    fn a_laid_install_downloads_the_whole_server_whatever_its_manifest_says() {
        let Decision::Run(plan) = decide(None, &[], &[], &survey("100", Vec::new()), true) else { panic!("a fresh install runs") };
        assert_eq!((plan.server.as_deref(), plan.found), (Some("100"), true));
        assert_eq!(verify(&plan, None, &[]).expect_err("nothing there yet").len(), 1);
        assert_eq!(verify(&plan, Some(&build("100")), &[]), Ok(()));
    }

    #[test]
    fn only_the_manifests_say_whether_it_worked() {
        let Decision::Run(plan) = decide(Some(&build("100")), &LINES(), &[], &survey("101", vec![published("11", Some("a")), published("22", Some("b"))]), false) else { panic!() };
        assert_eq!(verify(&plan, Some(&build("101")), &[item("11", "a"), item("22", "b")]), Ok(()));
        let wrong = verify(&plan, Some(&build("100")), &[item("11", "a")]).expect_err("not done");
        assert_eq!(wrong.len(), 2, "{wrong:?}");
        let partial = ServerBuild { state_flags: Some(6), ..build("101") };
        assert!(verify(&plan, Some(&partial), &[item("11", "a"), item("22", "b")]).is_err(), "an incomplete install");
    }
}
