//! The bill of lading: what a mod's `.pak` says it carries, read from the `modinfo.json` packed in
//! it, found through the pak's own index (`docs/evidence/conan-pak-index-2026-11-21.md`;
//! `docs/design/conan-mods.md`, step A4.4 opening). It gives a Local line its mod's name and the
//! Workshop item it was built for.
//!
//! Only the layout observed is accepted: pak versions 11 and 12, the footer 204 bytes from the end,
//! an unencrypted index with a full directory index, and a `modinfo.json` entry neither compressed
//! nor encrypted. Anything else is refused with why, never read as an empty name (`CLAUDE.md` §4).
//! The pak is only read: its footer, its index and that one entry.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// Unreal's pak footer magic.
const MAGIC: u32 = 0x5A6F_12E1;
/// Where the magic sits, counted from the end, in versions 11 and 12 (finding 1): magic, version,
/// index offset and size, the index's SHA-1, five 32-byte compression names.
const MAGIC_FROM_END: u64 = 204;
/// The encryption GUID and the encrypted-index flag before the magic.
const BEFORE_MAGIC: u64 = 17;
const VERSIONS: [i32; 2] = [11, 12];
/// Bounds on what's read: each index was 264 bytes, each `modinfo.json` at most 12,084.
const MOST_INDEX: u64 = 1024 * 1024;
const MOST_MODINFO: u64 = 64 * 1024;
/// The entry header before an entry's data (finding 4): offset, size, uncompressed size,
/// compression, SHA-1, flags, block size.
const ENTRY_HEADER: u64 = 53;
const MOST_NAME: i32 = 1024;

/// What the pak says it carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lading {
    /// `modinfo.json`'s `name`: the server's own name for the mod (finding 7).
    pub name: String,
    /// `steamWorkshopFileIds.mainClient`, the Workshop item it was built for (finding 6); None
    /// when it names none. `steamPublishedFileId` is never read.
    pub workshop_id: Option<String>,
}

/// Why a pak's `modinfo.json` can't be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreadable(pub String);

fn refuse<T>(why: impl Into<String>) -> Result<T, Unreadable> {
    Err(Unreadable(why.into()))
}

/// Reads the pak at `pak` as far as its `modinfo.json`.
pub fn read(pak: &Path) -> Result<Lading, Unreadable> {
    let io = |what: &str, error: std::io::Error| Unreadable(format!("its {what} can't be read: {error}"));
    let mut file = File::open(pak).map_err(|error| io("file", error))?;
    let size = file.metadata().map_err(|error| io("size", error))?.len();
    if size < MAGIC_FROM_END + BEFORE_MAGIC {
        return refuse(format!("at {size} bytes it's too small to be a pak"));
    }
    let tail = read_at(&mut file, size - MAGIC_FROM_END - BEFORE_MAGIC, MAGIC_FROM_END + BEFORE_MAGIC).map_err(|error| io("footer", error))?;
    let footer = footer(&tail)?;
    within(footer.index, size, "index")?;
    let index = read_at(&mut file, footer.index.0, footer.index.1).map_err(|error| io("index", error))?;
    let index = parse_index(&index)?;
    within(index.directory, size, "directory index")?;
    let directory = read_at(&mut file, index.directory.0, index.directory.1).map_err(|error| io("directory index", error))?;
    let location = modinfo_location(&directory)?;
    let entry = decode_entry(&index.encoded, location)?;
    if entry.offset.checked_add(ENTRY_HEADER + entry.size).is_none_or(|end| end > size) {
        return refuse("its modinfo.json entry runs past the end of the file");
    }
    let stored = read_at(&mut file, entry.offset, ENTRY_HEADER + entry.size).map_err(|error| io("modinfo.json", error))?;
    lading(&stored, entry.size)
}

fn read_at(file: &mut File, offset: u64, length: u64) -> std::io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(offset))?;
    let mut bytes = Vec::new();
    file.take(length).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != length {
        return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "the file ended early"));
    }
    Ok(bytes)
}

fn within((offset, length): (u64, u64), size: u64, what: &str) -> Result<(), Unreadable> {
    if length > MOST_INDEX {
        return refuse(format!("its {what} is {length} bytes, more than the {MOST_INDEX} read"));
    }
    if offset.checked_add(length).is_none_or(|end| end > size) {
        return refuse(format!("its {what} runs past the end of the file"));
    }
    Ok(())
}

/// A little-endian reader over a slice that refuses to run past its end.
struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
    what: &'static str,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8], what: &'static str) -> Cursor<'a> {
        Cursor { bytes, at: 0, what }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], Unreadable> {
        let end = self.at.checked_add(n).filter(|end| *end <= self.bytes.len()).ok_or_else(|| Unreadable(format!("its {} ends early", self.what)))?;
        let taken = &self.bytes[self.at..end];
        self.at = end;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Unreadable> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    fn i32(&mut self) -> Result<i32, Unreadable> {
        Ok(i32::from_le_bytes(self.array()?))
    }

    fn u32(&mut self) -> Result<u32, Unreadable> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn u64(&mut self) -> Result<u64, Unreadable> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    /// An offset or a size, which a pak stores signed.
    fn length(&mut self) -> Result<u64, Unreadable> {
        let value = i64::from_le_bytes(self.array()?);
        u64::try_from(value).map_err(|_| Unreadable(format!("its {} holds a negative offset or size", self.what)))
    }

    /// Unreal's FString: a signed length (negative for UTF-16), then the text, a trailing NUL
    /// allowed.
    fn string(&mut self) -> Result<String, Unreadable> {
        let length = self.i32()?;
        if !(-MOST_NAME..=MOST_NAME).contains(&length) {
            return refuse(format!("its {} holds a name of {length} characters", self.what));
        }
        let text = if length >= 0 {
            String::from_utf8_lossy(self.take(length.unsigned_abs() as usize)?).into_owned()
        } else {
            let units: Vec<u16> = self.take(length.unsigned_abs() as usize * 2)?.chunks_exact(2).map(|pair| u16::from_le_bytes([pair[0], pair[1]])).collect();
            String::from_utf16_lossy(&units)
        };
        Ok(text.strip_suffix('\0').map(str::to_string).unwrap_or(text))
    }
}

struct Footer {
    index: (u64, u64),
}

/// The footer, from the last 221 bytes of the file.
fn footer(tail: &[u8]) -> Result<Footer, Unreadable> {
    let mut cursor = Cursor::new(tail, "footer");
    let _guid: [u8; 16] = cursor.array()?;
    let encrypted = cursor.array::<1>()?[0];
    if cursor.u32()? != MAGIC {
        return refuse("it has no pak footer where pak versions 11 and 12 put it");
    }
    let version = cursor.i32()?;
    if !VERSIONS.contains(&version) {
        return refuse(format!("it's pak version {version}; only 11 and 12 have been read"));
    }
    if encrypted != 0 {
        return refuse("its index is encrypted");
    }
    let index = (cursor.length()?, cursor.length()?);
    Ok(Footer { index })
}

struct Index {
    directory: (u64, u64),
    encoded: Vec<u8>,
}

fn parse_index(index: &[u8]) -> Result<Index, Unreadable> {
    let mut cursor = Cursor::new(index, "index");
    let _mount = cursor.string()?;
    let _count = cursor.i32()?;
    let _seed = cursor.u64()?;
    if cursor.i32()? != 0 {
        cursor.take(8 + 8 + 20)?;
    }
    if cursor.i32()? == 0 {
        return refuse("its index has no directory of file names");
    }
    let directory = (cursor.length()?, cursor.length()?);
    cursor.take(20)?;
    let encoded_size = cursor.i32()?;
    let encoded = cursor.take(usize::try_from(encoded_size).map_err(|_| Unreadable("its index holds a negative size".into()))?)?.to_vec();
    Ok(Index { directory, encoded })
}

/// Where `/modinfo.json`'s encoded entry sits.
fn modinfo_location(directory: &[u8]) -> Result<usize, Unreadable> {
    let mut cursor = Cursor::new(directory, "directory index");
    let folders = cursor.i32()?;
    for _ in 0..folders {
        let folder = cursor.string()?;
        let files = cursor.i32()?;
        for _ in 0..files {
            let name = cursor.string()?;
            let location = cursor.i32()?;
            if folder == "/" && name.eq_ignore_ascii_case("modinfo.json") {
                return usize::try_from(location).map_err(|_| Unreadable("its modinfo.json is stored as an entry this reader doesn't know".into()));
            }
        }
    }
    refuse("it holds no modinfo.json")
}

struct Entry {
    offset: u64,
    size: u64,
}

/// An encoded entry: a bitfield, then the offset and sizes it says how to read.
fn decode_entry(encoded: &[u8], location: usize) -> Result<Entry, Unreadable> {
    let mut cursor = Cursor::new(encoded.get(location..).ok_or_else(|| Unreadable("its modinfo.json entry is outside the index".into()))?, "modinfo.json entry");
    let bits = cursor.u32()?;
    if (bits >> 23) & 0x3F != 0 {
        return refuse("its modinfo.json is compressed");
    }
    if (bits >> 22) & 1 != 0 {
        return refuse("its modinfo.json is encrypted");
    }
    let wide = |flag: u32| (bits >> flag) & 1 == 0;
    let mut number = |wide: bool| -> Result<u64, Unreadable> { if wide { cursor.u64() } else { cursor.u32().map(u64::from) } };
    let offset = number(wide(31))?;
    let uncompressed = number(wide(30))?;
    if uncompressed > MOST_MODINFO {
        return refuse(format!("its modinfo.json is {uncompressed} bytes, more than the {MOST_MODINFO} read"));
    }
    Ok(Entry { offset, size: uncompressed })
}

/// The entry's header and data, as stored, made into what the pak carries.
fn lading(stored: &[u8], size: u64) -> Result<Lading, Unreadable> {
    let mut cursor = Cursor::new(stored, "modinfo.json entry");
    let _offset = cursor.u64()?;
    let (stored_size, uncompressed) = (cursor.length()?, cursor.length()?);
    let compression = cursor.u32()?;
    if (stored_size, uncompressed, compression) != (size, size, 0) {
        return refuse("its modinfo.json header disagrees with the index");
    }
    cursor.take(20 + 1 + 4)?;
    let data = cursor.take(usize::try_from(size).map_err(|_| Unreadable("its modinfo.json is too large".into()))?)?;
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    let info: serde_json::Value = serde_json::from_slice(data).map_err(|error| Unreadable(format!("its modinfo.json isn't valid JSON: {error}")))?;
    let name = info["name"].as_str().map(str::trim).filter(|name| !name.is_empty()).ok_or_else(|| Unreadable("its modinfo.json names no mod".into()))?;
    let workshop_id = match &info["steamWorkshopFileIds"]["mainClient"] {
        serde_json::Value::Null => None,
        serde_json::Value::String(id) if id.is_empty() => None,
        serde_json::Value::String(id) if id.bytes().all(|byte| byte.is_ascii_digit()) => Some(id.clone()),
        other => return refuse(format!("its modinfo.json names a Workshop item that isn't an id: {other}")),
    };
    Ok(Lading { name: name.to_string(), workshop_id })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pak laid out as the user's cooks are (findings 1 to 4): a container of named files with
    /// `modinfo.json` among them, its entry encoded with 32-bit offset and sizes.
    fn pak(version: i32, modinfo: &[u8]) -> Vec<u8> {
        fn string(out: &mut Vec<u8>, text: &str) {
            out.extend(((text.len() + 1) as i32).to_le_bytes());
            out.extend(text.as_bytes());
            out.push(0);
        }
        let mut file = vec![0u8; 100];
        let entry_at = file.len() as u32;
        file.extend(0u64.to_le_bytes());
        file.extend((modinfo.len() as i64).to_le_bytes());
        file.extend((modinfo.len() as i64).to_le_bytes());
        file.extend(0u32.to_le_bytes());
        file.extend([0u8; 25]);
        file.extend(modinfo);
        let mut directory = Vec::new();
        directory.extend(1i32.to_le_bytes());
        string(&mut directory, "/");
        directory.extend(2i32.to_le_bytes());
        string(&mut directory, "manifest.json");
        directory.extend(0i32.to_le_bytes());
        string(&mut directory, "modinfo.json");
        directory.extend(12i32.to_le_bytes());
        let directory_at = file.len() as i64;
        file.extend(&directory);
        let mut encoded = Vec::new();
        encoded.extend([0u8; 12]);
        encoded.extend(((1u32 << 31) | (1 << 30) | (1 << 29)).to_le_bytes());
        encoded.extend(entry_at.to_le_bytes());
        encoded.extend((modinfo.len() as u32).to_le_bytes());
        let mut index = Vec::new();
        string(&mut index, "../../../ConanSandbox/Mods/");
        index.extend(2i32.to_le_bytes());
        index.extend(0u64.to_le_bytes());
        index.extend(0i32.to_le_bytes());
        index.extend(1i32.to_le_bytes());
        index.extend(directory_at.to_le_bytes());
        index.extend((directory.len() as i64).to_le_bytes());
        index.extend([0u8; 20]);
        index.extend((encoded.len() as i32).to_le_bytes());
        index.extend(&encoded);
        index.extend(0i32.to_le_bytes());
        let index_at = file.len() as i64;
        file.extend(&index);
        file.extend([0u8; 17]);
        file.extend(MAGIC.to_le_bytes());
        file.extend(version.to_le_bytes());
        file.extend(index_at.to_le_bytes());
        file.extend((index.len() as i64).to_le_bytes());
        file.extend([0u8; 20 + 160]);
        file
    }

    fn read_bytes(bytes: &[u8]) -> Result<Lading, Unreadable> {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mosaic-lading-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("Mod.pak");
        std::fs::write(&path, bytes).expect("write");
        let read = read(&path);
        std::fs::remove_dir_all(dir).expect("clean up");
        read
    }

    const SIGIL: &[u8] = b"{\r\n\t\"name\": \"Sigil\",\r\n\t\"steamPublishedFileId\": \"999\",\r\n\t\"steamWorkshopFileIds\": {\"mainClient\": \"3736586761\"}\r\n}";

    #[test]
    fn a_cook_gives_its_name_and_the_workshop_item_it_was_built_for() {
        for version in VERSIONS {
            assert_eq!(read_bytes(&pak(version, SIGIL)).expect("read"), Lading { name: "Sigil".into(), workshop_id: Some("3736586761".into()) });
        }
        let unpublished = br#"{"name": "TheDeadwood", "steamWorkshopFileIds": {"mainClient": ""}}"#;
        assert_eq!(read_bytes(&pak(12, unpublished)).expect("read").workshop_id, None);
        let bom = [b"\xEF\xBB\xBF".as_slice(), SIGIL].concat();
        assert_eq!(read_bytes(&pak(12, &bom)).expect("read").name, "Sigil");
    }

    #[test]
    fn every_shape_not_observed_is_refused_with_why() {
        let refused = |bytes: &[u8]| read_bytes(bytes).expect_err("refused").0;
        assert!(refused(&pak(10, SIGIL)).contains("pak version 10"));
        assert!(refused(b"too small").contains("too small"));
        let mut no_magic = pak(12, SIGIL);
        let at = no_magic.len() - 204;
        no_magic[at] ^= 0xFF;
        assert!(refused(&no_magic).contains("no pak footer"));
        let mut encrypted = pak(12, SIGIL);
        let at = encrypted.len() - 205;
        encrypted[at] = 1;
        assert!(refused(&encrypted).contains("encrypted"));
        assert!(refused(&pak(12, b"{not json")).contains("isn't valid JSON"));
        assert!(refused(&pak(12, br#"{"name": ""}"#)).contains("names no mod"));
        assert!(refused(&pak(12, br#"{"name": "X", "steamWorkshopFileIds": {"mainClient": "12a"}}"#)).contains("isn't an id"));
        let mut cut = pak(12, SIGIL);
        cut.drain(150..160);
        assert!(read_bytes(&cut).is_err(), "a pak cut short is never read as something");
    }

    #[test]
    fn a_compressed_entry_is_refused() {
        let entry = |bits: u32| [bits.to_le_bytes().as_slice(), &[0u8; 16]].concat();
        assert!(decode_entry(&entry(1 << 23), 0).err().expect("refused").0.contains("compressed"));
        assert!(decode_entry(&entry(1 << 22), 0).err().expect("refused").0.contains("encrypted"));
        assert!(decode_entry(&entry(0), 1).is_err(), "an entry cut short");
    }
}
