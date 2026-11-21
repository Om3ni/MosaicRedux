//! The install's papers: what Steam recorded about it, read from its own manifests
//! (`docs/evidence/conan-branches-2026-11-19.md` §3). The server build and branch installed, from
//! `steamapps\appmanifest_443030.acf`; the Workshop items installed, from
//! `steamapps\workshop\appworkshop_440900.acf`. Read only: Mosaic never writes Steam's files. A
//! manifest that exists but can't be read is an error, never "nothing installed" (`CLAUDE.md`
//! §4). `LastOwner`, a Steam id, is never read out.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use crate::error::{Code, Error, Result};
use crate::install::Install;
use crate::keyvalues::{self, Value};

/// The server build installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerBuild {
    pub build: String,
    /// The branch the installed build came from (`MountedConfig`'s `BetaKey`); None when the
    /// manifest names none.
    pub branch: Option<String>,
    /// Steam's `StateFlags`: 4 on a complete install (both installs, 2026-11-19); what other
    /// values mean is *verify* (`conan-automation.md`, A4.2c's contract, item 4).
    pub state_flags: Option<u32>,
}

/// A Workshop item installed, as Steam recorded it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkshopItem {
    pub id: String,
    pub time_updated: u64,
    /// The content's manifest id: Steam's `hcontent_file` for the item when it's current.
    pub manifest: String,
}

/// The installed server build; None with no app manifest (an install SteamCMD hasn't made).
pub fn server(install: &Install) -> Result<Option<ServerBuild>> {
    let Some(value) = read(&install.server_manifest())? else { return Ok(None) };
    Ok(Some(server_build(&value).ok_or_else(|| unreadable(&install.server_manifest(), "it names no build"))?))
}

/// The build in an app manifest's text, for the hold's own record of a world's build.
pub fn build_in(text: &str) -> Option<String> {
    keyvalues::parse(text).ok().and_then(|(_, value)| server_build(&value)).map(|build| build.build)
}

fn server_build(value: &Value) -> Option<ServerBuild> {
    let build = value.text(&["buildid"]).filter(|build| !build.is_empty() && build.bytes().all(|byte| byte.is_ascii_digit()))?;
    let branch = value.text(&["MountedConfig", "BetaKey"]).filter(|branch| !branch.is_empty()).map(str::to_string);
    let state_flags = value.text(&["StateFlags"]).and_then(|flags| flags.parse().ok());
    Some(ServerBuild { build: build.to_string(), branch, state_flags })
}

/// The Workshop items installed; none with no Workshop manifest.
pub fn workshop(install: &Install) -> Result<Vec<WorkshopItem>> {
    let path = install.workshop_manifest();
    let Some(value) = read(&path)? else { return Ok(Vec::new()) };
    let Some(items) = value.get("WorkshopItemsInstalled") else { return Ok(Vec::new()) };
    items
        .entries()
        .iter()
        .map(|(id, item)| {
            let time_updated = item.text(&["timeupdated"]).and_then(|time| time.parse().ok());
            let manifest = item.text(&["manifest"]);
            match (time_updated, manifest) {
                (Some(time_updated), Some(manifest)) => Ok(WorkshopItem { id: id.clone(), time_updated, manifest: manifest.to_string() }),
                _ => Err(unreadable(&path, &format!("item {id} lacks its time or manifest"))),
            }
        })
        .collect()
}

/// The `.pak` a Workshop item installed into the install: the one `.pak` in
/// `steamapps\workshop\content\440900\<id>\` (`docs/evidence/conan-mods.md`, update of
/// 2026-11-17: each shipped item is a single `.pak`). None when the folder isn't there; more than
/// one `.pak` is an error, never a guess at which.
pub fn content_pak(install: &Install, id: &str) -> Result<Option<std::path::PathBuf>> {
    let folder = install.root().join("steamapps").join("workshop").join("content").join("440900").join(id);
    let entries = match fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::file(Code::SteamManifestUnreadable, "list", &folder, &error)),
    };
    let mut paks = Vec::new();
    for entry in entries {
        let path = entry.map_err(|error| Error::file(Code::SteamManifestUnreadable, "list", &folder, &error))?.path();
        if path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("pak")) {
            paks.push(path);
        }
    }
    match paks.len() {
        0 => Ok(None),
        1 => Ok(paks.pop()),
        found => Err(Error::new(Code::SteamManifestUnreadable, format!("Workshop item {id} holds {found} .pak files; which one to list isn't guessed")).with("path", folder.display())),
    }
}

fn read(path: &Path) -> Result<Option<Value>> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::file(Code::SteamManifestUnreadable, "read", path, &error)),
    };
    let (_, value) = keyvalues::parse(&text).map_err(|malformed| unreadable(path, &format!("expected {} at byte {}", malformed.expected, malformed.at)))?;
    Ok(Some(value))
}

fn unreadable(path: &Path, why: &str) -> Error {
    Error::new(Code::SteamManifestUnreadable, format!("Steam's manifest {} can't be read: {why}", path.display())).with("path", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The DSL install's app manifest, trimmed, `LastOwner` left out (2026-11-19).
    const APP: &str = "\"AppState\"\n{\n\t\"appid\"\t\t\"443030\"\n\t\"StateFlags\"\t\t\"4\"\n\t\"buildid\"\t\t\"26672347\"\n\t\"TargetBuildID\"\t\t\"26672347\"\n\t\"UserConfig\"\n\t{\n\t\t\"BetaKey\"\t\t\"public\"\n\t}\n\t\"MountedConfig\"\n\t{\n\t\t\"BetaKey\"\t\t\"public\"\n\t}\n}\n";

    fn install(tag: &str) -> (std::path::PathBuf, Install) {
        let root = std::env::temp_dir().join(format!("mosaic-papers-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(r"steamapps\workshop")).expect("layout");
        fs::write(root.join(crate::install::STUB), b"").expect("stub");
        let install = Install::open(&root).expect("open");
        (root, install)
    }

    #[test]
    fn the_installed_build_and_its_branch_are_read_from_the_app_manifest() {
        let (root, install) = install("server");
        assert_eq!(server(&install).expect("none yet"), None, "no manifest: nothing installed by SteamCMD");
        fs::write(install.server_manifest(), APP).expect("manifest");
        assert_eq!(server(&install).expect("read"), Some(ServerBuild { build: "26672347".into(), branch: Some("public".into()), state_flags: Some(4) }));
        assert_eq!(build_in(APP).as_deref(), Some("26672347"));
        fs::write(install.server_manifest(), "\"AppState\" { \"appid\" \"443030\" }").expect("no build");
        assert_eq!(server(&install).expect_err("no build").code(), Code::SteamManifestUnreadable);
        fs::write(install.server_manifest(), "\"AppState\" { \"buildid\" ").expect("torn");
        assert_eq!(server(&install).expect_err("torn").code(), Code::SteamManifestUnreadable, "never read as nothing installed");
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn an_item_s_one_pak_is_found_and_two_are_never_guessed_between() {
        let (root, install) = install("pak");
        assert_eq!(content_pak(&install, "11").expect("none"), None);
        let folder = root.join(r"steamapps\workshop\content\440900\11");
        fs::create_dir_all(&folder).expect("folder");
        fs::write(folder.join("Mod.pak"), b"pak").expect("pak");
        fs::write(folder.join("readme.txt"), b"x").expect("other");
        assert_eq!(content_pak(&install, "11").expect("one"), Some(folder.join("Mod.pak")));
        fs::write(folder.join("Other.pak"), b"pak").expect("second");
        assert_eq!(content_pak(&install, "11").expect_err("two").code(), Code::SteamManifestUnreadable);
        fs::remove_dir_all(root).expect("clean up");
    }

    #[test]
    fn the_workshop_items_are_read_with_their_time_and_manifest() {
        let (root, install) = install("workshop");
        assert!(workshop(&install).expect("none").is_empty());
        let text = "\"AppWorkshop\"\n{\n\t\"appid\"\t\t\"440900\"\n\t\"WorkshopItemsInstalled\"\n\t{\n\t\t\"3721090132\"\n\t\t{\n\t\t\t\"size\"\t\t\"55840139\"\n\t\t\t\"timeupdated\"\t\t\"1793135402\"\n\t\t\t\"manifest\"\t\t\"971376401902372737\"\n\t\t}\n\t}\n}\n";
        fs::write(install.workshop_manifest(), text).expect("manifest");
        assert_eq!(
            workshop(&install).expect("read"),
            vec![WorkshopItem { id: "3721090132".into(), time_updated: 1_793_135_402, manifest: "971376401902372737".into() }]
        );
        fs::write(install.workshop_manifest(), text.replace("\"timeupdated\"\t\t\"1793135402\"\n", "")).expect("lacking");
        assert_eq!(workshop(&install).expect_err("lacking").code(), Code::SteamManifestUnreadable);
        fs::remove_dir_all(root).expect("clean up");
    }
}
