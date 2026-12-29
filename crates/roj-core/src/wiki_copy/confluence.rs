//! Reads a Confluence space through the person's own tool, `confluence-cli`, with GET requests
//! only. Data Center answers `content` and `space`; Cloud took both away and answers its second
//! interface, `api/v2`, so each has its own requests and both end in the same records.

use super::choose::{Place, Reading};
use crate::clock;
use crate::error::{Error, Kind, Result};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// How many pages one request names.
const WINDOW: usize = 50;
/// With their text, some servers give at most this many.
const TEXTS: usize = 25;
/// How many pages are asked for before the wiki counts as one that gives no page's text. One is
/// too few: that very page may have lost its text too, and it would be asked for in every update.
const OTHERS: usize = 5;
const SETTINGS: &str =
    "restrictions.read.restrictions.user,restrictions.read.restrictions.group,metadata.labels";
/// From the tool's own `rest/api/` to Cloud's second interface.
const V2: &str = "../../api/v2/";

/// Why a request gave nothing.
pub(crate) enum Failure {
    /// The wiki has no such thing, or does not show it to this person.
    Missing,
    /// The wiki has the thing and does not let the caller view it, who may be signed out by now. The
    /// error is for a request the update cannot do without.
    NotShown(Error),
    /// It answered with something else than Confluence's own answers, such as a sign-in page.
    NotConfluence,
    /// It answered 500, as it also does each time for one page whose text it cannot give. The
    /// error is for every other request.
    Broke(Error),
    Other(Error),
}

/// One GET request: a path below `rest/api/`, and its fields.
pub(crate) trait Ask {
    fn get(&self, path: &str, fields: &[(&str, &str)]) -> std::result::Result<Value, Failure>;
}

/// A page as the wiki lists it.
#[derive(Debug, Clone)]
pub(crate) struct Listed {
    pub id: String,
    pub title: String,
    /// The page's address below the wiki's own.
    pub path: String,
    pub version: u64,
    /// When it last changed, RFC 3339; empty when the wiki did not say.
    pub changed: String,
    pub labels: Vec<String>,
    pub place: Place,
}

/// A page with its text, as Confluence stores it.
pub(crate) struct Text {
    pub page: Listed,
    /// None when the wiki answers 500 for it and still shows the page without it.
    pub storage: Option<String>,
}

pub(crate) struct Space {
    /// The wiki's address.
    pub site: String,
    /// Cloud's number for the space; none on Data Center.
    cloud: Option<String>,
    key: String,
}

fn broken(what: &str) -> Error {
    Error::new(
        Kind::Parse,
        format!("the wiki's answer is not whole: {what}"),
    )
    .next("run it again; nothing was changed")
}

/// A failed request as the end of the update.
fn fatal(failure: Failure) -> Error {
    match failure {
        Failure::Missing => broken("something it listed is not there"),
        Failure::NotConfluence => Error::new(
            Kind::Network,
            "the wiki answered with something else than its own data, often a sign-in page",
        )
        .next("sign in to the wiki's tool again, then run it again"),
        Failure::NotShown(e) | Failure::Broke(e) | Failure::Other(e) => e,
    }
}

/// A page or folder this person may not view. What the wiki would say of it stays unknown, but
/// that alone is a restriction on everything below it.
const NOT_SHOWN: Place = Place {
    reading: Reading::Restricted,
    above: Some(Vec::new()),
};

/// One page or folder; none when the wiki has no such thing or does not show it.
fn if_shown(answer: std::result::Result<Value, Failure>) -> Result<Option<Value>> {
    match answer {
        Ok(v) => Ok(Some(v)),
        Err(Failure::Missing | Failure::NotShown(_)) => Ok(None),
        Err(e) => Err(fatal(e)),
    }
}

fn storage(v: &Value) -> Option<&str> {
    v.pointer("/body/storage/value").and_then(Value::as_str)
}

fn text_at<'a>(v: &'a Value, path: &str) -> &'a str {
    v.pointer(path).and_then(Value::as_str).unwrap_or_default()
}

/// Every item of a list, which must hold as many as it says.
fn results(v: &Value) -> Result<&Vec<Value>> {
    let items = v["results"]
        .as_array()
        .ok_or_else(|| broken("a list without its items"))?;
    let said = v["size"].as_u64();
    if said.is_some_and(|n| usize::try_from(n) != Ok(items.len())) {
        return Err(broken("a list holds fewer items than it says"));
    }
    Ok(items)
}

/// A page's or folder's number. It becomes a file's name and part of a request.
fn number(v: &Value) -> Result<String> {
    let id = match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    };
    if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(broken("a page without its number"));
    }
    Ok(id)
}

/// The value of `name` in the address of a list's next part; none when there is no next part.
fn next_part(v: &Value, name: &str) -> Result<Option<String>> {
    let Some(next) = v.pointer("/_links/next").filter(|n| !n.is_null()) else {
        return Ok(None);
    };
    let value = next
        .as_str()
        .and_then(|n| n.split_once('?'))
        .and_then(|(_, query)| {
            query
                .split('&')
                .find_map(|f| f.strip_prefix(name)?.strip_prefix('='))
        })
        .and_then(decoded)
        // It goes into a command line, which Windows gives to its command processor.
        .filter(|c| {
            !c.is_empty()
                && c.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "._~:/+=-".contains(c))
        });
    value
        .map(Some)
        .ok_or_else(|| broken("the address of its next part cannot be read"))
}

fn decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Who may read it: open only when both lists are there, whole and empty.
fn reading(v: &Value) -> Reading {
    let mut all_empty = true;
    for who in ["user", "group"] {
        let list = &v["restrictions"]["read"]["restrictions"][who];
        match (list["results"].as_array(), list["size"].as_u64()) {
            (Some(named), size) if !named.is_empty() || size.is_some_and(|n| n > 0) => {
                return Reading::Restricted;
            }
            (Some(_), Some(0)) => {}
            _ => all_empty = false,
        }
    }
    if all_empty {
        Reading::Open
    } else {
        Reading::Unknown
    }
}

fn labels(v: &Value) -> Vec<String> {
    v.pointer("/metadata/labels/results")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|l| l["name"].as_str().map(str::to_string))
        .collect()
}

fn when(text: &str) -> String {
    clock::parse(text).map(clock::rfc3339).unwrap_or_default()
}

fn version(v: &Value) -> Result<u64> {
    v.pointer("/version/number")
        .and_then(Value::as_u64)
        .ok_or_else(|| broken("a page without its version"))
}

/// A page as Data Center gives it.
fn server_page(v: &Value) -> Result<Listed> {
    let above = v["ancestors"]
        .as_array()
        .map(|a| a.iter().map(|p| number(&p["id"])).collect::<Result<_>>())
        .transpose()?;
    Ok(Listed {
        id: number(&v["id"])?,
        title: text_at(v, "/title").to_string(),
        path: text_at(v, "/_links/webui").to_string(),
        version: version(v)?,
        changed: when(text_at(v, "/version/when")),
        labels: labels(v),
        place: Place {
            reading: reading(v),
            above,
        },
    })
}

/// A page of Data Center's with its text; none when the answer has no text.
fn server_text(v: &Value) -> Result<Option<Text>> {
    let Some(storage) = storage(v) else {
        return Ok(None);
    };
    Ok(Some(Text {
        page: server_page(v)?,
        storage: Some(storage.to_string()),
    }))
}

/// A page as Cloud gives it, which says nothing yet about who may read it.
fn cloud_page(v: &Value) -> Result<Listed> {
    Ok(Listed {
        id: number(&v["id"])?,
        title: text_at(v, "/title").to_string(),
        path: text_at(v, "/_links/webui").to_string(),
        version: version(v)?,
        changed: when(text_at(v, "/version/createdAt")),
        labels: Vec::new(),
        place: Place {
            reading: Reading::Unknown,
            above: cloud_above(v)?,
        },
    })
}

/// The nearest place above a Cloud page or folder: none known unless the wiki names the field.
fn cloud_above(v: &Value) -> Result<Option<Vec<String>>> {
    match v.get("parentId") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(Vec::new())),
        Some(id) => Ok(Some(vec![number(id)?])),
    }
}

pub(crate) fn find_space(ask: &dyn Ask, key: &str) -> Result<Space> {
    let no_space = || {
        Error::new(
            Kind::NotFound,
            format!("the wiki shows no space {key} to this sign-in"),
        )
        .next("check the space's key in a page's address, and that the wiki's tool is signed in")
    };
    let cloud = match ask.get(&format!("{V2}spaces"), &[("keys", key)]) {
        Ok(v) => Some(v),
        // Data Center has no second interface, and what stands before it may answer in its place.
        Err(Failure::Missing | Failure::NotConfluence) => None,
        Err(e) => return Err(fatal(e)),
    };
    let (found, id) = if let Some(v) = cloud {
        let own = results(&v)?.iter().find(|s| s["key"] == key).cloned();
        let mut own = own.ok_or_else(no_space)?;
        let id = number(&own["id"])?;
        own["_links"]["base"] = v["_links"]["base"].clone();
        (own, Some(id))
    } else {
        match ask.get(&format!("space/{key}"), &[]) {
            Ok(v) => (v, None),
            Err(Failure::Missing) => return Err(no_space()),
            Err(e) => return Err(fatal(e)),
        }
    };
    if found["key"] != key {
        return Err(no_space());
    }
    match text_at(&found, "/type") {
        "" => return Err(broken("the space without its kind")),
        "personal" => {
            return Err(
                Error::new(Kind::Refused, format!("{key} is someone's personal space"))
                    .next("copy a team's space instead"),
            );
        }
        _ => {}
    }
    let site = text_at(&found, "/_links/base").trim_end_matches('/');
    if !site.starts_with("http") {
        return Err(broken("the space without the wiki's address"));
    }
    Ok(Space {
        site: site.to_string(),
        cloud: id,
        key: key.to_string(),
    })
}

/// The pages of a space, and what else stands above them.
pub(crate) struct Listing {
    pub pages: BTreeMap<String, Listed>,
    /// Folders, and pages the list left out, that a listed page names above it.
    pub others: BTreeMap<String, Place>,
}

impl Listing {
    pub(crate) fn places(&self) -> BTreeMap<String, Place> {
        let pages = self
            .pages
            .iter()
            .map(|(id, p)| (id.clone(), p.place.clone()));
        self.others
            .iter()
            .map(|(id, p)| (id.clone(), p.clone()))
            .chain(pages)
            .collect()
    }
}

impl Space {
    /// Every current page of the space. A failed or cut-off request is the end: a list that is
    /// not whole never comes back as one.
    pub(crate) fn list(&self, ask: &dyn Ask) -> Result<Listing> {
        let mut listing = match &self.cloud {
            None => self.list_server(ask)?,
            Some(id) => list_cloud(ask, id)?,
        };
        if listing.pages.is_empty() {
            return Err(Error::new(
                Kind::NotFound,
                format!(
                    "the wiki lists no page of space {} for this sign-in",
                    self.key
                ),
            )
            .next("check that the wiki's tool is signed in; nothing was changed"));
        }
        self.look_up_above(ask, &mut listing)?;
        Ok(listing)
    }

    fn list_server(&self, ask: &dyn Ask) -> Result<Listing> {
        let mut pages = BTreeMap::new();
        self.walk_server(ask, WINDOW, "", |v| {
            let page = server_page(v)?;
            pages.insert(page.id.clone(), page);
            Ok(())
        })?;
        Ok(Listing {
            pages,
            others: BTreeMap::new(),
        })
    }

    /// Gives `each` every item of Data Center's list, to its very end.
    fn walk_server(
        &self,
        ask: &dyn Ask,
        limit: usize,
        more: &str,
        mut each: impl FnMut(&Value) -> Result<()>,
    ) -> Result<()> {
        let mut start = 0_usize;
        let expand = format!("version,ancestors,{SETTINGS}{more}");
        let limit = limit.to_string();
        loop {
            let from = start.to_string();
            let fields = [
                ("spaceKey", self.key.as_str()),
                ("type", "page"),
                ("status", "current"),
                ("limit", &limit),
                ("start", &from),
                ("expand", &expand),
            ];
            let v = ask.get("content", &fields).map_err(fatal)?;
            results(&v)?.iter().try_for_each(&mut each)?;
            // Not counted here: a server leaves out pages it may not show and counts them.
            let Some(next) = next_part(&v, "start")? else {
                return Ok(());
            };
            let next = next.parse().unwrap_or(0);
            if next <= start {
                return Err(broken("its list does not go on"));
            }
            start = next;
        }
    }

    /// Asks for each place named above a page and not listed, until no new one is named. One the
    /// wiki refuses to show counts as restricted, and one it does not have stays unknown.
    fn look_up_above(&self, ask: &dyn Ask, listing: &mut Listing) -> Result<()> {
        let mut asked = BTreeSet::new();
        loop {
            let unknown: BTreeSet<String> = listing
                .places()
                .values()
                .filter_map(|p| p.above.as_ref())
                .flatten()
                .filter(|id| !listing.pages.contains_key(*id) && !listing.others.contains_key(*id))
                .filter(|id| !asked.contains(*id))
                .cloned()
                .collect();
            if unknown.is_empty() {
                return Ok(());
            }
            for id in unknown {
                let place = if self.cloud.is_some() {
                    cloud_place(ask, &id)?
                } else {
                    self.server_place(ask, &id)?
                };
                if let Some(place) = place {
                    listing.others.insert(id.clone(), place);
                }
                asked.insert(id);
            }
        }
    }

    fn server_place(&self, ask: &dyn Ask, id: &str) -> Result<Option<Place>> {
        let answer = self.server_answer(ask, id, "");
        if let Err(Failure::NotShown(_)) = answer {
            return Ok(Some(NOT_SHOWN));
        }
        let page = if_shown(answer)?;
        page.map(|v| Ok(server_page(&v)?.place)).transpose()
    }

    /// A page of another space, or one that is no longer current, counts as missing.
    fn server_answer(
        &self,
        ask: &dyn Ask,
        id: &str,
        more: &str,
    ) -> std::result::Result<Value, Failure> {
        let expand = format!("version,ancestors,space,{SETTINGS}{more}");
        let path = format!("content/{id}");
        let v = ask.get(&path, &[("expand", &expand)])?;
        if text_at(&v, "/space/key") != self.key || v["status"] != "current" {
            return Err(Failure::Missing);
        }
        Ok(v)
    }

    /// Whether a page the list no longer names is still a current page of the space, which means
    /// the list was not whole.
    pub(crate) fn still_there(&self, ask: &dyn Ask, id: &str) -> Result<bool> {
        let Some(space) = &self.cloud else {
            return Ok(if_shown(self.server_answer(ask, id, ""))?.is_some());
        };
        let v = if_shown(ask.get(&format!("{V2}pages/{id}"), &[]))?;
        Ok(v.is_some_and(|v| {
            v["status"] == "current" && number(&v["spaceId"]).is_ok_and(|s| s == *space)
        }))
    }

    /// Asked when the wiki could not give some page's text. A wiki that can give no text at all
    /// answers just the same for each page, so it has to give one of `others`, as it did before.
    pub(crate) fn still_gives_texts(&self, ask: &dyn Ask, others: &[&String]) -> Result<()> {
        for id in others.iter().take(OTHERS) {
            let answer = match &self.cloud {
                None => ask.get(&format!("content/{id}"), &[("expand", "body.storage")]),
                Some(_) => cloud_answer(ask, id),
            };
            match answer {
                Err(Failure::Broke(_)) => {}
                answer => {
                    if if_shown(answer)?.is_some_and(|v| storage(&v).is_some()) {
                        return Ok(());
                    }
                }
            }
        }
        Err(Error::new(
            Kind::Network,
            "the wiki answers 500 for the text of every page asked for, so the fault is not in one page",
        )
        .next("run it again later; nothing was changed"))
    }

    /// Asked once every page is read. To a caller whose sign-in has ended, a wiki answers that
    /// pages may not be viewed, are missing or are not in a list, just as it does for pages that
    /// were restricted or deleted. Whoever still sees the space sees each page nothing restricts.
    pub(crate) fn still_shown(&self, ask: &dyn Ask) -> Result<()> {
        match find_space(ask, &self.key) {
            Ok(_) => Ok(()),
            Err(e) if e.kind == Kind::NotFound => Err(Error::new(
                Kind::Network,
                format!(
                    "the wiki stopped showing space {} during the update, as when a sign-in ends",
                    self.key
                ),
            )
            .next("sign in to the wiki's tool again, then run it again; nothing was changed")),
            Err(e) => Err(e),
        }
    }

    /// The text of these pages, with who may read them as the wiki says it now. A page that went
    /// away since the list, which had `listed` pages, is not in the answer.
    pub(crate) fn texts(&self, ask: &dyn Ask, ids: &[String], listed: usize) -> Result<Vec<Text>> {
        let mut out = Vec::new();
        // The search knows nothing of some spaces. Asking for each page of a whole space by itself
        // takes ten times as long as its list with the texts, which is only right for most pages.
        if self.cloud.is_none() && ids.len() * 2 > listed {
            let due: BTreeSet<&String> = ids.iter().collect();
            self.walk_server(ask, TEXTS, ",body.storage", |v| {
                if due.contains(&number(&v["id"])?) {
                    out.extend(server_text(v)?);
                }
                Ok(())
            })?;
        }
        let got: BTreeSet<String> = out.iter().map(|t: &Text| t.page.id.clone()).collect();
        let ids: Vec<String> = ids
            .iter()
            .filter(|id| !got.contains(*id))
            .cloned()
            .collect();
        for part in ids.chunks(TEXTS) {
            let mut got = if self.cloud.is_some() {
                cloud_texts(ask, part)?
            } else {
                self.server_texts(ask, part)?
            };
            for id in part {
                out.extend(got.remove(id));
            }
        }
        Ok(out)
    }

    fn server_texts(&self, ask: &dyn Ask, ids: &[String]) -> Result<BTreeMap<String, Text>> {
        let mut got = BTreeMap::new();
        let v = ask
            .get(
                "content/search",
                &[
                    ("cql", &format!("id in ({})", ids.join(","))),
                    ("limit", &TEXTS.to_string()),
                    (
                        "expand",
                        &format!("body.storage,version,ancestors,{SETTINGS}"),
                    ),
                ],
            )
            .map_err(fatal)?;
        for page in results(&v)? {
            if let Some(text) = server_text(page)? {
                got.insert(text.page.id.clone(), text);
            }
        }
        // The search is an index of its own, which may not know a new page yet. A page whose text
        // the wiki cannot give is missing from it too, and from the list, without a word.
        for id in ids {
            if got.contains_key(id) {
                continue;
            }
            let mut answer = self.server_answer(ask, id, ",body.storage");
            let textless = matches!(answer, Err(Failure::Broke(_)));
            if textless {
                answer = self.server_answer(ask, id, "");
            }
            let Some(v) = if_shown(answer)? else {
                continue;
            };
            let storage = storage(&v).map(str::to_string);
            if storage.is_none() && !textless {
                return Err(broken("a page without its text"));
            }
            let page = server_page(&v)?;
            got.insert(id.clone(), Text { page, storage });
        }
        Ok(got)
    }
}

fn list_cloud(ask: &dyn Ask, space: &str) -> Result<Listing> {
    let mut pages: BTreeMap<String, Listed> = BTreeMap::new();
    let mut cursor: Option<String> = None;
    let mut seen = BTreeSet::new();
    let limit = WINDOW.to_string();
    loop {
        let mut fields = vec![("status", "current"), ("limit", limit.as_str())];
        fields.extend(cursor.as_deref().map(|c| ("cursor", c)));
        let v = ask
            .get(&format!("{V2}spaces/{space}/pages"), &fields)
            .map_err(fatal)?;
        for page in results(&v)? {
            let page = cloud_page(page)?;
            pages.insert(page.id.clone(), page);
        }
        let Some(next) = next_part(&v, "cursor")? else {
            break;
        };
        if !seen.insert(next.clone()) {
            return Err(broken("its list does not go on"));
        }
        cursor = Some(next);
    }
    let ids: Vec<String> = pages.keys().cloned().collect();
    for (id, (reading, labels)) in cloud_settings(ask, &ids)? {
        if let Some(page) = pages.get_mut(&id) {
            page.place.reading = reading;
            page.labels = labels;
        }
    }
    Ok(Listing {
        pages,
        others: BTreeMap::new(),
    })
}

fn cloud_answer(ask: &dyn Ask, id: &str) -> std::result::Result<Value, Failure> {
    ask.get(&format!("{V2}pages/{id}"), &[("body-format", "storage")])
}

fn cloud_texts(ask: &dyn Ask, ids: &[String]) -> Result<BTreeMap<String, Text>> {
    let mut found = Vec::new();
    let mut textless = BTreeSet::new();
    let named: Vec<String> = ids.iter().map(|id| format!("id={id}")).collect();
    let path = format!("{V2}pages?{}", named.join("&"));
    let limit = WINDOW.to_string();
    let v = ask
        .get(&path, &[("body-format", "storage"), ("limit", &limit)])
        .map_err(fatal)?;
    found.extend(results(&v)?.iter().cloned());
    for id in ids {
        if !found
            .iter()
            .any(|p| number(&p["id"]).is_ok_and(|n| n == *id))
        {
            let mut answer = cloud_answer(ask, id);
            if let Err(Failure::Broke(_)) = answer {
                textless.insert(id.clone());
                answer = ask.get(&format!("{V2}pages/{id}"), &[]);
            }
            found.extend(if_shown(answer)?);
        }
    }
    let mut settings = cloud_settings(ask, ids)?;
    let mut got = BTreeMap::new();
    for v in found {
        let mut page = cloud_page(&v)?;
        if v["status"] != "current" {
            continue;
        }
        let storage = storage(&v).map(str::to_string);
        if storage.is_none() && !textless.contains(&page.id) {
            return Err(broken("a page without its text"));
        }
        if let Some((reading, labels)) = settings.remove(&page.id) {
            page.place.reading = reading;
            page.labels = labels;
        }
        got.insert(page.id.clone(), Text { page, storage });
    }
    Ok(got)
}

/// Who may read each of these Cloud pages, and their labels.
fn cloud_settings(
    ask: &dyn Ask,
    ids: &[String],
) -> Result<BTreeMap<String, (Reading, Vec<String>)>> {
    let mut out = BTreeMap::new();
    for part in ids.chunks(WINDOW) {
        let v = ask
            .get(
                "content/search",
                &[
                    ("cql", &format!("id in ({})", part.join(","))),
                    ("limit", &WINDOW.to_string()),
                    ("expand", SETTINGS),
                ],
            )
            .map_err(fatal)?;
        for page in results(&v)? {
            out.insert(number(&page["id"])?, (reading(page), labels(page)));
        }
        for id in part {
            if out.get(id).is_none_or(|(r, _)| *r == Reading::Unknown) {
                let reading = cloud_state(ask, "pages", id)?;
                let labels = out.remove(id).map(|(_, l)| l).unwrap_or_default();
                out.insert(id.clone(), (reading, labels));
            }
        }
    }
    Ok(out)
}

fn cloud_state(ask: &dyn Ask, kind: &str, id: &str) -> Result<Reading> {
    let v = if_shown(ask.get(&format!("{V2}{kind}/{id}/restriction-state"), &[]))?;
    Ok(match v.as_ref().and_then(|v| v["state"].as_str()) {
        Some("OPEN" | "EDIT_RESTRICTED") => Reading::Open,
        Some("VIEW_RESTRICTED") => Reading::Restricted,
        _ => Reading::Unknown,
    })
}

/// A Cloud place that is no listed page: most often a folder. Its number does not say what it
/// is, so each kind that can hold a page is asked for.
fn cloud_place(ask: &dyn Ask, id: &str) -> Result<Option<Place>> {
    for kind in ["folders", "pages", "whiteboards", "databases", "embeds"] {
        let answer = ask.get(&format!("{V2}{kind}/{id}"), &[]);
        if let Err(Failure::NotShown(_)) = answer {
            return Ok(Some(NOT_SHOWN));
        }
        let Some(v) = if_shown(answer)? else {
            continue;
        };
        return Ok(Some(Place {
            reading: cloud_state(ask, kind, id)?,
            above: cloud_above(&v)?,
        }));
    }
    Ok(None)
}
