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
    /// The app the item is for; 440900 for a Conan mod.
    pub app: Option<u32>,
    /// Its picture, only when it's on Steam's one image host (A4.3 opening, item 3).
    pub picture: Option<String>,
}

/// Steam's image host, the only one a picture is taken from (`conan-branches-2026-11-19.md` §3).
pub const PICTURE_HOST: &str = "https://images.steamusercontent.com/";

/// The game app Conan's Workshop items are for.
pub const CONAN_APP: u32 = 440900;

/// The Workshop id in what a person pasted: the id itself, or a Workshop link with `?id=` or
/// `&id=` (`steamcommunity.com/sharedfiles/filedetails/?id=…`). Digits only; None otherwise.
pub fn id_in(pasted: &str) -> Option<String> {
    let pasted = pasted.trim();
    let digits = |text: &str| -> Option<String> {
        let id: String = text.chars().take_while(char::is_ascii_digit).collect();
        (!id.is_empty() && id.len() <= 20).then_some(id)
    };
    if !pasted.is_empty() && pasted.bytes().all(|byte| byte.is_ascii_digit()) {
        return digits(pasted);
    }
    let host_ok = pasted.starts_with("https://steamcommunity.com/") || pasted.starts_with("http://steamcommunity.com/") || pasted.starts_with("steamcommunity.com/");
    if !host_ok {
        return None;
    }
    let (_, query) = pasted.split_once('?')?;
    query.split('&').find_map(|pair| pair.strip_prefix("id=")).and_then(digits)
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
    #[serde(default)]
    consumer_app_id: Option<u32>,
    #[serde(default)]
    preview_url: Option<String>,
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

/// One page of a Workshop search (`conan-mods.md`, amendment of 2026-11-20): Steam's
/// `IPublishedFileService/QueryFiles` with the user's own key, Conan's app, most popular first.
/// What the reply holds is read, never assumed: a field that isn't there is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub id: String,
    pub title: Option<String>,
    pub picture: Option<String>,
    pub size: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPage {
    /// How many items match, as Steam counts them.
    pub total: u64,
    pub items: Vec<Found>,
}

/// Results asked for per page.
pub const PER_PAGE: u32 = 30;
const SEARCH_PATH: &str = "/IPublishedFileService/QueryFiles/v1/";

/// One page (from 1) of the Workshop for `text`, or the most popular when it's empty: through the
/// Web API with the user's key when one is kept, else through Steam's own Workshop page, which
/// answers signed out (`conan-mods.md`, amendment of 2026-12-24).
pub fn search(key: Option<&str>, text: &str, page: u32) -> Result<SearchPage> {
    match key {
        Some(key) => search_with_key(key, text, page),
        None => browse(text, page),
    }
}

fn search_with_key(key: &str, text: &str, page: u32) -> Result<SearchPage> {
    // The key travels only to Steam, over HTTPS; it's never logged.
    let query = format!(
        "{SEARCH_PATH}?key={key}&appid={CONAN_APP}&query_type=0&numperpage={PER_PAGE}&page={}&return_previews=true&return_metadata=true&search_text={}",
        page.max(1),
        form_encode(&search_words(text))
    );
    let answer = web::ask(HOST, &query, Ask::Get, MOST)?;
    if answer.status == 401 || answer.status == 403 {
        return Err(Error::new(Code::WorkshopUnanswered, "Steam refused the Web API key").with("status", answer.status));
    }
    if answer.status != 200 {
        return Err(Error::new(Code::WorkshopUnanswered, format!("Steam's Workshop search answered {}", answer.status)).with("status", answer.status));
    }
    read_page(&answer.body)
}

const PAGE_HOST: &str = "steamcommunity.com";
/// The most of Steam's Workshop page read: one page of 30 results was 325 KB on 2026-12-24.
const PAGE_MOST: usize = 8 * 1024 * 1024;
/// Where the page carries its data (`docs/evidence/conan-branches-2026-11-19.md`, update of
/// 2026-12-24): one JSON script block.
const PAGE_DATA: &str = "id=\"valve-ssr-data\"";
/// The query in that block that holds the results.
const BROWSE_QUERY: &str = "workshop_browse";

/// One page of Steam's own Workshop browser for Conan, signed out, most popular this week first.
/// Undocumented: a page whose shape has changed is an error saying so, never an empty result.
fn browse(text: &str, page: u32) -> Result<SearchPage> {
    let path = format!(
        "/workshop/browse/?appid={CONAN_APP}&searchtext={}&browsesort=trend&section=readytouseitems&p={}",
        form_encode(&search_words(text)),
        page.max(1)
    );
    let answer = web::ask(PAGE_HOST, &path, Ask::Get, PAGE_MOST)?;
    if answer.status != 200 {
        return Err(Error::new(Code::WorkshopUnanswered, format!("Steam's Workshop page answered {}", answer.status)).with("status", answer.status));
    }
    read_browse(&answer.body)
}

/// The results in the page's data block. Only the fields Mosaic shows are read; the authors'
/// Steam ids and names in the same block are never kept.
fn read_browse(body: &[u8]) -> Result<SearchPage> {
    let changed = |why: &str| Error::new(Code::WorkshopUnanswered, format!("Steam's Workshop page has changed and its results can't be read: {why}"));
    let html = std::str::from_utf8(body).map_err(|_| changed("it isn't text"))?;
    let at = html.find(PAGE_DATA).ok_or_else(|| changed("its data block is missing"))?;
    let open = at + html[at..].find('>').ok_or_else(|| changed("its data block doesn't open"))? + 1;
    let close = open + html[open..].find("</script>").ok_or_else(|| changed("its data block doesn't close"))?;
    let block: PageBlock = serde_json::from_str(&html[open..close]).map_err(|error| changed(&error.to_string()))?;
    let queries: PageQueries = serde_json::from_str(&block.render_context.query_data).map_err(|error| changed(&error.to_string()))?;
    // The page's other queries hold data of their own shapes; only the search's is read.
    let state = queries
        .queries
        .into_iter()
        .find(|query| query.query_key.first().and_then(serde_json::Value::as_str) == Some(BROWSE_QUERY))
        .ok_or_else(|| changed("no search in its data"))?
        .state;
    let data = serde_json::from_value::<PageState>(state).map_err(|error| changed(&error.to_string()))?.data;
    if data.eresult != FOUND {
        return Err(Error::new(Code::WorkshopUnanswered, format!("Steam's Workshop page refused the search (result {})", data.eresult)).with("result", data.eresult));
    }
    Ok(SearchPage { total: data.total_count, items: data.results.into_iter().filter_map(found).collect() })
}

#[derive(Deserialize)]
struct PageBlock {
    #[serde(rename = "renderContext")]
    render_context: RenderContext,
}

#[derive(Deserialize)]
struct RenderContext {
    /// JSON within the JSON.
    #[serde(rename = "queryData")]
    query_data: String,
}

#[derive(Deserialize)]
struct PageQueries {
    queries: Vec<PageQuery>,
}

#[derive(Deserialize)]
struct PageQuery {
    #[serde(rename = "queryKey")]
    query_key: Vec<serde_json::Value>,
    state: serde_json::Value,
}

#[derive(Deserialize)]
struct PageState {
    data: BrowseData,
}

#[derive(Deserialize)]
struct BrowseData {
    eresult: u32,
    total_count: u64,
    results: Vec<SearchDetail>,
}

/// What's searched for: a pasted Workshop link is searched by its id, which Steam's search finds
/// (`docs/evidence/conan-branches-2026-11-19.md` §6); the link's own words would match nothing.
fn search_words(text: &str) -> String {
    id_in(text).unwrap_or_else(|| text.trim().to_string())
}

#[derive(Deserialize)]
struct SearchAnswer {
    response: SearchResponse,
}

#[derive(Deserialize)]
struct SearchResponse {
    #[serde(default)]
    total: u64,
    #[serde(default)]
    publishedfiledetails: Vec<SearchDetail>,
}

#[derive(Deserialize)]
struct SearchDetail {
    publishedfileid: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    preview_url: Option<String>,
    #[serde(default)]
    file_size: Option<String>,
}

fn read_page(body: &[u8]) -> Result<SearchPage> {
    let answer: SearchAnswer = serde_json::from_slice(body)
        .map_err(|error| Error::new(Code::WorkshopUnanswered, format!("Steam's Workshop search answer can't be read: {error}")))?;
    let items = answer.response.publishedfiledetails.into_iter().filter_map(found).collect();
    Ok(SearchPage { total: answer.response.total, items })
}

/// One result, as either search answers it: only an id of digits is one.
fn found(detail: SearchDetail) -> Option<Found> {
    (!detail.publishedfileid.is_empty() && detail.publishedfileid.bytes().all(|byte| byte.is_ascii_digit())).then(|| Found {
        id: detail.publishedfileid,
        title: detail.title,
        picture: detail.preview_url.filter(|url| url.starts_with(PICTURE_HOST)),
        size: detail.file_size.and_then(|size| size.parse().ok()),
    })
}

/// `application/x-www-form-urlencoded` for a query value.
fn form_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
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
                app: detail.consumer_app_id,
                picture: detail.preview_url.clone().filter(|url| url.starts_with(PICTURE_HOST)),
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
        {"publishedfileid":"3721090132","result":1,"hcontent_file":"971376401902372737","title":"Tot ! Enhanced Sudo 1.3.85","time_updated":1793135402,"preview_url":"https://images.steamusercontent.com/ugc/11586546675970747134/A4BAA8304825713A40BC71BF7039C1855EDF9FEC/"},
        {"publishedfileid":"1","result":9}]}}"#;

    #[test]
    fn each_item_s_content_is_read_and_a_missing_item_has_none() {
        let ids = vec!["3721090132".to_string(), "1".to_string()];
        let items = read(ANSWER.as_bytes(), &ids).expect("read");
        assert_eq!(items[0].content.as_deref(), Some("971376401902372737"));
        assert_eq!(items[0].title.as_deref(), Some("Tot ! Enhanced Sudo 1.3.85"));
        assert_eq!(items[0].app, None, "the trimmed answer leaves the app out");
        assert!(items[0].picture.as_deref().is_some_and(|url| url.starts_with(PICTURE_HOST)));
        assert_eq!(items[1], Published { id: "1".into(), content: None, title: None, result: 9, app: None, picture: None });
        let elsewhere = ANSWER.replace("https://images.steamusercontent.com/", "https://cdn.example/");
        assert_eq!(read(elsewhere.as_bytes(), &ids).expect("read")[0].picture, None, "only Steam's image host");
    }

    /// Steam's Workshop page of 2026-12-24, cut to its data block's shape: one result, the fields
    /// read, and a made-up author left in to show it isn't kept.
    fn page(data: &str) -> String {
        let queries = format!(r#"{{"mutations":[],"queries":[{{"queryKey":["app_admin_access",440900],"state":{{"data":false}}}},{{"queryKey":["workshop_browse",{{"page":1}},1],"state":{{"data":{data}}}}}]}}"#);
        let block = serde_json::json!({"route": "/workshop/browse", "loaderData": [], "renderContext": {"queryData": queries}});
        format!(r#"<html><body><script type="application/json" id="valve-ssr-data" nonce="n">{block}</script></body></html>"#)
    }

    #[test]
    fn steam_s_own_page_is_read_for_its_results_and_a_changed_page_is_said_to_be() {
        let html = page(r#"{"eresult":1,"current_page":1,"total_pages":27,"total_count":803,"creator_player_link_details":[{"public_data":{"steamid":"1","persona_name":"someone"}}],"results":[{"publishedfileid":"3858585382","creator":"1","title":"Roleplay_MasterMap_01","file_size":"6090526769","preview_url":"https://images.steamusercontent.com/ugc/1/"},{"publishedfileid":"","title":"no id"}]}"#);
        let found = read_browse(html.as_bytes()).expect("read");
        assert_eq!(found.total, 803);
        assert_eq!(found.items, vec![Found { id: "3858585382".into(), title: Some("Roleplay_MasterMap_01".into()), picture: Some("https://images.steamusercontent.com/ugc/1/".into()), size: Some(6_090_526_769) }]);
        let refused = read_browse(page(r#"{"eresult":2,"total_count":0,"results":[]}"#).as_bytes()).expect_err("refused");
        assert_eq!(refused.code(), Code::WorkshopUnanswered);
        for changed in ["<html>no data</html>".to_string(), page(r#"{"eresult":1}"#), html.replace("workshop_browse", "something_else")] {
            let error = read_browse(changed.as_bytes()).expect_err("a changed page");
            assert!(error.to_string().contains("has changed"), "{error}");
        }
    }

    #[test]
    fn a_pasted_id_or_workshop_link_names_an_item_and_nothing_else_does() {
        assert_eq!(id_in(" 3721090132 ").as_deref(), Some("3721090132"));
        assert_eq!(id_in("https://steamcommunity.com/sharedfiles/filedetails/?id=3721090132").as_deref(), Some("3721090132"));
        assert_eq!(id_in("https://steamcommunity.com/sharedfiles/filedetails/?l=en&id=3721090132&searchtext=").as_deref(), Some("3721090132"));
        assert_eq!(id_in("steamcommunity.com/workshop/filedetails/?id=42").as_deref(), Some("42"));
        assert_eq!(id_in("https://evil.example/?id=42"), None, "only Steam's own links");
        assert_eq!(id_in("https://steamcommunity.com/sharedfiles/filedetails/"), None);
        assert_eq!(id_in("Sudo"), None);
        assert_eq!(id_in(""), None);
        assert_eq!(search_words(" https://steamcommunity.com/sharedfiles/filedetails/?id=3721090132 "), "3721090132", "a link is searched by its id");
        assert_eq!(search_words(" Sudo "), "Sudo");
    }

    #[test]
    fn a_search_page_reads_what_steam_answered_and_nothing_it_didnt() {
        let body = br#"{"response":{"total":2,"publishedfiledetails":[
            {"publishedfileid":"864199675","title":"Pickup+","preview_url":"https://images.steamusercontent.com/ugc/1/2/","file_size":"1367081"},
            {"publishedfileid":"42","preview_url":"https://cdn.example/x.png"}]}}"#;
        let page = read_page(body).expect("read");
        assert_eq!(page.total, 2);
        assert_eq!(page.items[0], Found { id: "864199675".into(), title: Some("Pickup+".into()), picture: Some("https://images.steamusercontent.com/ugc/1/2/".into()), size: Some(1_367_081) });
        assert_eq!(page.items[1], Found { id: "42".into(), title: None, picture: None, size: None }, "only Steam's image host");
        assert_eq!(read_page(br#"{"response":{}}"#).expect("empty"), SearchPage { total: 0, items: Vec::new() });
        assert_eq!(form_encode("Tot ! Sudo&x"), "Tot+%21+Sudo%26x");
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
