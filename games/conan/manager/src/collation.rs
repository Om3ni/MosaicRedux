//! The collation: a raw save of one of the four inis turned into the per-key edits a field makes
//! (`conan-config.md`, the amendment of 2026-11-18, items 1–4). The window sends back the text it
//! was shown (`sent`) and the text as edited; the two are compared key by key, by section, name and
//! which line of that name (a repeated key, such as Engine.ini's `Paths=`, by its occurrence). Each
//! difference is a change, an added key or a key taken out. Anything else, a comment, a header, a
//! blank line, a repeated key added or taken out, is refused, naming the line: the edits are applied
//! to `sent` as the charter would write them, and the result must read item for item as the edited
//! text does. Nothing here touches a file.
//!
//! A secret is shown masked (`CLAUDE.md` §8): a masked value left as it is isn't an edit, and the mask
//! is never written as a value.

use std::collections::{HashMap, HashSet};

use crate::charter::{self, Key};

/// What a password shows in the raw view while it's set.
pub const MASK: &str = "••••••••";

/// One key's edit, in the edited text's terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawEdit {
    /// With its brackets, as the file writes it.
    pub section: String,
    pub name: String,
    /// Which line of `name` in its section, from 0.
    pub at: usize,
    /// What the text shown held there (masked for a secret); None: the key was absent.
    pub sent: Option<String>,
    /// What's wanted; None: take the key out.
    pub value: Option<String>,
    /// The edited text's line, from 1, for a refusal later (a value the key can't take); for a key
    /// taken out, the shown text's line.
    pub line: usize,
}

/// Why a raw save can't be expressed as per-key edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// The edited text's line, from 1; None when the line was taken out.
    pub line: Option<usize>,
    pub why: String,
}

/// `text` with every set password's value masked, every other byte kept.
pub fn masked(text: &str) -> String {
    let mut inside = false;
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\r', '\n']);
        let ending = &line[body.len()..];
        let trimmed = body.trim();
        if trimmed.starts_with('[') {
            inside = true;
        } else if inside
            && !trimmed.starts_with(';')
            && let Some((name, value)) = body.split_once('=')
            && crate::articles::is_secret(name.trim())
            && !value.trim().is_empty()
        {
            out.push_str(&body[..=name.len()]);
            out.push_str(MASK);
            out.push_str(ending);
            continue;
        }
        out.push_str(line);
    }
    out
}

/// One line read as the charter reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    Header(String),
    Entry { section: String, name: String, value: String },
    Other(String),
}

struct Parsed {
    /// Each line's item and its line number, from 1.
    items: Vec<(Item, usize)>,
    /// Each key by (section, name, occurrence), all lower case: its value and line.
    keys: HashMap<(String, String, usize), (String, usize)>,
    /// How many lines name each (section, name), lower case.
    counts: HashMap<(String, String), usize>,
    /// Sections whose header appears more than once, lower case.
    repeated: HashSet<String>,
    /// Every section, lower case.
    sections: HashSet<String>,
}

fn parse(text: &str) -> Parsed {
    let mut parsed = Parsed { items: Vec::new(), keys: HashMap::new(), counts: HashMap::new(), repeated: HashSet::new(), sections: HashSet::new() };
    let mut section: Option<String> = None;
    for (at, line) in text.lines().enumerate() {
        let number = at + 1;
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            let lower = trimmed.to_ascii_lowercase();
            if !parsed.sections.insert(lower.clone()) {
                parsed.repeated.insert(lower);
            }
            section = Some(trimmed.to_string());
            parsed.items.push((Item::Header(trimmed.to_string()), number));
            continue;
        }
        let entry = section.as_ref().filter(|_| !trimmed.starts_with(';')).and_then(|section| trimmed.split_once('=').map(|(name, value)| (section, name.trim(), value.trim())));
        match entry {
            Some((section, name, value)) => {
                let named = (section.to_ascii_lowercase(), name.to_ascii_lowercase());
                let count = parsed.counts.entry(named.clone()).or_insert(0);
                parsed.keys.insert((named.0, named.1, *count), (value.to_string(), number));
                *count += 1;
                parsed.items.push((Item::Entry { section: section.clone(), name: name.to_string(), value: value.to_string() }, number));
            }
            None => parsed.items.push((Item::Other(line.to_string()), number)),
        }
    }
    parsed
}

/// The edits that turn `sent` into `text`, or why they can't.
pub fn collate(sent: &str, text: &str) -> Result<Vec<RawEdit>, Refusal> {
    let before = parse(sent);
    let after = parse(text);
    let mut edits = Vec::new();
    // In the edited text's order, so the first refusal is the first line.
    for (item, line) in &after.items {
        let Item::Entry { section, name, value } = item else { continue };
        let named = (section.to_ascii_lowercase(), name.to_ascii_lowercase());
        let at = occurrence(&after, &named, *line);
        let refuse = |why: String| Refusal { line: Some(*line), why };
        match before.keys.get(&(named.0.clone(), named.1.clone(), at)) {
            Some((old, _)) if old == value => {}
            Some((old, _)) => {
                if value == MASK {
                    return Err(refuse("a hidden password can only be left as it is, or typed anew".into()));
                }
                let name = sent_name(&before, &named, at).unwrap_or_else(|| name.clone());
                edits.push(RawEdit { section: section.clone(), name, at, sent: Some(old.clone()), value: Some(value.clone()), line: *line });
            }
            None => {
                if at > 0 || after.counts.get(&named).copied().unwrap_or(0) > 1 || before.counts.contains_key(&named) {
                    return Err(refuse(format!("{name} is named more than once in {section}: a line of it can be changed, never added")));
                }
                if value == MASK {
                    return Err(refuse("the hidden password's mask isn't a value: type the password".into()));
                }
                edits.push(RawEdit { section: section.clone(), name: name.clone(), at, sent: None, value: Some(value.clone()), line: *line });
            }
        }
    }
    for (item, line) in &before.items {
        let Item::Entry { section, name, value } = item else { continue };
        let named = (section.to_ascii_lowercase(), name.to_ascii_lowercase());
        let at = occurrence(&before, &named, *line);
        if after.keys.contains_key(&(named.0.clone(), named.1.clone(), at)) {
            continue;
        }
        if at > 0 || before.counts.get(&named).copied().unwrap_or(0) > 1 {
            return Err(Refusal { line: None, why: format!("{name} is named more than once in {section}: a line of it can be changed, never taken out") });
        }
        edits.push(RawEdit { section: section.clone(), name: name.clone(), at, sent: Some(value.clone()), value: None, line: *line });
    }
    for edit in &edits {
        let section = edit.section.to_ascii_lowercase();
        let line = edit.value.as_ref().map(|_| edit.line);
        if before.repeated.contains(&section) || after.repeated.contains(&section) {
            return Err(Refusal { line, why: format!("{} appears more than once in this file: a key under it can't be edited here", edit.section) });
        }
        if edit.name.contains(['#', '[', ']']) {
            return Err(Refusal { line, why: format!("{}: a key's name can't hold #, [ or ]", edit.name) });
        }
    }
    // A section new to the file is written only with a key under it.
    for (item, line) in &after.items {
        if let Item::Header(section) = item
            && !before.sections.contains(&section.to_ascii_lowercase())
            && !edits.iter().any(|edit| edit.section.eq_ignore_ascii_case(section))
        {
            return Err(Refusal { line: Some(*line), why: format!("{section} is new and holds no key: add one under it, or take it out") });
        }
    }
    let mut simulated = sent.to_string();
    for edit in &edits {
        let key = Key { file: "", section: &edit.section, name: &edit.name, at: edit.at };
        simulated = match &edit.value {
            Some(value) => charter::with_value(&simulated, key, value),
            None => charter::without(&simulated, key),
        };
    }
    // What the edits can't place as typed: a key added, and a section new to the file, go where the
    // charter puts them. Both are left out of the comparison.
    let added: HashSet<(String, String)> = edits.iter().filter(|edit| edit.sent.is_none()).map(|edit| (edit.section.to_ascii_lowercase(), edit.name.to_ascii_lowercase())).collect();
    let kept = |parsed: Parsed| -> Vec<(Item, usize)> {
        parsed
            .items
            .into_iter()
            .filter(|(item, _)| match item {
                Item::Entry { section, name, .. } => !added.contains(&(section.to_ascii_lowercase(), name.to_ascii_lowercase())),
                Item::Header(section) => before.sections.contains(&section.to_ascii_lowercase()),
                Item::Other(_) => true,
            })
            .collect()
    };
    let simulated = kept(parse(&simulated));
    let wanted = kept(parse(text));
    for at in 0..simulated.len().max(wanted.len()) {
        match (simulated.get(at), wanted.get(at)) {
            (Some((expected, _)), Some((typed, line))) if expected != typed => {
                // Say what happened where it's plain: a line taken out, or one put in.
                if simulated.len() > wanted.len() && simulated.get(at + 1).is_some_and(|(next, _)| next == typed) {
                    return Err(Refusal { line: None, why: format!("«{}» was taken out, and only a key can be", shown(expected)) });
                }
                return Err(Refusal { line: Some(*line), why: "only a key's value can change here, or a key be added or taken out".into() });
            }
            (Some((expected, _)), None) => return Err(Refusal { line: None, why: format!("«{}» was taken out, and only a key can be", shown(expected)) }),
            (None, Some((_, line))) => return Err(Refusal { line: Some(*line), why: "only a key can be added here".into() }),
            _ => {}
        }
    }
    Ok(edits)
}

/// Which line of its name `line` is, in its section.
fn occurrence(parsed: &Parsed, named: &(String, String), line: usize) -> usize {
    parsed
        .items
        .iter()
        .take_while(|(_, number)| *number < line)
        .filter(|(item, _)| matches!(item, Item::Entry { section, name, .. } if section.to_ascii_lowercase() == named.0 && name.to_ascii_lowercase() == named.1))
        .count()
}

/// The key's name as the shown text spells it, so a change never renames it.
fn sent_name(parsed: &Parsed, named: &(String, String), at: usize) -> Option<String> {
    parsed
        .items
        .iter()
        .filter_map(|(item, _)| match item {
            Item::Entry { section, name, .. } if section.to_ascii_lowercase() == named.0 && name.to_ascii_lowercase() == named.1 => Some(name.clone()),
            _ => None,
        })
        .nth(at)
}

fn shown(item: &Item) -> String {
    match item {
        Item::Header(header) => header.clone(),
        Item::Entry { name, value, .. } => format!("{name}={value}"),
        Item::Other(line) => line.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = ";METADATA=(Diff=true, UseCommands=true)\r\n[ServerSettings]\r\nAdminPassword=letmein\r\nPVPEnabled=False\r\nMaxNudity=2\r\n[Core.System]\r\nPaths=a\r\nPaths=b\r\n";

    fn edit(section: &str, name: &str, at: usize, sent: Option<&str>, value: Option<&str>, line: usize) -> RawEdit {
        RawEdit { section: section.into(), name: name.into(), at, sent: sent.map(str::to_string), value: value.map(str::to_string), line }
    }

    #[test]
    fn a_password_is_masked_and_nothing_else_moves() {
        let shown = masked(FILE);
        assert_eq!(shown, FILE.replace("AdminPassword=letmein", &format!("AdminPassword={MASK}")));
        assert_eq!(masked("[A]\r\nServerPassword=\r\n;AdminPassword=x\r\n"), "[A]\r\nServerPassword=\r\n;AdminPassword=x\r\n", "none set, and a comment, are shown as they are");
        assert_eq!(collate(&shown, &shown), Ok(Vec::new()), "the mask left as it is isn't an edit");
    }

    #[test]
    fn a_value_changed_added_or_taken_out_is_one_edit() {
        let changed = FILE.replace("PVPEnabled=False", "PVPEnabled = True");
        assert_eq!(collate(FILE, &changed), Ok(vec![edit("[ServerSettings]", "PVPEnabled", 0, Some("False"), Some("True"), 4)]), "spaces around = are the file's own");
        let added = FILE.replace("MaxNudity=2\r\n", "MaxNudity=2\r\nElderThingSpawnRate=1\r\n");
        assert_eq!(collate(FILE, &added), Ok(vec![edit("[ServerSettings]", "ElderThingSpawnRate", 0, None, Some("1"), 6)]));
        let early = FILE.replace("[ServerSettings]\r\n", "[ServerSettings]\r\nElderThingSpawnRate=1\r\n");
        assert_eq!(collate(FILE, &early).map(|edits| edits.len()), Ok(1), "an added key may be typed anywhere in its section");
        let removed = FILE.replace("MaxNudity=2\r\n", "");
        assert_eq!(collate(FILE, &removed), Ok(vec![edit("[ServerSettings]", "MaxNudity", 0, Some("2"), None, 5)]));
        let section = format!("{FILE}[URL]\r\nPort=7777\r\n");
        assert_eq!(collate(FILE, &section), Ok(vec![edit("[URL]", "Port", 0, None, Some("7777"), 10)]), "a new section with its key");
        let typed = FILE.replace("AdminPassword=letmein", "AdminPassword=new");
        assert_eq!(collate(&masked(FILE), &typed), Ok(vec![edit("[ServerSettings]", "AdminPassword", 0, Some(MASK), Some("new"), 3)]), "a password typed anew");
    }

    #[test]
    fn a_repeated_key_is_edited_by_its_occurrence_and_never_added_or_taken_out() {
        let second = FILE.replace("Paths=b", "Paths=B");
        assert_eq!(collate(FILE, &second), Ok(vec![edit("[Core.System]", "Paths", 1, Some("b"), Some("B"), 8)]));
        let more = format!("{FILE}Paths=c\r\n");
        assert_eq!(collate(FILE, &more).map_err(|refusal| refusal.line), Err(Some(9)));
        let fewer = FILE.replace("Paths=b\r\n", "");
        assert!(collate(FILE, &fewer).is_err());
    }

    #[test]
    fn what_no_key_edit_expresses_is_refused_naming_the_line() {
        let refused = |text: String| collate(FILE, &text).map_err(|refusal| refusal.line);
        assert_eq!(refused(FILE.replace(";METADATA", ";NOTES")), Err(Some(1)), "a comment");
        assert_eq!(refused(FILE.replace("[Core.System]", "[Core.Systems]")), Err(Some(7)), "a header renamed: its repeated key would be added under a new section");
        assert_eq!(refused(FILE.replace("MaxNudity=2\r\n", "MaxNudity=2\r\n\r\n")), Err(Some(6)), "a blank line");
        assert_eq!(refused(FILE.replace("PVPEnabled=False\r\nMaxNudity=2", "MaxNudity=2\r\nPVPEnabled=False")), Err(Some(4)), "keys moved");
        assert_eq!(refused(FILE.replace("PVPEnabled=False", "pvpenabled=False")), Err(Some(4)), "a key renamed");
        assert_eq!(refused(FILE.replace(";METADATA=(Diff=true, UseCommands=true)\r\n", "")), Err(None), "a line taken out that isn't a key");
        assert_eq!(refused(format!("{FILE}[URL]\r\n")), Err(Some(9)), "a section with no key is never dropped silently");
        let masked = masked(FILE);
        assert_eq!(collate(&masked, &masked.replace("PVPEnabled=False", &format!("PVPEnabled={MASK}"))).map_err(|refusal| refusal.line), Err(Some(4)), "the mask is never a value");
        let twice = format!("{FILE}[ServerSettings]\r\nX=1\r\n");
        assert_eq!(collate(&twice, &twice.replace("MaxNudity=2", "MaxNudity=1")).map_err(|refusal| refusal.line), Err(Some(5)), "a section that appears twice");
    }
}
