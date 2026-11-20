//! Steam's Workshop, asked through its keyless Web API (`GetPublishedFileDetails`) what each
//! Workshop item's current content is (`docs/evidence/conan-branches-2026-11-19.md` §3). The
//! answer's content id (`hcontent_file`) is what the install's own manifest records as an item's
//! `manifest` when it's current. Only ids are sent; the author's Steam id in the answer is never
//! kept.

use serde::Deserialize;

use crate::error::{Code, Error, Result};
use crate::os::web::{self, Ask};

const HOST: &str = "api.steampowered.com";
const PATH: &str = "/ISteamRemoteStorage/GetPublishedFileDetails/v1/";
/// The most of an answer read: each item carries its whole description, kilobytes apiece.
const MOST: usize = 32 * 1024 * 1024;
/// Steam's `result` for an item that exists (EResult OK).
const FOUND: u32 = 1;

/// What Steam says of one item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub id: String,
    /// The item's current content id; None when Steam doesn't have the item (`result` not 1).
    pub content: Option<String>,
    pub title: Option<String>,
    /// Steam's result code: 1 found, 9 no such item, others as Steam defines them.
    pub result: u32,
}

#[derive(Deserialize)]
struct Answer {
    response: Response,
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    publishedfiledetails: Vec<Detail>,
}

#[derive(Deserialize)]
struct Detail {
    publishedfileid: String,
    result: u32,
    #[serde(default)]
    hcontent_file: Option<String>,
    #[serde(default)]
    title: Option<String>,
}

/// Asks Steam for each item's current content. Every id must come back, once: anything else is
/// an error, never a partial answer taken as whole.
pub fn published(ids: &[String]) -> Result<Vec<Published>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let answer = web::ask(HOST, PATH, Ask::PostForm(&form(ids)), MOST)?;
    if answer.status != 200 {
        return Err(Error::new(Code::WorkshopUnanswered, format!("Steam's Workshop answered {}", answer.status)).with("status", answer.status));
    }
    read(&answer.body, ids)
}

/// The form body: `itemcount`, then `publishedfileids[n]`. Ids are digits only, as
/// `modlist::kind` reads them from a line's folder, so nothing in them needs escaping.
fn form(ids: &[String]) -> String {
    let mut form = format!("itemcount={}", ids.len());
    for (index, id) in ids.iter().enumerate() {
        form.push_str(&format!("&publishedfileids%5B{index}%5D={id}"));
    }
    form
}

fn read(body: &[u8], ids: &[String]) -> Result<Vec<Published>> {
    let unreadable = |why: String| Error::new(Code::WorkshopUnanswered, format!("Steam's Workshop answer can't be read: {why}"));
    let answer: Answer = serde_json::from_slice(body).map_err(|error| unreadable(error.to_string()))?;
    let details = answer.response.publishedfiledetails;
    if details.len() != ids.len() {
        return Err(unreadable(format!("{} items asked, {} answered", ids.len(), details.len())));
    }
    ids.iter()
        .map(|id| {
            let detail = details.iter().find(|detail| &detail.publishedfileid == id).ok_or_else(|| unreadable(format!("item {id} wasn't answered")))?;
            let found = detail.result == FOUND;
            Ok(Published {
                id: id.clone(),
                content: if found { detail.hcontent_file.clone().filter(|content| !content.is_empty()) } else { None },
                title: detail.title.clone(),
                result: detail.result,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Steam's answer of 2026-11-19 for two items, trimmed to the fields read (the author's id
    /// and the descriptions left out).
    const ANSWER: &str = r#"{"response":{"result":1,"resultcount":2,"publishedfiledetails":[
        {"publishedfileid":"3721090132","result":1,"hcontent_file":"971376401902372737","title":"Tot ! Enhanced Sudo 1.3.85","time_updated":1793135402},
        {"publishedfileid":"1","result":9}]}}"#;

    #[test]
    fn each_item_s_content_is_read_and_a_missing_item_has_none() {
        let ids = vec!["3721090132".to_string(), "1".to_string()];
        let items = read(ANSWER.as_bytes(), &ids).expect("read");
        assert_eq!(items[0].content.as_deref(), Some("971376401902372737"));
        assert_eq!(items[0].title.as_deref(), Some("Tot ! Enhanced Sudo 1.3.85"));
        assert_eq!(items[1], Published { id: "1".into(), content: None, title: None, result: 9 });
    }

    #[test]
    fn an_answer_missing_an_item_is_an_error_never_partial() {
        let ids = vec!["3721090132".to_string(), "1".to_string(), "2".to_string()];
        assert_eq!(read(ANSWER.as_bytes(), &ids).expect_err("short").code(), Code::WorkshopUnanswered);
        assert_eq!(read(b"<html>busy</html>", &ids[..1]).expect_err("not json").code(), Code::WorkshopUnanswered);
        assert_eq!(form(&ids[..2]), "itemcount=2&publishedfileids%5B0%5D=3721090132&publishedfileids%5B1%5D=1");
        assert_eq!(published(&[]).expect("nothing to ask"), Vec::new());
    }
}
