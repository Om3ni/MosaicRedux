//! Valve's KeyValues text, as Steam writes its manifests (`appmanifest_443030.acf`,
//! `appworkshop_440900.acf`): a quoted key followed by a quoted value or a `{ … }` block of more
//! of the same, with `//` comments. Only reading; Mosaic never writes Steam's files. Read from
//! the files themselves (`docs/evidence/conan-branches-2026-11-19.md` §3).

use std::collections::BTreeMap;

/// One value: a string, or a block of named values. Keys keep their spelling; lookups ignore
/// case, as Steam's own reader does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Text(String),
    Block(Vec<(String, Value)>),
}

impl Value {
    /// The value under `key` in a block; None for a string, or a key not there.
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Block(entries) => entries.iter().find(|(name, _)| name.eq_ignore_ascii_case(key)).map(|(_, value)| value),
            Value::Text(_) => None,
        }
    }

    /// The text under the path of keys, if every step is there and the last is text.
    pub fn text(&self, path: &[&str]) -> Option<&str> {
        let mut at = self;
        for key in path {
            at = at.get(key)?;
        }
        match at {
            Value::Text(text) => Some(text),
            Value::Block(_) => None,
        }
    }

    /// A block's entries, in file order; empty for a string.
    pub fn entries(&self) -> &[(String, Value)] {
        match self {
            Value::Block(entries) => entries,
            Value::Text(_) => &[],
        }
    }
}

/// Why a text isn't KeyValues: what was expected, and the byte it was expected at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Malformed {
    pub expected: &'static str,
    pub at: usize,
}

/// Reads a whole file: its root key and the value under it.
pub fn parse(text: &str) -> Result<(String, Value), Malformed> {
    let mut reader = Reader { text: text.strip_prefix('\u{feff}').unwrap_or(text).as_bytes(), at: 0 };
    let key = reader.quoted()?;
    let value = reader.value()?;
    reader.skip();
    if reader.at != reader.text.len() {
        return Err(Malformed { expected: "the end of the file", at: reader.at });
    }
    Ok((key, value))
}

/// Reads the block a program's output prints under `key` on a line of its own, ignoring the lines
/// around it: how SteamCMD's `app_info_print` prints an app
/// (`docs/evidence/conan-branches-2026-11-19.md` §4). None when no line names the key.
pub fn block_in_output(output: &str, key: &str) -> Option<Result<Value, Malformed>> {
    let quoted = format!("\"{key}\"");
    let start = output.match_indices(&quoted).find(|(at, _)| *at == 0 || output.as_bytes()[at - 1] == b'\n').map(|(at, _)| at)?;
    let mut reader = Reader { text: output.as_bytes(), at: start };
    Some(reader.quoted().and_then(|_| reader.value()))
}

/// The most nested blocks read: far more than any manifest holds, so a hostile file can't
/// exhaust the stack.
const DEEPEST: usize = 64;

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    /// Skips whitespace and `//` comments.
    fn skip(&mut self) {
        loop {
            while self.at < self.text.len() && self.text[self.at].is_ascii_whitespace() {
                self.at += 1;
            }
            if self.text[self.at..].starts_with(b"//") {
                while self.at < self.text.len() && self.text[self.at] != b'\n' {
                    self.at += 1;
                }
            } else {
                return;
            }
        }
    }

    fn quoted(&mut self) -> Result<String, Malformed> {
        self.skip();
        if self.text.get(self.at) != Some(&b'"') {
            return Err(Malformed { expected: "a quoted string", at: self.at });
        }
        self.at += 1;
        let mut bytes = Vec::new();
        loop {
            match self.text.get(self.at) {
                None => return Err(Malformed { expected: "a closing quote", at: self.at }),
                Some(b'"') => {
                    self.at += 1;
                    break;
                }
                Some(b'\\') => {
                    let escaped = self.text.get(self.at + 1).ok_or(Malformed { expected: "an escaped character", at: self.at })?;
                    bytes.push(match escaped {
                        b'n' => b'\n',
                        b't' => b'\t',
                        other => *other,
                    });
                    self.at += 2;
                }
                Some(byte) => {
                    bytes.push(*byte);
                    self.at += 1;
                }
            }
        }
        String::from_utf8(bytes).map_err(|_| Malformed { expected: "UTF-8 text", at: self.at })
    }

    fn value(&mut self) -> Result<Value, Malformed> {
        self.value_at(0)
    }

    fn value_at(&mut self, depth: usize) -> Result<Value, Malformed> {
        self.skip();
        if self.text.get(self.at) != Some(&b'{') {
            return self.quoted().map(Value::Text);
        }
        if depth >= DEEPEST {
            return Err(Malformed { expected: "a shallower nesting", at: self.at });
        }
        self.at += 1;
        let mut entries = Vec::new();
        loop {
            self.skip();
            match self.text.get(self.at) {
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Value::Block(entries));
                }
                None => return Err(Malformed { expected: "a closing brace", at: self.at }),
                Some(_) => {
                    let key = self.quoted()?;
                    let value = self.value_at(depth + 1)?;
                    entries.push((key, value));
                }
            }
        }
    }
}

/// The values of a block's text entries, by key, for quick reading.
pub fn texts(block: &Value) -> BTreeMap<String, &str> {
    block
        .entries()
        .iter()
        .filter_map(|(key, value)| match value {
            Value::Text(text) => Some((key.to_ascii_lowercase(), text.as_str())),
            Value::Block(_) => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From the DSL install's `appworkshop_440900.acf` (2026-11-19), trimmed to two items.
    const WORKSHOP: &str = "\"AppWorkshop\"\n{\n\t\"appid\"\t\t\"440900\"\n\t\"SizeOnDisk\"\t\t\"2189726984\"\n\t\"NeedsUpdate\"\t\t\"0\"\n\t\"WorkshopItemsInstalled\"\n\t{\n\t\t\"3721090132\"\n\t\t{\n\t\t\t\"size\"\t\t\"55840139\"\n\t\t\t\"timeupdated\"\t\t\"1793135402\"\n\t\t\t\"manifest\"\t\t\"971376401902372737\"\n\t\t}\n\t\t\"3721096154\"\n\t\t{\n\t\t\t\"size\"\t\t\"718978786\"\n\t\t\t\"timeupdated\"\t\t\"1792605675\"\n\t\t\t\"manifest\"\t\t\"3511373758725797192\"\n\t\t}\n\t}\n}\n";

    #[test]
    fn a_steam_manifest_is_read_whole() {
        let (root, value) = parse(WORKSHOP).expect("parse");
        assert_eq!(root, "AppWorkshop");
        assert_eq!(value.text(&["appid"]), Some("440900"));
        assert_eq!(value.text(&["workshopitemsinstalled", "3721090132", "manifest"]), Some("971376401902372737"), "keys ignore case");
        let items = value.get("WorkshopItemsInstalled").expect("items").entries();
        assert_eq!(items.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(), vec!["3721090132", "3721096154"]);
        assert_eq!(texts(&items[1].1).get("timeupdated").copied(), Some("1792605675"));
        assert_eq!(value.text(&["WorkshopItemsInstalled"]), None, "a block isn't text");
    }

    #[test]
    fn comments_escapes_and_a_byte_order_mark_are_read_as_steam_writes_them() {
        let (_, value) = parse("\u{feff}// a comment\n\"A\" { \"k\" \"a \\\"b\\\"\\tc\" // trailing\n }").expect("parse");
        assert_eq!(value.text(&["k"]), Some("a \"b\"\tc"));
    }

    #[test]
    fn an_app_is_read_out_of_steamcmd_s_own_output() {
        let output = include_str!("../tests/fixtures/appinfo-443030.txt");
        let app = block_in_output(output, "443030").expect("printed").expect("read");
        assert_eq!(app.text(&["common", "name"]), Some("Conan Exiles Dedicated Server"));
        assert_eq!(app.text(&["depots", "branches", "public", "buildid"]), Some("26672347"));
        assert_eq!(app.text(&["depots", "branches", "conan-exiles-legacy", "buildid"]), Some("24269196"));
        assert!(block_in_output(output, "440900").is_none(), "an app not printed");
        assert!(block_in_output("AppID : 443030 \"443030\" {", "443030").is_none(), "only a line of its own");
        assert!(block_in_output("x\n\"443030\"\n{\n\"a\" \"b\"\n", "443030").expect("printed").is_err(), "a cut-off print is an error");
    }

    #[test]
    fn a_broken_file_is_an_error_never_a_partial_read() {
        assert_eq!(parse("\"A\" { \"k\" \"v\"").expect_err("unclosed").expected, "a closing brace");
        assert_eq!(parse("\"A\" { \"k\" \"v }").expect_err("unclosed quote").expected, "a closing quote");
        assert_eq!(parse("A { }").expect_err("bare key").expected, "a quoted string");
        assert_eq!(parse("\"A\" { } junk").expect_err("trailing").expected, "the end of the file");
        let deep = format!("\"A\" {}{}", "{ \"k\" ".repeat(70), "}".repeat(70));
        assert_eq!(parse(&deep).expect_err("too deep").expected, "a shallower nesting");
    }
}
