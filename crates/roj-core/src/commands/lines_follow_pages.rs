//! Intent: the approved plan's rule "every search line belongs to a page in the same copy: a
//! page that leaves takes its line along", and ADR-0048: no line is lost while its page is
//! there. A bounded check: every order of three things that can happen to two pages, compared
//! with what a person would expect. Layer: unit, on the commands themselves, because the
//! end-to-end tests run the program once per step.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::cheap_child::{Git, ran_cheaply};
use crate::commands::wiki::{WikiSearchArgs, wiki_search};
use crate::commands::wiki_lines::{WikiLinesNextArgs, wiki_lines_next, wiki_lines_save};
use crate::paths::Dirs;
use crate::registry::Ctx;
use crate::wiki_copy::marker::Marker;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const PAGES: [&str; 2] = ["a.md", "ops/b.md"];

#[derive(Debug, Clone, Copy)]
enum Event {
    /// The person saves the page, new or changed.
    Write(usize),
    Delete(usize),
    /// The page takes the other one's name, and its place when it was there.
    Rename(usize),
    /// The file is there and no longer text.
    Garble(usize),
    /// The folder of the second page lists its files and tells nothing about them, until
    /// something happens to that page.
    #[cfg(unix)]
    Hide,
    /// The AI hands in a line for every page `next` shows.
    Save,
    /// The AI hands in what it was shown at the start.
    SaveLate,
}

const EVENTS: &[Event] = &[
    Event::Write(0),
    Event::Write(1),
    Event::Delete(0),
    Event::Delete(1),
    Event::Rename(0),
    Event::Rename(1),
    Event::Garble(0),
    Event::Garble(1),
    #[cfg(unix)]
    Event::Hide,
    Event::Save,
    Event::SaveLate,
];

/// What a person expects of one page: its text, none when it is no text, and what its line was
/// written for.
#[derive(Debug, Clone, Default, PartialEq)]
struct Expected {
    text: Option<String>,
    line: Option<String>,
}

struct Wiki {
    ctx: Ctx,
    folder: PathBuf,
    lines: PathBuf,
    late: String,
    pages: BTreeMap<&'static str, Expected>,
    hidden: bool,
    written: usize,
}

impl Wiki {
    fn new(base: &Path, copy: bool) -> Wiki {
        let home = base.join("data/wiki-copies/work/notes");
        let folder = if copy {
            home.join("copies/c1")
        } else {
            base.join("pages")
        };
        std::fs::create_dir_all(folder.join("ops")).unwrap();
        std::fs::create_dir_all(base.join("config")).unwrap();
        let setting = if copy {
            let marker = Marker::new("OPS", "https://wiki.example.com", 2);
            std::fs::write(folder.join("roj-wiki.toml"), marker.text().unwrap()).unwrap();
            std::fs::write(home.join("current"), "c1").unwrap();
            "tool = \"confluence\"\nspace = \"OPS\"\nrepo = \"https://git.example.com/copy.git\""
                .into()
        } else {
            let place = toml_edit::value(folder.to_string_lossy().into_owned());
            format!("folder = {place}")
        };
        let table = format!("version = 1\n[profiles.work.wikis.notes]\n{setting}\n");
        std::fs::write(base.join("config/roj.toml"), table).unwrap();
        let lines = if copy {
            folder.join("search-lines.jsonl")
        } else {
            base.join("data/wiki/work/notes.lines")
        };
        let mut wiki = Wiki {
            ctx: Ctx {
                dirs: Dirs {
                    config: base.join("config"),
                    data: base.join("data"),
                },
                cwd: base.to_path_buf(),
                root_override: Some(base.to_path_buf()),
                profile_override: Some("work".into()),
                folder_names_project: true,
                progress: crate::progress::FetchProgress::default(),
            },
            folder,
            lines,
            late: String::new(),
            pages: BTreeMap::new(),
            hidden: false,
            written: 0,
        };
        wiki.write(0);
        wiki.write(1);
        wiki.late = wiki.answer();
        wiki
    }

    fn write(&mut self, n: usize) {
        self.written += 1;
        let text = format!("# Login\n\nAnswers {} after a reset.\n", self.written);
        std::fs::write(self.folder.join(PAGES[n]), &text).unwrap();
        self.pages.entry(PAGES[n]).or_default().text = Some(text);
    }

    /// What an AI hands in for the pages `next` shows; each line names the text it was
    /// written for.
    fn answer(&self) -> String {
        let args = WikiLinesNextArgs {
            wiki: Some("notes".into()),
            yes: true,
        };
        let mut all = String::new();
        for page in wiki_lines_next(&self.ctx, &args).unwrap().show {
            let said = page.text.split_whitespace().nth(3).unwrap().to_string();
            let line =
                json!({"page": page.page, "version": page.version, "phrases": [], "words": [said]});
            all.extend([line.to_string(), "\n".into()]);
        }
        all
    }

    fn save(&mut self, given: &str) {
        let good = wiki_lines_save(&self.ctx, given);
        let saved = good.map(|r| r.saved).unwrap_or_default();
        let mut expected = 0;
        for line in given.lines() {
            let line: serde_json::Value = serde_json::from_str(line).unwrap();
            let id = line["page"].as_str().unwrap().split_once(':').unwrap().1;
            let said = line["words"][0].as_str().unwrap();
            let now = format!("# Login\n\nAnswers {said} after a reset.\n");
            if self.hidden && id == PAGES[1] {
                continue;
            }
            if let Some(page) = self.pages.get_mut(id).filter(|p| p.text == Some(now)) {
                page.line = Some(said.to_string());
                expected += 1;
            }
        }
        assert_eq!(saved, expected);
    }

    #[cfg(unix)]
    fn hide(&mut self, hidden: bool) {
        use std::os::unix::fs::PermissionsExt;
        let mode = if hidden { 0o600 } else { 0o700 };
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(self.folder.join("ops"), mode).unwrap();
        self.hidden = hidden;
    }

    fn happen(&mut self, event: Event) {
        #[cfg(unix)]
        if let Event::Write(1) | Event::Delete(1) | Event::Garble(1) | Event::Rename(_) = event {
            self.hide(false);
        }
        match event {
            #[cfg(unix)]
            Event::Hide => self.hide(true),
            Event::Write(n) => self.write(n),
            Event::Delete(n) => {
                let _ = std::fs::remove_file(self.folder.join(PAGES[n]));
                self.pages.remove(PAGES[n]);
            }
            Event::Rename(n) => {
                let (from, to) = (PAGES[n], PAGES[1 - n]);
                if let Some(moved) = self.pages.remove(from) {
                    std::fs::rename(self.folder.join(from), self.folder.join(to)).unwrap();
                    // The line of the page that had this name stays with the name, as an
                    // older one.
                    self.pages.entry(to).or_default().text = moved.text;
                }
            }
            Event::Garble(n) => {
                if let Some(page) = self.pages.get_mut(PAGES[n]) {
                    std::fs::write(self.folder.join(PAGES[n]), b"\xff\xfe").unwrap();
                    page.text = None;
                }
            }
            Event::Save => self.save(&self.answer()),
            Event::SaveLate => self.save(&self.late.clone()),
        }
    }

    fn kept(&self) -> BTreeMap<String, String> {
        let text = std::fs::read_to_string(&self.lines).unwrap_or_default();
        let mut kept = BTreeMap::new();
        for line in text.lines() {
            let line: serde_json::Value = serde_json::from_str(line).unwrap();
            let page = line["page"].as_str().unwrap().to_string();
            let said = line["words"][0].as_str().unwrap().to_string();
            assert_eq!(kept.insert(page, said), None, "two lines for a page");
        }
        kept
    }
}

/// Every order of three of the events, 1,331 of eleven (1,000 on Windows, which has no `Hide`), for an own folder and for a copy.
/// After each event the profile is searched, as `/roj` does, and the file holds exactly the
/// lines a person expects.
#[test]
fn a_line_stays_with_its_page_and_leaves_with_it_in_every_order_of_events() {
    let test = "commands::lines_follow_pages::a_line_stays_with_its_page_and_leaves_with_it_in_every_order_of_events";
    if ran_cheaply(test, Git::Found) {
        return;
    }
    let kinds = EVENTS.len();
    let all = kinds.pow(3);
    let check = |copy: bool, part: usize| {
        for n in (0..all).filter(|n| n % 4 == part) {
            let order = [n / kinds / kinds, n / kinds % kinds, n % kinds].map(|e| EVENTS[e]);
            let tmp = tempfile::tempdir().unwrap();
            let mut wiki = Wiki::new(tmp.path(), copy);
            for event in order {
                wiki.happen(event);
                let search = WikiSearchArgs {
                    need: "login".into(),
                    words: Vec::new(),
                    wiki: None,
                };
                let found = wiki_search(&wiki.ctx, &search).unwrap().found;
                assert_eq!(found.problems, Vec::<String>::new(), "{order:?}");
                let expected: BTreeMap<String, String> = wiki
                    .pages
                    .iter()
                    .filter_map(|(id, p)| Some((id.to_string(), p.line.clone()?)))
                    .collect();
                assert_eq!(
                    wiki.kept(),
                    expected,
                    "{order:?}, at {event:?}, copy: {copy}"
                );
            }
            // So the scratch folder can be deleted.
            #[cfg(unix)]
            wiki.hide(false);
        }
    };
    std::thread::scope(|s| {
        for part in 0..4 {
            for copy in [false, true] {
                s.spawn(move || check(copy, part));
            }
        }
    });
}
