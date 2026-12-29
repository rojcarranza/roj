//! Intent: the rules of the approved plan that hold in every case, each checked over every case
//! up to a bound: "no page with a read restriction, its own or from a page above, is in a
//! finished copy", also "when the setting cannot be read"; "an update that did not see the whole
//! list removes and publishes nothing"; "Roj replaces only a repository that is empty or carries
//! its marker"; "every search line belongs to a page in the same copy". And of issue 233: "a page
//! that is already in the copy stays there" when the wiki cannot give its text, and "a failure that
//! is not about one page still ends the update".
//! Layer: unit, on the functions that decide, with a wiki that answers in the two shapes
//! Confluence has; the end-to-end tests run the program once for each kind of case.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::choose::{Found, Place, Reading, open_places, refusal};
use super::confluence::{Ask, Failure, find_space};
use super::*;
use serde_json::json;
use std::cell::{Cell, RefCell};

const SITE: &str = "https://wiki.example.com";
const SPACE: &str = "OPS";
const READINGS: [Reading; 3] = [Reading::Open, Reading::Restricted, Reading::Unknown];

/// Worked out the other way round from the code: walks up from one place, and stops at the
/// first thing that forbids the copy.
fn may_be_copied(places: &BTreeMap<String, Place>, id: &str) -> bool {
    let mut next = vec![id.to_string()];
    let mut seen = BTreeSet::new();
    while let Some(id) = next.pop() {
        if !seen.insert(id.clone()) {
            continue;
        }
        let Some(place) = places.get(&id) else {
            return false;
        };
        let (Reading::Open, Some(above)) = (place.reading, &place.above) else {
            return false;
        };
        next.extend(above.iter().cloned());
    }
    true
}

/// Every way three places can be open, restricted or unknown and name any of the three and one
/// that was never listed above them, or not say: 132,651 wikis, circles among them.
#[test]
fn a_place_is_open_only_when_all_above_it_is_known_and_open() {
    let ids = ["1", "2", "3"];
    let above: Vec<Option<Vec<String>>> = std::iter::once(None)
        .chain((0..16_u32).map(|set| {
            let named = ["1", "2", "3", "9"].iter().enumerate();
            Some(
                named
                    .filter(|(i, _)| set & (1 << i) != 0)
                    .map(|(_, id)| (*id).to_string())
                    .collect(),
            )
        }))
        .collect();
    let kinds: Vec<Place> = READINGS
        .iter()
        .flat_map(|reading| {
            above.iter().map(|above| Place {
                reading: *reading,
                above: above.clone(),
            })
        })
        .collect();
    for a in &kinds {
        for b in &kinds {
            for c in &kinds {
                let places: BTreeMap<String, Place> = ids
                    .iter()
                    .zip([a, b, c])
                    .map(|(id, p)| ((*id).to_string(), p.clone()))
                    .collect();
                let open = open_places(&places);
                for id in ids {
                    assert_eq!(
                        open.contains(id),
                        may_be_copied(&places, id),
                        "{id} in {places:?}"
                    );
                }
            }
        }
    }
}

/// Every state of the repository against the same and another space and wiki.
#[test]
fn only_an_empty_repository_or_this_copy_is_replaced() {
    let copy = |space: &str, site: &str| Found::Marker {
        space: space.into(),
        site: site.into(),
    };
    let other = "https://other.example.com";
    for (found, before_the_wiki_answers, after) in [
        (Found::Nothing, true, true),
        (Found::OtherBranches, false, false),
        (Found::NoMarker, false, false),
        (copy(SPACE, SITE), true, true),
        (copy(SPACE, other), true, false),
        (copy("DEV", SITE), false, false),
        (copy("DEV", other), false, false),
    ] {
        let may = |site| refusal(&found, SPACE, site).is_none();
        assert_eq!(may(None), before_the_wiki_answers, "{found:?}");
        assert_eq!(may(Some(SITE)), after, "{found:?}");
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    DataCenter,
    Cloud,
}

/// How one request goes wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Fault {
    Refused,
    /// A 500, which only for one page's text is not the end.
    Broke,
    /// A 403 as for one page this person may not view.
    NotShown,
    SignInPage,
    NotThere,
    /// Half of a list, which says how long it was on Data Center.
    Half,
    /// Half of a list, and no word that it goes on: a cut nobody could see in the answer.
    HalfAndNoMore,
}

/// A page of the wiki: its number, the page above it, and who may read it.
#[derive(Debug, Clone)]
struct Page {
    id: String,
    parent: Option<String>,
    reading: Reading,
    /// Whether the list of pages names it. A Cloud folder is not in it, and neither is a page
    /// that Data Center's list left out.
    listed: bool,
    /// Whether this person may view it when it is asked for by itself.
    shown: bool,
    /// Whether the wiki can give its text.
    text: bool,
}

struct Wiki {
    shape: Shape,
    pages: Vec<Page>,
    /// The version every page is at.
    version: u64,
    /// How many pages one part of its list holds, whatever was asked for.
    part: usize,
    fault: Option<(usize, Fault)>,
    asked: Cell<usize>,
    /// From this request on every page is restricted.
    shut_from: usize,
    /// What it last said of who may read each page.
    said: RefCell<BTreeMap<String, Reading>>,
}

impl Wiki {
    fn above(&self, page: &Page) -> Vec<Value> {
        let mut out = Vec::new();
        let mut up = page.parent.clone();
        while let Some(id) = up {
            up = self.page(&id).and_then(|p| p.parent.clone());
            out.insert(0, json!({ "id": id }));
        }
        out
    }

    fn page(&self, id: &str) -> Option<&Page> {
        self.pages.iter().find(|p| p.id == id)
    }

    /// Who may read the page, for an answer that says so.
    fn say(&self, page: &Page) -> Reading {
        let shut = self.asked.get() > self.shut_from;
        let reading = if shut {
            Reading::Restricted
        } else {
            page.reading
        };
        self.said.borrow_mut().insert(page.id.clone(), reading);
        reading
    }

    /// The fields Data Center gave for a page of a public wiki, with this page's values.
    fn content(&self, page: &Page, fields: &[(&str, &str)]) -> Value {
        let nobody = json!({ "results": [], "size": 0 });
        // It says so only when it is asked.
        let asked = fields.iter().any(|(_, v)| v.contains("restrictions"));
        let user = match asked.then(|| self.say(page)) {
            Some(Reading::Open) => nobody.clone(),
            Some(Reading::Restricted) => json!({ "results": [{ "type": "known" }], "size": 1 }),
            Some(Reading::Unknown) | None => Value::Null,
        };
        let id = &page.id;
        let mut v = json!({
            "id": id, "type": "page", "status": "current", "title": format!("Page {id}"),
            "space": { "key": SPACE },
            "version": { "number": self.version, "when": "2024-03-05T12:00:00.000Z" },
            "ancestors": self.above(page),
            "restrictions": { "read": { "restrictions": { "user": user, "group": nobody } } },
            "metadata": { "labels": { "results": [], "size": 0 } },
            "_links": { "webui": format!("/pages/viewpage.action?pageId={id}") },
        });
        self.add_text(page, &mut v);
        v
    }

    fn add_text(&self, page: &Page, v: &mut Value) {
        if page.text {
            let text = format!("<p>Text {} of {}</p>", self.version, page.id);
            v["body"] = json!({ "storage": { "value": text } });
        }
    }

    /// The fields Atlassian's published interface gives a page of its second version.
    fn second(&self, page: &Page) -> Value {
        let id = &page.id;
        let mut v = json!({
            "id": id, "status": "current", "title": format!("Page {id}"), "spaceId": "77",
            "parentId": page.parent, "parentType": "page",
            "version": { "number": self.version, "createdAt": "2024-03-05T12:00:00.000Z" },
            "_links": { "webui": format!("/spaces/{SPACE}/pages/{id}") },
        });
        self.add_text(page, &mut v);
        v
    }

    fn part_of<'a>(&'a self, from: &str) -> (Vec<&'a Page>, Option<usize>) {
        let from: usize = from.parse().unwrap_or(0);
        let listed: Vec<&Page> = self.pages.iter().filter(|p| p.listed).collect();
        let part: Vec<&Page> = listed.iter().skip(from).take(self.part).copied().collect();
        let to = from + part.len();
        (part, (to < listed.len()).then_some(to))
    }

    fn named(&self, cql: &str) -> Vec<&Page> {
        let ids = cql.trim_start_matches("id in (").trim_end_matches(')');
        ids.split(',').filter_map(|id| self.page(id)).collect()
    }

    fn answer(&self, path: &str, fields: &[(&str, &str)]) -> Option<Value> {
        let field = |name: &str| {
            let found = fields.iter().find(|(n, _)| *n == name);
            found.map_or("", |(_, v)| *v)
        };
        let list = |mut items: Vec<Value>, next: Option<String>| {
            // As Data Center does; that Cloud does the same is assumed.
            if wants_text(fields) {
                items.retain(|v| v.get("body").is_some());
            }
            let size = items.len();
            let mut v = json!({ "results": items, "size": size, "_links": { "base": SITE } });
            if let Some(next) = next {
                v["_links"]["next"] = next.into();
            }
            Some(v)
        };
        if path == "content/search" {
            let named = self.named(field("cql"));
            return list(
                named.iter().map(|p| self.content(p, fields)).collect(),
                None,
            );
        }
        let second = path.strip_prefix("../../api/v2/");
        if let (Shape::Cloud, Some(path)) = (self.shape, second) {
            if path == "spaces" {
                let space = json!({ "id": "77", "key": SPACE, "type": "global" });
                return list(vec![space], None);
            }
            if path == "spaces/77/pages" {
                let (part, next) = self.part_of(field("cursor"));
                let next = next.map(|n| format!("/wiki/api/v2/spaces/77/pages?cursor={n}"));
                return list(part.into_iter().map(|p| self.second(p)).collect(), next);
            }
            if let Some(query) = path.strip_prefix("pages?") {
                let ids = query.split('&').filter_map(|q| q.strip_prefix("id="));
                return list(
                    ids.filter_map(|id| self.page(id))
                        .map(|p| self.second(p))
                        .collect(),
                    None,
                );
            }
            let (kind, id) = path.split_once('/')?;
            let (id, state) = id
                .strip_suffix("/restriction-state")
                .map_or((id, false), |id| (id, true));
            let page = self
                .page(id)
                .filter(|p| kind == if p.listed { "pages" } else { "folders" })?;
            if state {
                return match self.say(page) {
                    Reading::Open => Some(json!({ "state": "OPEN" })),
                    Reading::Restricted => Some(json!({ "state": "VIEW_RESTRICTED" })),
                    Reading::Unknown => None,
                };
            }
            return Some(self.second(page));
        }
        if self.shape == Shape::Cloud || second.is_some() {
            return None;
        }
        match path {
            "space/OPS" => {
                Some(json!({ "key": SPACE, "type": "global", "_links": { "base": SITE } }))
            }
            "content" => {
                let (part, next) = self.part_of(field("start"));
                let next = next.map(|n| format!("/rest/api/content?spaceKey=OPS&start={n}"));
                list(
                    part.into_iter().map(|p| self.content(p, fields)).collect(),
                    next,
                )
            }
            _ => self
                .page(path.strip_prefix("content/")?)
                .map(|p| self.content(p, fields)),
        }
    }
}

/// Whether a request asks for texts, in the words of either kind of Confluence.
fn wants_text(fields: &[(&str, &str)]) -> bool {
    fields.iter().any(|(name, value)| {
        *name == "body-format" || (*name == "expand" && value.contains("body.storage"))
    })
}

impl Ask for Wiki {
    fn get(&self, path: &str, fields: &[(&str, &str)]) -> std::result::Result<Value, Failure> {
        let n = self.asked.get();
        self.asked.set(n + 1);
        let broke = || Failure::Broke(Error::new(Kind::Network, "status code 500"));
        let not_shown = || Failure::NotShown(Error::new(Kind::Network, "not for you"));
        let asked_alone = |p: &&Page| path.rsplit('/').next() == Some(p.id.as_str());
        let answer = match self.pages.iter().find(asked_alone) {
            Some(page) if !page.shown => Err(not_shown()),
            Some(page) if !page.text && wants_text(fields) => Err(broke()),
            _ => self.answer(path, fields).ok_or(Failure::Missing),
        };
        let Some((_, fault)) = self.fault.filter(|(at, _)| *at == n) else {
            return answer;
        };
        match fault {
            Fault::Refused => Err(Failure::Other(Error::new(Kind::Network, "no sign-in"))),
            Fault::Broke => Err(broke()),
            Fault::NotShown => Err(not_shown()),
            Fault::SignInPage => Err(Failure::NotConfluence),
            Fault::NotThere => Err(Failure::Missing),
            Fault::Half | Fault::HalfAndNoMore => {
                let mut v = answer?;
                if let Some(items) = v["results"].as_array_mut() {
                    items.truncate(items.len() / 2);
                    let left = items.len();
                    if fault == Fault::HalfAndNoMore {
                        v["size"] = left.into();
                        v["_links"].as_object_mut().unwrap().remove("next");
                    }
                }
                Ok(v)
            }
        }
    }
}

fn source() -> Source {
    Source {
        tool: "confluence".into(),
        space: SPACE.into(),
        repo: String::new(),
        offer_after_days: OFFER_AFTER,
        stop_after_days: STOP_AFTER,
    }
}

/// A search line for every page there ever was, by the page's number.
fn lines(ids: impl Iterator<Item = u32>) -> BTreeMap<String, Line> {
    ids.map(|id| (id.to_string(), line("old name", "", "x")))
        .collect()
}

fn line(page: &str, version: &str, word: &str) -> Line {
    Line {
        page: page.into(),
        version: version.into(),
        phrases: Vec::new(),
        words: vec![word.into()],
    }
}

/// Writes a copy of the wiki into `to` and gives the numbers of the pages in it, once every
/// list in the copy names exactly the pages that are there.
fn copied(wiki: &Wiki, base: Option<&Held>, to: &Path) -> Result<BTreeSet<String>> {
    copied_with(wiki, base, to, &mut Outcome::default())
}

fn copied_with(
    wiki: &Wiki,
    base: Option<&Held>,
    to: &Path,
    outcome: &mut Outcome,
) -> Result<BTreeSet<String>> {
    let space = find_space(wiki, SPACE)?;
    let lines = lines(1..=9);
    write_copy(wiki, &space, &source(), base, &lines, to, outcome)?;
    let files: BTreeSet<String> = std::fs::read_dir(to.join(SPACE))
        .unwrap()
        .map(|f| format!("{SPACE}/{}", f.unwrap().file_name().to_string_lossy()))
        .collect();
    let search: Vec<String> = std::fs::read_to_string(to.join(LINES))
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["page"].clone())
        .map(|page| page.as_str().unwrap().to_string())
        .collect();
    assert!(search.is_sorted(), "{search:?}");
    assert_eq!(files, search.into_iter().collect(), "search lines");
    let pages = page_lines(to, SPACE);
    assert_eq!(files, pages.keys().cloned().collect(), "list of pages");
    Ok(pages.into_values().map(|p| p.id).collect())
}

fn held_at(folder: &Path) -> Held {
    let marker = std::fs::read_to_string(folder.join(MARKER)).unwrap();
    Held {
        folder: folder.to_path_buf(),
        marker: Marker::parse(&marker).unwrap(),
    }
}

/// Every tree of three pages, each open, restricted or unknown, on both kinds of Confluence,
/// with the first one in the list of pages or, as a folder is, only named above another, and then
/// also one this person may not view (issue 217).
#[test]
fn a_copy_holds_exactly_the_pages_nothing_restricts_and_their_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let mut n = 0;
    for shape in [Shape::DataCenter, Shape::Cloud] {
        for second in [None, Some("1")] {
            for third in [None, Some("1"), Some("2")] {
                for case in 0..81 {
                    let (case, listed, shown) = (case % 27, case < 27, case < 54);
                    let reading = [case % 3, case / 3 % 3, case / 9].map(|r| READINGS[r]);
                    let parents = [None, second, third];
                    let pages: Vec<Page> = (0..3)
                        .map(|i| Page {
                            id: (i + 1).to_string(),
                            parent: parents[i].map(str::to_string),
                            reading: reading[i],
                            listed: listed || i > 0,
                            shown: shown || i > 0,
                            text: true,
                        })
                        .collect();
                    let places = pages
                        .iter()
                        .map(|p| {
                            let place = Place {
                                reading: if p.shown {
                                    p.reading
                                } else {
                                    Reading::Restricted
                                },
                                above: Some(p.parent.iter().cloned().collect()),
                            };
                            (p.id.clone(), place)
                        })
                        .collect();
                    let want: BTreeSet<String> = pages
                        .iter()
                        .filter(|p| p.listed && may_be_copied(&places, &p.id))
                        .map(|p| p.id.clone())
                        .collect();
                    let wiki = Wiki {
                        shape,
                        pages,
                        version: 1,
                        part: 2,
                        fault: None,
                        asked: Cell::new(0),
                        shut_from: usize::MAX,
                        said: RefCell::default(),
                    };
                    n += 1;
                    let got = copied(&wiki, None, &tmp.path().join(n.to_string())).unwrap();
                    assert_eq!(got, want, "{shape:?} {:?}", wiki.pages);
                }
            }
        }
    }
    assert_eq!(n, 972);
}

/// Each request of an update goes wrong in turn, in each of seven ways: in the first copy, when no
/// page changed since and when every page did. The wiki still has all five pages, so an update
/// that ends well has them too, and any other leaves nothing to publish. What no update can
/// notice is left out here: the first copy of a list that is cut short and does not say so, which
/// on Cloud is every cut, since its lists never say how long they are.
#[test]
fn a_request_that_goes_wrong_never_makes_a_copy_with_fewer_pages() {
    let tmp = tempfile::tempdir().unwrap();
    let pages: Vec<Page> = [None, Some("1"), Some("1"), None, Some("4")]
        .iter()
        .enumerate()
        .map(|(i, parent)| Page {
            id: (i + 1).to_string(),
            parent: parent.map(str::to_string),
            reading: Reading::Open,
            listed: true,
            shown: true,
            text: true,
        })
        .collect();
    let faults = [
        Fault::Refused,
        Fault::Broke,
        Fault::NotShown,
        Fault::SignInPage,
        Fault::NotThere,
        Fault::Half,
        Fault::HalfAndNoMore,
    ];
    for shape in [Shape::DataCenter, Shape::Cloud] {
        let wiki = |version, fault| Wiki {
            shape,
            pages: pages.clone(),
            version,
            part: 2,
            fault,
            asked: Cell::new(0),
            shut_from: usize::MAX,
            said: RefCell::default(),
        };
        let whole = tmp.path().join(format!("{shape:?}"));
        assert_eq!(copied(&wiki(1, None), None, &whole).unwrap().len(), 5);
        let held = held_at(&whole);
        for (version, base) in [(1, None), (1, Some(&held)), (2, Some(&held))] {
            let first = base.is_none();
            let to = |name: String| {
                tmp.path()
                    .join(format!("{shape:?} {version} {first} {name}"))
            };
            let quiet = wiki(version, None);
            let again = copied(&quiet, base, &to("quiet".into())).unwrap();
            assert_eq!(again.len(), 5);
            let requests = quiet.asked.get();
            assert!(requests >= 5, "{requests}");
            for (fault, at) in faults
                .iter()
                .flat_map(|f| (0..requests).map(move |at| (*f, at)))
            {
                let unseen = match shape {
                    Shape::DataCenter => fault == Fault::HalfAndNoMore,
                    Shape::Cloud => matches!(fault, Fault::Half | Fault::HalfAndNoMore),
                };
                if first && unseen {
                    continue;
                }
                let to = to(format!("{fault:?} {at}"));
                let ill = wiki(version, Some((at, fault)));
                let case =
                    format!("{shape:?}, version {version}, first {first}, {fault:?} at {at}");
                match copied(&ill, base, &to) {
                    Ok(got) => assert_eq!(got.len(), 5, "{case}: {got:?}"),
                    Err(_) => assert!(!to.join(MARKER).exists(), "{case}"),
                }
            }
        }
    }
}

/// Three pages, the second below the first, over every way in which the wiki could not give the text
/// of some when the last copy was made, cannot give the text of some now, changed them all or none
/// since, and restricts one or none now. The copy has a page as the wiki has it when it can give
/// its text, and else as the last copy had it; it leaves out what is restricted and what neither
/// has, and says so. When the wiki gives no text it is asked for, the update ends.
#[test]
fn a_page_whose_text_the_wiki_cannot_give_stays_in_the_copy_or_is_named() {
    let tmp = tempfile::tempdir().unwrap();
    let ids = ["1", "2", "3"];
    let has = |set: usize, i: usize| set & (1 << i) != 0;
    let mut n = 0;
    for shape in [Shape::DataCenter, Shape::Cloud] {
        let wiki = |version, textless: usize, shut: usize| Wiki {
            shape,
            pages: (0..3)
                .map(|i| Page {
                    id: ids[i].into(),
                    parent: (i == 1).then(|| "1".into()),
                    reading: READINGS[usize::from(i == shut)],
                    listed: true,
                    shown: true,
                    text: !has(textless, i),
                })
                .collect(),
            version,
            part: 2,
            fault: None,
            asked: Cell::new(0),
            shut_from: usize::MAX,
            said: RefCell::default(),
        };
        for lost_then in 0..8 {
            let last = tmp.path().join(format!("{shape:?} {lost_then}"));
            let mut outcome = Outcome::default();
            let first = copied_with(&wiki(1, lost_then, 3), None, &last, &mut outcome);
            if lost_then == 7 {
                assert!(first.is_err() && !last.join(MARKER).exists(), "{shape:?}");
                continue;
            }
            let want = (0..3)
                .filter(|i| !has(lost_then, *i))
                .map(|i| ids[i].into());
            assert_eq!(first.unwrap(), want.collect(), "{shape:?} {lost_then}");
            assert_eq!(outcome.unreadable.len(), 3 - outcome.read, "{lost_then}");
            let held = held_at(&last);
            for (lost, shut, version) in
                (0..8).flat_map(|l| (0..4).flat_map(move |s| [(l, s, 1), (l, s, 2)]))
            {
                let case = format!(
                    "{shape:?}, no text of {lost_then:03b} then and {lost:03b} now, {shut} shut, version {version}"
                );
                n += 1;
                let to = tmp.path().join(n.to_string());
                let mut outcome = Outcome::default();
                let got = copied_with(&wiki(version, lost, shut), Some(&held), &to, &mut outcome);

                let open = |i: usize| i != shut && !(i == 1 && shut == 0);
                let had = |i: usize| !has(lost_then, i);
                let same = |i: usize| had(i) && version == 1;
                let failed = |i: usize| open(i) && !same(i) && has(lost, i);
                if (0..3).any(failed) && (0..3).all(|i| !open(i) || has(lost, i)) {
                    assert!(got.is_err() && !to.join(MARKER).exists(), "{case}");
                    continue;
                }
                let want = (0..3).filter(|i| open(*i) && (had(*i) || !failed(*i)));
                assert_eq!(
                    got.unwrap(),
                    want.map(|i| ids[i].into()).collect(),
                    "{case}"
                );
                let names = |of: &dyn Fn(usize) -> bool| -> Vec<&str> {
                    (0..3)
                        .filter(|i| failed(*i) && of(*i))
                        .map(|i| ids[i])
                        .collect()
                };
                assert_eq!(outcome.kept, names(&had), "{case}");
                let left_out = names(&|i| !had(i))
                    .iter()
                    .map(|id| format!("page {id}: the wiki answered 500 for its text"))
                    .collect::<Vec<_>>();
                assert_eq!(outcome.unreadable, left_out, "{case}");
                for (file, page) in page_lines(&to, SPACE) {
                    let i = ids.iter().position(|id| *id == page.id).unwrap();
                    let at = if failed(i) { 1 } else { version };
                    let text = std::fs::read_to_string(to.join(file)).unwrap();
                    let said = format!("Text {at} of {}", page.id);
                    assert!(text.contains(&said) && page.version == at, "{case}: {text}");
                }
            }
        }
    }
    assert_eq!(n, 2 * 7 * 64);
}

/// Three pages, the second below the first, one of which may have no text the wiki can give.
fn three_pages(shape: Shape, version: u64, textless: &str) -> Wiki {
    Wiki {
        shape,
        pages: ["1", "2", "3"]
            .map(|id| Page {
                id: id.into(),
                parent: (id == "2").then(|| "1".into()),
                reading: Reading::Open,
                listed: true,
                shown: true,
                text: id != textless,
            })
            .into(),
        version,
        part: 2,
        fault: None,
        asked: Cell::new(0),
        shut_from: usize::MAX,
        said: RefCell::default(),
    }
}

/// The same update, in which the wiki also answers 500 for each request in turn: it ends, or its
/// copy has every page the last one had.
#[test]
fn a_500_for_any_other_request_ends_the_update_or_loses_no_page() {
    let tmp = tempfile::tempdir().unwrap();
    for shape in [Shape::DataCenter, Shape::Cloud] {
        let wiki = |version, textless: &str, fault| Wiki {
            fault,
            ..three_pages(shape, version, textless)
        };
        let last = tmp.path().join(format!("{shape:?}"));
        copied(&wiki(1, "", None), None, &last).unwrap();
        let held = held_at(&last);
        let quiet = wiki(2, "1", None);
        copied(&quiet, Some(&held), &last.join("quiet")).unwrap();
        let mut ended = 0;
        for at in 0..quiet.asked.get() {
            let to = last.join(at.to_string());
            let ill = wiki(2, "1", Some((at, Fault::Broke)));
            if let Ok(got) = copied(&ill, Some(&held), &to) {
                assert_eq!(got.len(), 3, "{shape:?} {at}");
            } else {
                ended += 1;
                assert!(!to.join(MARKER).exists(), "{shape:?} {at}");
            }
        }
        // Only the text of page 1 by itself and the first page asked for after it may fail.
        assert_eq!(ended, quiet.asked.get() - 2, "{shape:?}");
    }
}

/// Rule R13 for a page that is restricted while it is read: every page is restricted from each
/// request of an update on, with a text the wiki can give or not. The copy has no page of which the
/// wiki last said that it is.
#[test]
fn a_page_restricted_before_its_last_answer_is_not_copied_or_kept() {
    let tmp = tempfile::tempdir().unwrap();
    for shape in [Shape::DataCenter, Shape::Cloud] {
        let wiki = |version, textless: &str, shut_from| Wiki {
            shut_from,
            ..three_pages(shape, version, textless)
        };
        for textless in ["none", "1", "2", "3"] {
            let last = tmp.path().join(format!("{shape:?} {textless}"));
            copied(&wiki(1, "", usize::MAX), None, &last).unwrap();
            let held = held_at(&last);
            let mut sizes = BTreeSet::new();
            for from in 0..20 {
                let wiki = wiki(2, textless, from);
                let got = copied(&wiki, Some(&held), &last.join(from.to_string()));
                let got = got.unwrap_or_default();
                let said = wiki.said.borrow();
                for id in &got {
                    assert_eq!(said[id], Reading::Open, "{shape:?} {textless} {from}: {id}");
                }
                sizes.insert(got.len());
            }
            assert!(
                sizes.contains(&0) && sizes.contains(&3),
                "{shape:?} {textless}: {sizes:?}"
            );
        }
    }
}

/// Source: ADR-0048, "it goes where the private repository goes and no other computer pays for it
/// again". Every pair of copies of one page, each at one of two versions and with no line, one
/// written for an older text or one written for its own: a line written for the newest text there
/// is always kept, whichever computer it is on, and a page that had a line never loses it.
#[test]
fn of_two_copies_the_line_for_the_page_as_it_is_now_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let copy = |name: String, version: u64, line_for: Option<u64>| {
        let folder = tmp.path().join(name);
        std::fs::create_dir_all(folder.join(SPACE)).unwrap();
        let text = |v: u64| format!("Text {v}.\n");
        let page = PageLine::new(
            "https://wiki.example.com",
            &Listed {
                id: "1".into(),
                title: format!("Title {version}"),
                version,
                path: "/pages/1".into(),
                changed: String::new(),
                labels: Vec::new(),
                place: Place {
                    reading: Reading::Open,
                    above: Some(Vec::new()),
                },
            },
        );
        let file = page.file(SPACE);
        std::fs::write(folder.join(&file), text(version)).unwrap();
        let list = serde_json::to_string(&page).unwrap();
        std::fs::write(folder.join(PAGES), list + "\n").unwrap();
        let kept = line_for.map_or(String::new(), |v| {
            let line = line(&file, &roj_wiki::version_of(&text(v)), &v.to_string());
            serde_json::to_string(&line).unwrap() + "\n"
        });
        std::fs::write(folder.join(LINES), kept).unwrap();
        let marker = Marker::new(SPACE, "https://wiki.example.com", 1);
        Held { folder, marker }
    };
    let mut n = 0;
    for (mine_at, base_at) in [(1, 1), (1, 2), (2, 1), (2, 2)] {
        for mine_for in [None, Some(0), Some(mine_at)] {
            for base_for in [None, Some(0), Some(base_at)] {
                n += 1;
                let mine = copy(format!("{n} mine"), mine_at, mine_for);
                let base = copy(format!("{n} base"), base_at, base_for);
                let merged = merged_lines(Some(&mine), Some(&base)).unwrap();
                let kept = merged.get("1").map(|l| l.words[0].parse::<u64>().unwrap());
                let newest = mine_for.max(base_for);
                assert_eq!(
                    kept, newest,
                    "{mine_at} {mine_for:?}, {base_at} {base_for:?}"
                );
            }
        }
    }
    assert_eq!(n, 36);
}
