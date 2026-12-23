//! GVAS, Unreal's save-game file, read for what a mod keeps in one (ToT Chat's cache: `scuttlebutt`).
//! Only the layout seen on this server's engine (5.8, its 5.4+ property tags) and only the property
//! types seen there (`docs/evidence/conan-log-views-2026-12-23.md` §4). Anything else is refused
//! with where it was met, never guessed past: a mod that changes its file shows as unreadable.
//! Read only; never written.

use std::fmt;

use crate::cursor::{Cursor, EndsEarly};

/// A property's value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Name(String),
    Int(i32),
    Int64(i64),
    Bool(bool),
    Guid([u8; 16]),
    /// A struct's properties, in file order.
    Struct(Vec<(String, Value)>),
    Array(Vec<Value>),
}

/// Why a file couldn't be read, and how far in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub at: usize,
    pub why: String,
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} (at byte {})", self.why, self.at)
    }
}

/// A save file: the class that wrote it and its properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Save {
    pub class: String,
    pub properties: Vec<(String, Value)>,
}

/// The one save-game version read: the engine 5 header (§4).
const SAVE_VERSION: i32 = 3;
/// Bytes of one custom version: a GUID and its version.
const CUSTOM_VERSION: usize = 20;
/// Flag bits on a property tag (the engine's `EPropertyTagFlags`).
const HAS_ARRAY_INDEX: u8 = 0x01;
const HAS_PROPERTY_GUID: u8 = 0x02;
const BOOL_TRUE: u8 = 0x10;
/// The flags understood: the two above, a struct's own-serializer mark (`0x08`, seen on `Guid`),
/// and a Bool's value. Extensions (`0x04`) and anything newer are refused.
const KNOWN_FLAGS: u8 = HAS_ARRAY_INDEX | HAS_PROPERTY_GUID | 0x08 | BOOL_TRUE;
/// Nesting deeper than this is refused rather than followed.
const DEEPEST: usize = 16;

/// Reads a whole save file.
pub fn read(bytes: &[u8]) -> Result<Save, Refusal> {
    let mut reader = Reader { cursor: Cursor::new(bytes, "save file") };
    if reader.take(4)? != b"GVAS" {
        return Err(reader.refuse("not an Unreal save file (no GVAS)"));
    }
    let version = reader.i32()?;
    if version != SAVE_VERSION {
        return Err(reader.refuse(format!("save-game version {version}; only {SAVE_VERSION} is read")));
    }
    reader.i32()?; // package version, engine 4 numbering
    reader.i32()?; // package version, engine 5 numbering
    reader.take(2 + 2 + 2 + 4)?; // engine major, minor, patch, changelist
    reader.string()?; // engine branch
    reader.i32()?; // custom-version format
    let customs = reader.count()?;
    let customs = customs.checked_mul(CUSTOM_VERSION).ok_or_else(|| reader.refuse("too many custom versions"))?;
    reader.take(customs)?;
    let class = reader.string()?;
    // One byte follows the class; it was 0 in every file seen (§4, *verify* what it is).
    if reader.take(1)? != [0] {
        return Err(reader.refuse("the byte after the save class isn't 0"));
    }
    let properties = reader.properties(0)?;
    Ok(Save { class, properties })
}

/// A property's type, as the 5.4+ tags write it: a name and its parameters.
struct Type {
    name: String,
    parameters: Vec<Type>,
}

impl From<EndsEarly> for Refusal {
    fn from(short: EndsEarly) -> Refusal {
        Refusal { at: short.at, why: "the file ends early".into() }
    }
}

struct Reader<'file> {
    cursor: Cursor<'file>,
}

impl<'file> Reader<'file> {
    fn refuse(&self, why: impl Into<String>) -> Refusal {
        Refusal { at: self.cursor.at(), why: why.into() }
    }

    fn take(&mut self, count: usize) -> Result<&'file [u8], Refusal> {
        Ok(self.cursor.take(count)?)
    }

    fn i32(&mut self) -> Result<i32, Refusal> {
        Ok(self.cursor.i32()?)
    }

    /// A count, which can't be negative.
    fn count(&mut self) -> Result<usize, Refusal> {
        let count = self.i32()?;
        usize::try_from(count).map_err(|_| self.refuse(format!("a negative count ({count})")))
    }

    /// An `FString`: a length with its terminator, then Latin-1 bytes, or UTF-16 for a negative length.
    fn string(&mut self) -> Result<String, Refusal> {
        let length = self.i32()?;
        if length == 0 {
            return Ok(String::new());
        }
        let text = if length > 0 {
            let bytes = self.take(length.unsigned_abs() as usize)?;
            let (text, terminator) = bytes.split_at(bytes.len() - 1);
            if terminator != [0] {
                return Err(self.refuse("a string without its terminator"));
            }
            text.iter().map(|&byte| char::from(byte)).collect()
        } else {
            let units = length.unsigned_abs() as usize;
            let bytes = self.take(units.checked_mul(2).ok_or_else(|| self.refuse("a string too long"))?)?;
            let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
            let (text, terminator) = units.split_at(units.len() - 1);
            if terminator != [0] {
                return Err(self.refuse("a string without its terminator"));
            }
            String::from_utf16(text).map_err(|_| self.refuse("a string that isn't UTF-16"))?
        };
        Ok(text)
    }

    fn type_name(&mut self, depth: usize) -> Result<Type, Refusal> {
        if depth > DEEPEST {
            return Err(self.refuse("a property type nested too deep"));
        }
        let name = self.string()?;
        let count = self.count()?;
        let parameters = (0..count).map(|_| self.type_name(depth + 1)).collect::<Result<_, _>>()?;
        Ok(Type { name, parameters })
    }

    /// Properties up to the closing `None`.
    fn properties(&mut self, depth: usize) -> Result<Vec<(String, Value)>, Refusal> {
        if depth > DEEPEST {
            return Err(self.refuse("properties nested too deep"));
        }
        let mut properties = Vec::new();
        loop {
            let name = self.string()?;
            if name == "None" {
                return Ok(properties);
            }
            let kind = self.type_name(0)?;
            let size = self.count()?;
            let flags = self.cursor.u8()?;
            if flags & !KNOWN_FLAGS != 0 {
                return Err(self.refuse(format!("{name}: property flags {flags:#04x}")));
            }
            if flags & HAS_ARRAY_INDEX != 0 {
                self.i32()?;
            }
            if flags & HAS_PROPERTY_GUID != 0 {
                self.take(16)?;
            }
            let end = self.cursor.at().checked_add(size).ok_or_else(|| self.refuse("a property too long"))?;
            let value = self.value(&kind, flags, depth)?;
            if self.cursor.at() != end {
                return Err(self.refuse(format!("{name}: its value ended at byte {} but its tag says {end}", self.cursor.at())));
            }
            properties.push((name, value));
        }
    }

    fn value(&mut self, kind: &Type, flags: u8, depth: usize) -> Result<Value, Refusal> {
        Ok(match kind.name.as_str() {
            "StrProperty" => Value::Str(self.string()?),
            "NameProperty" => Value::Name(self.string()?),
            "IntProperty" => Value::Int(self.i32()?),
            "Int64Property" => Value::Int64(self.cursor.i64()?),
            "BoolProperty" => Value::Bool(flags & BOOL_TRUE != 0),
            "StructProperty" => match kind.parameters.first().map(|inner| inner.name.as_str()) {
                Some("Guid") => Value::Guid(self.cursor.array()?),
                Some(_) => Value::Struct(self.properties(depth + 1)?),
                None => return Err(self.refuse("a struct without its type")),
            },
            "ArrayProperty" => {
                let Some(inner) = kind.parameters.first() else { return Err(self.refuse("an array without its element type")) };
                if inner.name == "BoolProperty" {
                    return Err(self.refuse("an array of Bool"));
                }
                let count = self.count()?;
                if count > self.cursor.left() {
                    return Err(self.refuse(format!("an array of {count} in fewer bytes")));
                }
                Value::Array((0..count).map(|_| self.value(inner, 0, depth + 1)).collect::<Result<_, _>>()?)
            }
            other => return Err(self.refuse(format!("a {other}, which isn't read"))),
        })
    }
}

/// Writes GVAS files for tests: the layout `read` takes.
#[cfg(test)]
pub mod write {
    pub fn string(out: &mut Vec<u8>, text: &str) {
        out.extend_from_slice(&((text.len() + 1) as i32).to_le_bytes());
        out.extend_from_slice(text.as_bytes());
        out.push(0);
    }

    /// A type-name tree: a name and its parameters.
    /// Something that writes part of a file.
    pub type Writes<'w> = &'w dyn Fn(&mut Vec<u8>);

    pub fn kind(out: &mut Vec<u8>, name: &str, parameters: &[Writes<'_>]) {
        string(out, name);
        out.extend_from_slice(&(parameters.len() as i32).to_le_bytes());
        for parameter in parameters {
            parameter(out);
        }
    }

    pub fn leaf(name: &'static str) -> impl Fn(&mut Vec<u8>) {
        move |out: &mut Vec<u8>| kind(out, name, &[])
    }

    /// A property: its tag (name, type, size, flags) then its value.
    pub fn property(out: &mut Vec<u8>, name: &str, write_type: &dyn Fn(&mut Vec<u8>), flags: u8, value: &[u8]) {
        string(out, name);
        write_type(out);
        out.extend_from_slice(&(value.len() as i32).to_le_bytes());
        out.push(flags);
        out.extend_from_slice(value);
    }

    pub fn none(out: &mut Vec<u8>) {
        string(out, "None");
    }

    /// A whole file around `body`, the root properties with their closing `None`.
    pub fn file(class: &str, body: &[u8]) -> Vec<u8> {
        let mut out = b"GVAS".to_vec();
        for number in [3i32, 524, 1018] {
            out.extend_from_slice(&number.to_le_bytes());
        }
        out.extend_from_slice(&[5, 0, 8, 0, 2, 0, 0, 0, 0, 0]);
        string(&mut out, "++test");
        out.extend_from_slice(&3i32.to_le_bytes());
        out.extend_from_slice(&1i32.to_le_bytes());
        out.extend_from_slice(&[0; 20]);
        string(&mut out, class);
        out.push(0);
        out.extend_from_slice(body);
        out.extend_from_slice(&[0; 4]);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::write::*;
    use super::*;

    #[test]
    fn a_file_of_the_seen_layout_reads_whole() {
        let mut body = Vec::new();
        let mut text = Vec::new();
        string(&mut text, "hello");
        property(&mut body, "Note", &leaf("StrProperty"), 0, &text);
        property(&mut body, "Count", &leaf("Int64Property"), 0, &7i64.to_le_bytes());
        property(&mut body, "On", &leaf("BoolProperty"), BOOL_TRUE, &[]);
        none(&mut body);
        let save = read(&file("/Game/Test.Test_C", &body)).expect("read");
        assert_eq!(save.class, "/Game/Test.Test_C");
        assert_eq!(
            save.properties,
            [("Note".into(), Value::Str("hello".into())), ("Count".into(), Value::Int64(7)), ("On".into(), Value::Bool(true))]
        );
    }

    #[test]
    fn what_was_never_seen_is_refused_not_guessed() {
        let mut body = Vec::new();
        property(&mut body, "Ratio", &leaf("FloatProperty"), 0, &1f32.to_le_bytes());
        none(&mut body);
        let refused = read(&file("/Game/Test.Test_C", &body)).expect_err("a float isn't read");
        assert!(refused.why.contains("FloatProperty"), "{refused}");

        let mut body = Vec::new();
        property(&mut body, "Note", &leaf("StrProperty"), 0x04, &[]);
        none(&mut body);
        assert!(read(&file("/Game/Test.Test_C", &body)).expect_err("extensions").why.contains("flags"));

        let mut short = file("/Game/Test.Test_C", &[]);
        short.truncate(40);
        assert!(read(&short).expect_err("cut short").why.contains("ends early"));
        assert!(read(b"NOPE").expect_err("not a save").why.contains("GVAS"));
    }

    #[test]
    fn a_value_shorter_or_longer_than_its_tag_is_refused() {
        let mut body = Vec::new();
        let mut text = Vec::new();
        string(&mut text, "hello");
        text.push(0);
        property(&mut body, "Note", &leaf("StrProperty"), 0, &text);
        none(&mut body);
        assert!(read(&file("/Game/Test.Test_C", &body)).expect_err("a byte too many").why.contains("tag says"));
    }
}
