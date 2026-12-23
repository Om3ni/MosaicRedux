//! Scuttlebutt: what's said in ToT Chat, a mod's chat that the server never logs
//! (`docs/evidence/conan-log-views-2026-12-23.md` §3). ToT keeps it in its own save file,
//! `Saved\SaveGames\TotChatV2\Cache\<folder>\Channel_0_<channel>.sav`, oldest message first and with
//! no times (§4). Read only, from the install the Overwatch manages; the window shows it apart from
//! the server log's chat (the user, 2026-12-23: "with a clear separation").
//!
//! The install can hold several cache folders, one per something ToT names (*verify*, §3): the one
//! written last is read. A file that can't be read is said so, with why, never shown as no chat.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::gvas::{self, Value};

/// ToT's cache, under the server's `Saved` folder.
const CACHE: [&str; 3] = ["SaveGames", "TotChatV2", "Cache"];
/// The save class ToT writes its cache as (§4).
const CLASS: &str = "/Game/Mods/TotChat/Types/Tot_Save_ChatCache.Tot_Save_ChatCache_C";
/// The most text sent for one read, so it fits one conduit message with room to spare: older
/// messages past it are counted, not sent.
const BUDGET: usize = 24 * 1024;

/// What a read found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// No ToT Chat cache on this install: ToT isn't loaded, or hasn't written yet.
    Absent,
    Read(Chat),
    /// A file is there but couldn't be read: ToT changed its file, or was writing it.
    Unreadable { file: PathBuf, why: String },
}

/// The cache folder written last, and its channels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    pub folder: PathBuf,
    pub channels: Vec<Channel>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    /// The channel number in the file name and in each message.
    pub channel: i64,
    pub written: SystemTime,
    /// The newest messages that fit, oldest first.
    pub messages: Vec<Message>,
    /// Older messages in the file that weren't sent.
    pub earlier: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Who said it; None for ToT's own notices ("<name> joined the server").
    pub from: Option<String>,
    pub text: String,
}

/// Reads the ToT Chat cache under `saved` (the server's `ConanSandbox\Saved`).
pub fn hear(saved: &Path) -> Heard {
    let cache = CACHE.iter().fold(saved.to_path_buf(), |path, part| path.join(part));
    let folders = match std::fs::read_dir(&cache) {
        Ok(folders) => folders,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Heard::Absent,
        Err(error) => return Heard::Unreadable { file: cache, why: format!("its folder can't be listed: {error}") },
    };
    let mut newest: Option<(SystemTime, PathBuf, Vec<ChannelFile>)> = None;
    for folder in folders {
        let folder = match folder {
            Ok(folder) => folder.path(),
            Err(error) => return Heard::Unreadable { file: cache, why: format!("its folder can't be listed: {error}") },
        };
        if !folder.is_dir() {
            continue;
        }
        let files = match channel_files(&folder) {
            Ok(files) => files,
            Err(why) => return Heard::Unreadable { file: folder, why },
        };
        let Some(written) = files.iter().map(|file| file.written).max() else { continue };
        if newest.as_ref().is_none_or(|(best, _, _)| written > *best) {
            newest = Some((written, folder, files));
        }
    }
    let Some((_, folder, files)) = newest else { return Heard::Absent };
    let budget = BUDGET / files.len().max(1);
    let mut channels = Vec::new();
    for ChannelFile { channel, path: file, written } in files {
        let bytes = match std::fs::read(&file) {
            Ok(bytes) => bytes,
            Err(error) => return Heard::Unreadable { file, why: format!("it can't be read: {error}") },
        };
        let messages = match messages(&bytes) {
            Ok(messages) => messages,
            Err(why) => return Heard::Unreadable { file, why },
        };
        if let Some(other) = messages.iter().find(|(said_in, _)| *said_in != channel) {
            return Heard::Unreadable { file, why: format!("a message in it is for channel {}, not {channel}", other.0) };
        }
        let (messages, earlier) = newest_that_fit(messages.into_iter().map(|(_, message)| message).collect(), budget);
        channels.push(Channel { channel, written, messages, earlier });
    }
    channels.sort_by_key(|channel| channel.channel);
    Heard::Read(Chat { folder, channels })
}

/// One of ToT's `Channel_<n>_<channel>.sav` files.
struct ChannelFile {
    channel: i64,
    path: PathBuf,
    written: SystemTime,
}

/// The folder's channel files.
fn channel_files(folder: &Path) -> Result<Vec<ChannelFile>, String> {
    let listed = std::fs::read_dir(folder).map_err(|error| format!("its folder can't be listed: {error}"))?;
    let mut files = Vec::new();
    for entry in listed {
        let entry = entry.map_err(|error| format!("its folder can't be listed: {error}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(channel) = channel_of(&name) else { continue };
        let written = entry.metadata().and_then(|meta| meta.modified()).map_err(|error| format!("{name}: when it was written can't be read: {error}"))?;
        files.push(ChannelFile { channel, path: entry.path(), written });
    }
    Ok(files)
}

/// The channel in a cache file's name, `Channel_0_52.sav` → 52; None for any other file.
fn channel_of(name: &str) -> Option<i64> {
    let rest = name.strip_prefix("Channel_")?.strip_suffix(".sav")?;
    let (_, channel) = rest.split_once('_')?;
    channel.parse().ok()
}

/// The messages in a cache file, oldest first, each with the channel it says it's in.
fn messages(bytes: &[u8]) -> Result<Vec<(i64, Message)>, String> {
    let save = gvas::read(bytes).map_err(|refusal| format!("it isn't the layout this reads: {refusal}"))?;
    if save.class != CLASS {
        return Err(format!("it was saved as {}, not ToT's chat cache", save.class));
    }
    let Some(Value::Array(cache)) = field(&save.properties, "Cache") else { return Err("it has no Cache list".into()) };
    let read: Result<Vec<_>, String> = cache.iter().enumerate().map(|(index, entry)| message(entry).map_err(|why| format!("message {}: {why}", index + 1))).collect();
    Ok(read?.into_iter().flatten().collect())
}

/// One message, or None for a private one: only what's said to everyone is shown (the user,
/// 2026-12-23: "Only Global and Local though, never private messages"). A private message is one
/// with a recipient; every message seen had none (§4, *verify* with a private message).
fn message(entry: &Value) -> Result<Option<(i64, Message)>, String> {
    let Value::Struct(fields) = entry else { return Err("not a message".into()) };
    let Some(Value::Str(text)) = field(fields, "Content_") else { return Err("no text (Content)".into()) };
    let Some(Value::Int64(channel)) = field(fields, "Channel_") else { return Err("no channel".into()) };
    let Some(Value::Int64(recipient)) = field(fields, "Recipient_") else { return Err("no recipient".into()) };
    if *recipient != 0 {
        return Ok(None);
    }
    let Some(Value::Struct(headers)) = field(fields, "Headers_") else { return Err("no headers".into()) };
    let (Some(Value::Array(keys)), Some(Value::Array(values))) = (field(headers, "Keys_"), field(headers, "Values_")) else {
        return Err("headers without their keys and values".into());
    };
    if keys.len() != values.len() {
        return Err(format!("{} header keys for {} values", keys.len(), values.len()));
    }
    let from = keys.iter().zip(values).find_map(|pair| match pair {
        (Value::Name(key), Value::Str(value)) if key == "SenderName" => Some(value.clone()),
        _ => None,
    });
    Ok(Some((*channel, Message { from, text: text.clone() })))
}

/// A field by its name, or by the start of it: ToT's struct fields carry a suffix the editor makes
/// (`Content_18_7D90…`), which a rebuild of the mod could change.
fn field<'save>(fields: &'save [(String, Value)], name: &str) -> Option<&'save Value> {
    fields.iter().find(|(field, _)| if name.ends_with('_') { field.starts_with(name) } else { field == name }).map(|(_, value)| value)
}

/// The newest messages whose text fits `budget`, oldest first, and how many older ones were left out.
fn newest_that_fit(mut messages: Vec<Message>, budget: usize) -> (Vec<Message>, usize) {
    let mut used = 0;
    let mut keep = 0;
    for message in messages.iter().rev() {
        used += message.text.len() + message.from.as_ref().map_or(0, String::len) + 16;
        if used > budget {
            break;
        }
        keep += 1;
    }
    let earlier = messages.len() - keep;
    (messages.split_off(earlier), earlier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gvas::write::*;

    /// One message as ToT writes it (§4): a player's when `from` is given, else a notice.
    fn message_bytes(out: &mut Vec<u8>, channel: i64, from: Option<&str>, text: &str, recipient: i64) {
        property(out, "Guid_2_E55BEE0F4EA93F339E06A5B8128164ED", &|out: &mut Vec<u8>| kind(out, "StructProperty", &[&|out: &mut Vec<u8>| kind(out, "Guid", &[&leaf("/Script/CoreUObject")])]), 0x08, &[7; 16]);
        property(out, "Sender_7_71D18ACC47847B3F0D2B8BA7657351CB", &leaf("Int64Property"), 0, &(if from.is_some() { 176i64 } else { 0 }).to_le_bytes());
        property(out, "Channel_8_850F30994F498A834E952A81E3A1E182", &leaf("Int64Property"), 0, &channel.to_le_bytes());
        property(out, "Recipient_9_69D3E3674A265AA3F791129FA5025470", &leaf("Int64Property"), 0, &recipient.to_le_bytes());
        let (keys, values): (Vec<&str>, Vec<&str>) = match from {
            Some(name) => (vec!["Mentions", "RoleKey", "RoleName", "RoleColor", "SenderName"], vec!["", "VERIFIED", "Verified", "0.0_0.64_0.117032_1.0", name]),
            None => (vec!["PrintLevel", "PopNotification"], vec!["1", "true"]),
        };
        let mut headers = Vec::new();
        let array = |inner: &'static str, items: &[&str]| {
            let mut value = (items.len() as i32).to_le_bytes().to_vec();
            for item in items {
                string(&mut value, item);
            }
            (inner, value)
        };
        let (inner, value) = array("NameProperty", &keys);
        property(&mut headers, "Keys_4_684B7F944BB9F86D7A69248F1A2B42D6", &|out: &mut Vec<u8>| kind(out, "ArrayProperty", &[&leaf(inner)]), 0, &value);
        let (inner, value) = array("StrProperty", &values);
        property(&mut headers, "Values_7_6D2A21D5401EA6DBC7AFADA7671EE69D", &|out: &mut Vec<u8>| kind(out, "ArrayProperty", &[&leaf(inner)]), 0, &value);
        none(&mut headers);
        property(out, "Headers_22_807CED3C4750F35294019DB909EE8FB9", &|out: &mut Vec<u8>| kind(out, "StructProperty", &[&leaf("Tot_S_ChatHeader")]), 0, &headers);
        let mut content = Vec::new();
        string(&mut content, text);
        property(out, "Content_18_7D901446476A1B8517A2698E15E3398A", &leaf("StrProperty"), 0, &content);
        let mut edited = Vec::new();
        string(&mut edited, "");
        property(out, "Edited_21_15AB53314E7DED6B1745E8B2E936AED1", &leaf("StrProperty"), 0, &edited);
        none(out);
    }

    fn cache_file(channel: i64, said: &[(Option<&str>, &str)]) -> Vec<u8> {
        cache_file_to(channel, &said.iter().map(|(from, text)| (*from, *text, 0)).collect::<Vec<_>>())
    }

    /// A cache file whose messages each name a recipient: 0 for everyone.
    fn cache_file_to(channel: i64, said: &[(Option<&str>, &str, i64)]) -> Vec<u8> {
        let mut list = (said.len() as i32).to_le_bytes().to_vec();
        for (from, text, recipient) in said {
            message_bytes(&mut list, channel, *from, text, *recipient);
        }
        let mut body = Vec::new();
        property(&mut body, "Cache", &|out: &mut Vec<u8>| kind(out, "ArrayProperty", &[&|out: &mut Vec<u8>| kind(out, "StructProperty", &[&leaf("Tot_S_ChatMessageCache")])]), 0, &list);
        none(&mut body);
        file(CLASS, &body)
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mosaic-scuttlebutt-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        dir
    }

    fn cache(saved: &Path, folder: &str) -> PathBuf {
        let path = CACHE.iter().fold(saved.to_path_buf(), |path, part| path.join(part)).join(folder);
        std::fs::create_dir_all(&path).expect("cache");
        path
    }

    #[test]
    fn the_folder_written_last_is_read_with_who_said_what_in_order() {
        let saved = scratch("read");
        assert_eq!(hear(&saved), Heard::Absent, "no ToT, no chat");
        std::fs::write(cache(&saved, "OLDER").join("Channel_0_203.sav"), cache_file(203, &[(Some("Old"), "from an old world")])).expect("write");
        std::thread::sleep(std::time::Duration::from_millis(50));
        let said = [(None, "Someone joined the server"), (Some("Someone"), "Testy Test Test"), (Some("Someone"), "HOLLLLLA"), (None, "Someone left the server")];
        std::fs::write(cache(&saved, "NEWER").join("Channel_0_52.sav"), cache_file(52, &said)).expect("write");
        let Heard::Read(chat) = hear(&saved) else { panic!("{:?}", hear(&saved)) };
        assert!(chat.folder.ends_with("NEWER"));
        assert_eq!(chat.channels.len(), 1);
        let channel = &chat.channels[0];
        assert_eq!((channel.channel, channel.earlier), (52, 0));
        let shown: Vec<(Option<&str>, &str)> = channel.messages.iter().map(|message| (message.from.as_deref(), message.text.as_str())).collect();
        assert_eq!(shown, said);
        std::fs::remove_dir_all(saved).expect("clean up");
    }

    #[test]
    fn a_file_that_cant_be_read_says_so_and_never_shows_as_no_chat() {
        let saved = scratch("bad");
        let folder = cache(&saved, "ONE");
        let mut cut = cache_file(52, &[(Some("Someone"), "hello")]);
        cut.truncate(cut.len() - 30);
        std::fs::write(folder.join("Channel_0_52.sav"), cut).expect("write");
        let Heard::Unreadable { why, .. } = hear(&saved) else { panic!("a file cut short isn't readable") };
        assert!(why.contains("ends early"), "{why}");

        std::fs::write(folder.join("Channel_0_52.sav"), cache_file(53, &[(Some("Someone"), "hello")])).expect("write");
        let Heard::Unreadable { why, .. } = hear(&saved) else { panic!("a message for another channel") };
        assert!(why.contains("channel 53"), "{why}");

        let mut empty = Vec::new();
        none(&mut empty);
        std::fs::write(folder.join("Channel_0_52.sav"), file("/Game/Other.Other_C", &empty)).expect("write");
        let Heard::Unreadable { why, .. } = hear(&saved) else { panic!("another class") };
        assert!(why.contains("not ToT's chat cache"), "{why}");
        std::fs::remove_dir_all(saved).expect("clean up");
    }

    #[test]
    fn a_long_chat_sends_its_newest_messages_and_counts_the_rest() {
        let long = "x".repeat(1000);
        let said: Vec<(Option<&str>, &str)> = (0..100).map(|_| (Some("Someone"), long.as_str())).collect();
        let saved = scratch("long");
        std::fs::write(cache(&saved, "ONE").join("Channel_0_52.sav"), cache_file(52, &said)).expect("write");
        let Heard::Read(chat) = hear(&saved) else { panic!("read") };
        let channel = &chat.channels[0];
        assert!(channel.earlier > 0 && channel.messages.len() + channel.earlier == 100);
        let sent: usize = channel.messages.iter().map(|message| message.text.len()).sum();
        assert!(sent <= BUDGET, "{sent}");
        std::fs::remove_dir_all(saved).expect("clean up");
    }

    #[test]
    fn a_private_message_is_never_sent() {
        let saved = scratch("private");
        let said = [(Some("Someone"), "to everyone", 0), (Some("Someone"), "just for you", 177), (None, "Someone left the server", 0)];
        std::fs::write(cache(&saved, "ONE").join("Channel_0_52.sav"), cache_file_to(52, &said)).expect("write");
        let Heard::Read(chat) = hear(&saved) else { panic!("read") };
        let texts: Vec<&str> = chat.channels[0].messages.iter().map(|message| message.text.as_str()).collect();
        assert_eq!(texts, ["to everyone", "Someone left the server"]);
        assert_eq!(chat.channels[0].earlier, 0, "not counted as older either");
        std::fs::remove_dir_all(saved).expect("clean up");
    }

    #[test]
    fn only_channel_files_are_read() {
        assert_eq!(channel_of("Channel_0_52.sav"), Some(52));
        assert_eq!(channel_of("Channel_0_52.sav.tmp"), None);
        assert_eq!(channel_of("Owner.sav"), None);
    }
}
