//! Bearings: where every part of one install is, and whether it's there, for Home's "Setup &
//! paths" box (`build-plan.md`, amendment of 2026-12-24, item 1), in the old launcher's shape.
//! Reads only. A place that can't be looked at says why; it's never shown as absent.

use std::path::PathBuf;

use crate::install::Install;
use crate::quarters::Quarters;

/// One place, by what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bearing {
    pub name: &'static str,
    pub path: PathBuf,
}

/// What is at a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    Present,
    Absent,
    Unreadable(String),
}

/// Every place the box shows, in its order. Pure: the paths only.
pub fn chart(install: &Install, quarters: &Quarters) -> Vec<Bearing> {
    vec![
        Bearing { name: "Server", path: install.server() },
        Bearing { name: "SteamCMD", path: crate::steamcmd::program(quarters) },
        Bearing { name: "Workshop", path: install.root().join("steamapps").join("workshop").join("content").join(crate::workshop::CONAN_APP.to_string()) },
        Bearing { name: "Settings", path: crate::charter::file_path(install, "ServerSettings.ini") },
        Bearing { name: "Mod list", path: install.modlist() },
        Bearing { name: "World", path: install.world() },
    ]
}

/// Whether each place is there. Touches the disk.
pub fn look(bearings: &[Bearing]) -> Vec<(Bearing, Found)> {
    bearings
        .iter()
        .map(|bearing| {
            let found = match bearing.path.try_exists() {
                Ok(true) => Found::Present,
                Ok(false) => Found::Absent,
                Err(error) => Found::Unreadable(error.to_string()),
            };
            (bearing.clone(), found)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_box_names_every_place_and_says_what_is_there() {
        let (root, quarters) = Quarters::scratch("bearings");
        let install = Install::at_final_path(root.join("install"));
        let chart = chart(&install, &quarters);
        let names: Vec<&str> = chart.iter().map(|bearing| bearing.name).collect();
        assert_eq!(names, ["Server", "SteamCMD", "Workshop", "Settings", "Mod list", "World"]);
        assert!(chart[2].path.ends_with(r"steamapps\workshop\content\440900"));
        std::fs::create_dir_all(install.saved()).expect("saved");
        std::fs::write(install.world(), b"").expect("world");
        let looked = look(&chart);
        assert_eq!(looked[5].1, Found::Present);
        assert_eq!(looked[0].1, Found::Absent);
        std::fs::remove_dir_all(root).expect("clean up");
    }
}
