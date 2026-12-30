//! `roj wiki add`, `update`, `list`, `remove`, `search` and `read` (tech spec, `roj wiki`;
//! ADR-0047). A wiki is a folder the person owns, which Roj reads and never writes in, or a
//! Confluence space, which `update` copies (ADR-0049). Only a copy holds a file of Roj's, its
//! search lines (ADR-0048).

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::manifest::Manifest;
use crate::output::Report;
use crate::paths::display;
use crate::profile;
use crate::registry::Ctx;
use crate::search_lines;
use crate::skill::ensure_clean_name;
use crate::view::{Cell, Mark, Row, View, friendly_date, friendly_path, plural};
use crate::wiki::{self, Opened, Wiki, WikiOffer, WikiPages};
use crate::wiki_ask::{self, Asked};
use crate::wiki_copy::{self, Outcome, Source};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub struct WikiAddArgs {
    pub name: String,
    pub from: WikiFrom,
}

/// Where a wiki's pages come from.
pub enum WikiFrom {
    Folder(PathBuf),
    Space {
        key: String,
        repo: String,
        /// The registered tool that reads the wiki; the lookup's when left out.
        tool: Option<String>,
    },
}

/// Names a folder or a space as a wiki of the current profile. A folder's pages are read, and a
/// space is copied only by `roj wiki update`.
pub fn wiki_add(ctx: &Ctx, args: &WikiAddArgs) -> Result<WikiAddResult> {
    if ensure_clean_name(&args.name).is_err() {
        return Err(
            Error::new(Kind::Usage, format!("{} is not a wiki name", args.name))
                .next("use letters, digits and dashes, such as notes"),
        );
    }
    let profile = profile::current(ctx)?;
    let wiki = match &args.from {
        WikiFrom::Folder(folder) => {
            let folder = atomic_file::canonicalize(folder)?;
            if !folder.is_dir() {
                return Err(Error::new(
                    Kind::Usage,
                    format!("{} is not a folder", display(&folder)),
                )
                .next("name the folder that holds the Markdown files"));
            }
            Wiki {
                name: args.name.clone(),
                folder: display(&folder),
                copy: None,
            }
        }
        WikiFrom::Space { key, repo, tool } => Wiki {
            name: args.name.clone(),
            folder: String::new(),
            copy: Some(source(ctx, &profile, key, repo, tool.as_deref())?),
        },
    };
    let _registry = ctx.registry_lock()?;
    let mut manifest = Manifest::load(&ctx.machine().manifest)?;
    let old = manifest
        .wikis(&profile)
        .into_iter()
        .find(|w| w.name == wiki.name);
    if let Some(old) = old.as_ref().filter(|w| **w != wiki) {
        return Err(Error::new(
            Kind::Conflict,
            match &old.copy {
                None => format!("wiki {} is already the folder {}", old.name, old.folder),
                Some(c) => format!("wiki {} is already a copy of space {}", old.name, c.space),
            },
        )
        .next(format!("roj wiki remove {}, then add it again", old.name)));
    }
    // Read before it is saved, so a folder that cannot be read never becomes a setting.
    let row = match &wiki.copy {
        None => WikiRow::of(&wiki::open(ctx, &profile, &wiki, false)?),
        Some(_) => WikiRow::read(ctx, &profile, wiki.clone()),
    };
    if old.is_none() {
        manifest.put_wiki(&profile, &wiki)?;
        manifest.save()?;
    }
    Ok(WikiAddResult {
        row,
        profile,
        already: old.is_some(),
    })
}

/// The settings of a space to copy, once each of them can be used.
fn source(ctx: &Ctx, profile: &str, key: &str, repo: &str, tool: Option<&str>) -> Result<Source> {
    let usage = |why: String| Error::new(Kind::Usage, why);
    if let Some(why) = wiki_copy::space_problem(key) {
        return Err(usage(why).next("name a team's space by its key"));
    }
    if let Some(why) = wiki_copy::address_problem(repo) {
        return Err(usage(why).next("--repo https://<host>/<your private, empty repository>"));
    }
    let tool = match tool {
        Some(tool) => tool.to_string(),
        None => {
            crate::lookup::of_profile(ctx, profile)?
                .ok_or_else(|| {
                    usage("no tool is named that reads the wiki".into())
                        .next("--tool confluence, once it is registered with roj tool add")
                })?
                .tool
        }
    };
    let tool = wiki_copy::wiki_tool(ctx, &tool)?.name;
    Ok(Source {
        tool,
        space: key.to_string(),
        repo: repo.to_string(),
        offer_after_days: wiki_copy::OFFER_AFTER,
        stop_after_days: wiki_copy::STOP_AFTER,
    })
}

/// One wiki, as `roj wiki list` shows it.
#[derive(Debug, Serialize)]
pub struct WikiRow {
    pub name: String,
    /// Empty for a space that was not copied yet.
    pub folder: String,
    /// The Confluence space it is a copy of, and the day it was last copied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copied: Option<String>,
    /// What to do about a copy that is old or missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offer: Option<WikiOffer>,
    pub pages: usize,
    pub sections: usize,
    /// How many pages have a search line written for them as they are now.
    pub lines: usize,
    /// Markdown files that are left out, each with the reason.
    pub skipped: Vec<String>,
    /// Why the wiki cannot be searched, or its index not kept.
    pub problem: Option<String>,
}

impl WikiRow {
    fn of(opened: &Opened) -> WikiRow {
        WikiRow {
            name: opened.wiki.name.clone(),
            folder: opened.wiki.folder.clone(),
            space: opened.wiki.copy.as_ref().map(|c| c.space.clone()),
            copied: None,
            offer: None,
            pages: opened.index.pages().count(),
            sections: opened.index.pages().map(roj_wiki::Page::sections).sum(),
            lines: opened.index.pages().count() - opened.lines_due(),
            skipped: opened
                .changes
                .skipped
                .iter()
                .map(|s| format!("{}: {}", s.id, s.why))
                .collect(),
            problem: opened
                .not_kept
                .as_ref()
                .map(|why| format!("its index was not kept: {why}"))
                .or_else(|| opened.lines_problem.clone()),
        }
    }

    /// The wiki as it is now, a copy with its age.
    fn read(ctx: &Ctx, profile: &str, mut wiki: Wiki) -> WikiRow {
        let held = wiki::held(ctx, profile, &wiki);
        // The setting of a space names no folder, so the copy says where its pages are.
        if let Some(held) = &held {
            wiki.folder = display(&held.folder);
        }
        let offer = WikiOffer::of(&wiki, held.as_ref());
        let row = if wiki.copy.is_some() && held.is_none() {
            WikiRow::unread(wiki, None)
        } else {
            wiki::open(ctx, profile, &wiki, false).map_or_else(
                |e| WikiRow::unread(wiki, Some(e.message)),
                |o| WikiRow::of(&o),
            )
        };
        WikiRow {
            copied: held.map(|h| h.day()),
            offer,
            ..row
        }
    }

    fn where_from(&self) -> String {
        match (&self.space, &self.copied) {
            (None, _) => self.folder.clone(),
            (Some(s), Some(day)) => format!("space {s}, copied {day}"),
            (Some(s), None) => format!("space {s}, not copied yet"),
        }
    }

    fn counted(&self) -> String {
        format!(
            "{} {} · {} {} · {} {}",
            self.pages,
            plural(self.pages, "page", "pages"),
            self.sections,
            plural(self.sections, "section", "sections"),
            self.lines,
            plural(self.lines, "search line", "search lines")
        )
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "  {}  {}  pages: {}  sections: {}  search lines: {}",
            self.name,
            self.where_from(),
            self.pages,
            self.sections,
            self.lines
        )];
        lines.extend(
            self.offer
                .iter()
                .map(|o| format!("    offer: {}", o.command())),
        );
        lines.extend(self.problem.iter().map(|p| format!("    problem: {p}")));
        lines.extend(self.skipped.iter().map(|s| format!("    skipped {s}")));
        lines
    }

    fn row(&self) -> Row {
        let mut detail: Vec<String> = self.problem.iter().cloned().collect();
        detail.extend(self.offer.iter().map(WikiOffer::command));
        detail.extend(self.skipped.iter().map(|s| format!("skipped {s}")));
        Row::new(vec![
            Cell::Mark(if self.problem.is_some() || self.offer.is_some() {
                Mark::Attention
            } else {
                Mark::Ok
            }),
            Cell::name(self.name.clone()),
            Cell::name(self.counted()),
            Cell::dim(if self.space.is_some() {
                self.where_from()
            } else {
                friendly_path(&self.folder)
            }),
        ])
        .detail(detail)
    }
}

#[derive(Debug, Serialize)]
pub struct WikiAddResult {
    pub profile: String,
    #[serde(flatten)]
    pub row: WikiRow,
    /// The same folder already had this name, so no setting was written.
    pub already: bool,
}

const ASK_FOR_LINES: &str =
    "\"/roj write search lines for my wiki\", so its pages are found by the words people type";

impl WikiRow {
    fn wants_lines(&self) -> bool {
        self.pages > 0 && self.lines == 0
    }
}

impl Report for WikiAddResult {
    fn view(&self, v: &mut View) {
        v.answer(
            if self.already {
                Mark::Nothing
            } else {
                Mark::Ok
            },
            if self.already {
                format!("Wiki {} is already set", self.row.name)
            } else {
                format!("Added wiki {}", self.row.name)
            },
        );
        v.table(vec![self.row.row()]);
        v.context(format!(
            "profile {} · {}",
            self.profile,
            if self.row.space.is_some() {
                "the wiki is only read"
            } else {
                "its files are only read"
            }
        ));
        if self.row.wants_lines() {
            v.paragraph(format!("In your AI: {ASK_FOR_LINES}"));
        }
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "{}: {}  profile: {}",
            if self.already {
                "already set"
            } else {
                "added wiki"
            },
            self.row.name,
            self.profile
        )];
        lines.extend(self.row.lines());
        if self.row.wants_lines() {
            lines.push(format!("  the user can ask you: {ASK_FOR_LINES}"));
        }
        lines
    }

    fn next(&self) -> Option<String> {
        Some(if let Some(offer) = &self.row.offer {
            offer.command()
        } else if self.row.pages > 0 {
            "roj wiki search \"<a problem>\"".into()
        } else if self.row.space.is_some() {
            format!("roj wiki update {}", self.row.name)
        } else {
            format!("put .md files in {}", self.row.folder)
        })
    }
}

/// Every wiki of the current profile, each brought up to date first.
pub fn wiki_list(ctx: &Ctx) -> Result<WikiListResult> {
    let profile = profile::current(ctx)?;
    let wikis = wiki::of_profile(ctx, &profile)?
        .into_iter()
        .map(|w| WikiRow::read(ctx, &profile, w))
        .collect();
    Ok(WikiListResult { profile, wikis })
}

impl WikiRow {
    fn unread(wiki: Wiki, why: Option<String>) -> WikiRow {
        WikiRow {
            name: wiki.name,
            folder: wiki.folder,
            space: wiki.copy.map(|c| c.space),
            copied: None,
            offer: None,
            pages: 0,
            sections: 0,
            lines: 0,
            skipped: Vec::new(),
            problem: why,
        }
    }
}

#[derive(Debug, Serialize)]
pub struct WikiListResult {
    pub profile: String,
    pub wikis: Vec<WikiRow>,
}

impl Report for WikiListResult {
    fn view(&self, v: &mut View) {
        let count = self.wikis.len();
        if count == 0 {
            v.answer(
                Mark::Nothing,
                format!("Profile {} has no wiki", self.profile),
            );
        } else {
            v.answer(
                Mark::Plain,
                format!(
                    "{count} {} · profile {}",
                    plural(count, "wiki", "wikis"),
                    self.profile
                ),
            );
        }
        v.table(self.wikis.iter().map(WikiRow::row).collect());
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "profile: {}  wikis[{}]:",
            self.profile,
            self.wikis.len()
        )];
        lines.extend(self.wikis.iter().flat_map(WikiRow::lines));
        lines
    }

    fn next(&self) -> Option<String> {
        self.wikis.is_empty().then(|| ADD.into())
    }
}

pub(crate) const ADD: &str = "roj wiki add <name> --folder <folder of Markdown files>";

pub(crate) fn named(ctx: &Ctx, profile: &str, name: &str) -> Result<Wiki> {
    let wikis = wiki::of_profile(ctx, profile)?;
    let names: Vec<&str> = wikis.iter().map(|w| w.name.as_str()).collect();
    let next = if names.is_empty() {
        profile::add_wiki(name)
    } else {
        format!("this profile has {}", names.join(", "))
    };
    wikis
        .iter()
        .find(|w| w.name == name)
        .cloned()
        .ok_or_else(|| {
            Error::new(
                Kind::NotFound,
                format!("profile {profile} has no wiki {name}"),
            )
            .next(next)
        })
}

/// Reads every page of one wiki, or of all, again, and copies a space first. A search already
/// reads the files whose size or time changed; for a folder this is for one that changed and
/// kept both.
pub fn wiki_update(ctx: &Ctx, name: Option<&str>) -> Result<WikiUpdateResult> {
    let profile = profile::current(ctx)?;
    let wikis = match name {
        Some(name) => vec![named(ctx, &profile, name)?],
        None => wiki::of_profile(ctx, &profile)?,
    };
    if wikis.is_empty() {
        return Err(Error::new(Kind::NotFound, format!("profile {profile} has no wiki")).next(ADD));
    }
    let mut updated = Vec::new();
    for w in &wikis {
        updated.push(match &w.copy {
            None => {
                let opened = wiki::open(ctx, &profile, w, true)?;
                WikiUpdated {
                    added: opened.changes.added,
                    changed: opened.changes.changed,
                    removed: opened.changes.removed,
                    row: WikiRow::of(&opened),
                    copy: None,
                }
            }
            Some(source) => {
                let done = wiki_copy::update(ctx, &profile, &w.name, source)?;
                // Its index is made now, so the first search does not wait for it.
                let now = named(ctx, &profile, &w.name)?;
                WikiUpdated {
                    added: done.added,
                    changed: done.changed,
                    removed: done.removed,
                    row: WikiRow::read(ctx, &profile, now),
                    copy: Some(WikiCopied::of(done)),
                }
            }
        });
    }
    Ok(WikiUpdateResult {
        profile,
        wikis: updated,
    })
}

#[derive(Debug, Serialize)]
pub struct WikiUpdated {
    #[serde(flatten)]
    pub row: WikiRow,
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    /// What copying a space left out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub copy: Option<WikiCopied>,
}

#[derive(Debug, Serialize)]
pub struct WikiCopied {
    /// How many pages' text was read from the wiki.
    pub read: usize,
    /// Pages with a read restriction, their own or from a page above.
    pub restricted: usize,
    /// Pages whose restriction the wiki did not say.
    pub unknown: usize,
    /// The pages in which a secret was found: a title, or a number when the title may hold it.
    pub secrets: Vec<String>,
    /// The numbers of the pages the wiki could not give or that could not be written, each with
    /// the reason.
    pub unreadable: Vec<String>,
    /// The numbers of the pages that stay as they were, because the wiki could not give their new
    /// text.
    pub kept: Vec<String>,
}

impl WikiCopied {
    fn of(done: Outcome) -> WikiCopied {
        WikiCopied {
            read: done.read,
            restricted: done.restricted,
            unknown: done.unknown,
            secrets: done.secrets,
            unreadable: done.unreadable,
            kept: done.kept.iter().map(|id| format!("page {id}")).collect(),
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("read from the wiki: {}", self.read)];
        if self.restricted > 0 {
            lines.push(format!("left out, restricted: {}", self.restricted));
        }
        if self.unknown > 0 {
            lines.push(format!(
                "left out, the wiki did not say who may read it: {}",
                self.unknown
            ));
        }
        let titled = |why: &str, titles: &[String]| -> Vec<String> {
            titles.iter().map(|t| format!("{why}: {t}")).collect()
        };
        lines.extend(titled("left out, it may hold a secret", &self.secrets));
        lines.extend(titled("left out", &self.unreadable));
        lines.extend(titled(
            "kept as it was, the wiki answered 500 for its new text",
            &self.kept,
        ));
        lines
    }
}

#[derive(Debug, Serialize)]
pub struct WikiUpdateResult {
    pub profile: String,
    pub wikis: Vec<WikiUpdated>,
}

impl WikiUpdated {
    fn changes(&self) -> String {
        format!(
            "added: {}  changed: {}  removed: {}",
            self.added, self.changed, self.removed
        )
    }
}

impl WikiUpdateResult {
    /// A folder says it when it is added; a space has no pages until it was copied.
    fn wants_lines(&self) -> bool {
        self.wikis
            .iter()
            .any(|w| w.copy.is_some() && w.row.wants_lines())
    }
}

impl Report for WikiUpdateResult {
    fn view(&self, v: &mut View) {
        let pages: usize = self.wikis.iter().map(|w| w.row.pages).sum();
        v.answer(
            Mark::Ok,
            format!("Read {pages} {} again", plural(pages, "page", "pages")),
        );
        v.table(
            self.wikis
                .iter()
                .map(|w| {
                    let mut detail = vec![w.changes()];
                    detail.extend(w.copy.iter().flat_map(WikiCopied::lines));
                    detail.extend(w.row.problem.clone());
                    detail.extend(w.row.skipped.iter().map(|s| format!("skipped {s}")));
                    Row::new(vec![
                        Cell::name(w.row.name.clone()),
                        Cell::name(w.row.counted()),
                    ])
                    .detail(detail)
                })
                .collect(),
        );
        v.context(format!("profile {}", self.profile));
        if self.wants_lines() {
            v.paragraph(format!("In your AI: {ASK_FOR_LINES}"));
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "profile: {}  updated[{}]:",
            self.profile,
            self.wikis.len()
        )];
        for w in &self.wikis {
            lines.extend(w.row.lines());
            lines.push(format!("    {}", w.changes()));
            let copied = w.copy.iter().flat_map(WikiCopied::lines);
            lines.extend(copied.map(|l| format!("    {l}")));
        }
        if self.wants_lines() {
            lines.push(format!("  the user can ask you: {ASK_FOR_LINES}"));
        }
        lines
    }
}

/// Forgets a wiki: its setting, its index, the search lines kept beside it and a space's copy on
/// this computer. A folder and a repository are the person's and stay.
pub fn wiki_remove(ctx: &Ctx, name: &str) -> Result<WikiRemoveResult> {
    let profile = profile::current(ctx)?;
    let _registry = ctx.registry_lock()?;
    // No line is saved into a copy while it is deleted.
    let _lines = search_lines::lock(ctx)?;
    let wiki = named(ctx, &profile, name)?;
    // Deleted first: a setting that is gone would leave a copy nobody finds.
    if wiki.copy.is_some() {
        wiki_copy::remove(ctx, &profile, name)?;
    }
    let mut manifest = Manifest::load(&ctx.machine().manifest)?;
    manifest.remove_wiki(&profile, name)?;
    manifest.save()?;
    let index = wiki::index_file(ctx, &profile, name);
    if index.exists() {
        atomic_file::remove_file(&index)?;
    }
    let mut lines_removed = false;
    if wiki.copy.is_none() {
        let lines = search_lines::file(ctx, &profile, &wiki);
        if lines.exists() {
            atomic_file::remove_file(&lines)?;
            lines_removed = true;
        }
    }
    Ok(WikiRemoveResult {
        removed: wiki.name,
        kept: wiki.copy.map_or(wiki.folder, |c| c.repo),
        profile,
        lines_removed,
    })
}

#[derive(Debug, Serialize)]
pub struct WikiRemoveResult {
    pub removed: String,
    /// The person's own folder, or the repository of a copy.
    #[serde(rename = "folder")]
    pub kept: String,
    pub profile: String,
    /// It had search lines, which went with it.
    pub lines_removed: bool,
}

impl WikiRemoveResult {
    fn lines_too(&self) -> &'static str {
        if self.lines_removed {
            ", its search lines are gone"
        } else {
            ""
        }
    }
}

impl Report for WikiRemoveResult {
    fn view(&self, v: &mut View) {
        v.answer(Mark::Ok, format!("Removed wiki {}", self.removed))
            .context(format!(
                "{} is untouched{}",
                friendly_path(&self.kept),
                self.lines_too()
            ));
    }

    fn lines(&self) -> Vec<String> {
        vec![format!(
            "removed wiki: {}  profile: {}  {} is untouched{}",
            self.removed,
            self.profile,
            self.kept,
            self.lines_too()
        )]
    }
}

pub struct WikiSearchArgs {
    pub need: String,
    /// Up to three short lines of other words for the need.
    pub words: Vec<String>,
    /// The only wiki to search. Without it the need may name some, and other wikis' pages then
    /// come apart.
    pub wiki: Option<String>,
}

/// Finds the five sections of the current profile's wikis that fit a need best.
pub fn wiki_search(ctx: &Ctx, args: &WikiSearchArgs) -> Result<WikiSearchResult> {
    if args.need.trim().is_empty() {
        return Err(Error::new(Kind::Usage, "say what you look for")
            .next("roj wiki search \"the login page answers 401\""));
    }
    let profile = profile::current(ctx)?;
    let mut wikis = wiki::of_profile(ctx, &profile)?;
    if let Some(name) = &args.wiki {
        wikis = match wiki_ask::meant(name, &wikis) {
            Some(i) => vec![wikis.swap_remove(i)],
            None => vec![named(ctx, &profile, name)?],
        };
    }
    if wikis.is_empty() {
        return Err(Error::new(Kind::NotFound, format!("profile {profile} has no wiki")).next(ADD));
    }
    let asked = wiki_ask::asked(&args.need, &wikis).unwrap_or_else(|| Asked {
        named: Vec::new(),
        need: args.need.clone(),
    });
    let found = wiki::find_asked(ctx, &profile, wikis, &asked, &args.words)?;
    if found.wikis.is_empty() {
        // A copy that is too old or missing has one way out, and a folder that is gone another.
        return Err(match found.offers.first() {
            Some(offer) if found.problems.is_empty() => {
                let said: Vec<String> = found.offers.iter().map(WikiOffer::said).collect();
                Error::new(Kind::State, said.join("; ")).next(offer.command())
            }
            _ => Error::new(Kind::NotFound, found.problems.join("; "))
                .next("bring the folder back, or roj wiki remove <name>"),
        });
    }
    Ok(WikiSearchResult { profile, found })
}

#[derive(Debug, Serialize)]
pub struct WikiSearchResult {
    pub profile: String,
    #[serde(flatten)]
    pub found: WikiPages,
}

impl Report for WikiSearchResult {
    fn view(&self, v: &mut View) {
        let count = self.found.hits.len();
        let pages = format!(
            "{} {}",
            self.found.pages,
            plural(self.found.pages, "page", "pages")
        );
        if count == 0 {
            v.answer(Mark::Nothing, format!("Nothing found in {pages}"));
        } else {
            v.answer(Mark::Plain, format!("Best {count} of {pages}"));
        }
        self.found.show(v);
        v.context(format!(
            "{} · profile {}",
            self.found.wikis.join(", "),
            self.profile
        ));
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        self.found.lines()
    }

    fn next(&self) -> Option<String> {
        self.found.next()
    }
}

pub struct WikiReadArgs {
    /// A page as a search names it: `<wiki>:<file>#<section>`, the section optional.
    pub page: String,
    /// The page and not the section its name ends in.
    pub whole: bool,
}

/// Opens one page of the current profile's wikis: a short page whole, else one section and the
/// headings of the others. Only a page the index holds is opened, so a name that leads out of
/// the wiki's folder, such as one with `..`, finds none.
pub fn wiki_read(ctx: &Ctx, args: &WikiReadArgs) -> Result<WikiReadResult> {
    let missing = |what: String| {
        let search = format!("{} wiki search \"<a problem>\"", profile::roj(ctx));
        Error::new(Kind::NotFound, what).next(search)
    };
    let Some((name, file, section)) = wiki::split_page(&args.page) else {
        return Err(
            Error::new(Kind::Usage, format!("{} does not name a page", args.page))
                .next("name it as a search does: roj wiki read <wiki>:<file>#<section>"),
        );
    };
    let profile = profile::current(ctx)?;
    let wiki = named(ctx, &profile, name)?;
    // A copy no search reads is not read by its page's name either.
    if let Some(e) = wiki::not_searched(ctx, &profile, &wiki) {
        return Err(e);
    }
    let opened = wiki::open(ctx, &profile, &wiki, false)?;
    // A file's own name may end in what looks like a section.
    let whole = args.page.split_once(':').map_or("", |(_, rest)| rest);
    let (page, section) = match opened.index.page(whole) {
        Some(page) => (page, None),
        None => (
            opened
                .index
                .page(file)
                .ok_or_else(|| missing(format!("wiki {name} has no page {file}")))?,
            section.filter(|_| !args.whole),
        ),
    };
    let folder = Path::new(&wiki.folder);
    let text = atomic_file::read_to_string(folder.join(&page.id))?;
    let read = roj_wiki::read(&text, section).ok_or_else(|| {
        missing(format!(
            "{file} has {} sections, and none numbered {}",
            page.sections(),
            section.map_or(0, |n| n + 1)
        ))
    })?;
    let commit = wiki::last_commits(folder, &[page.id.as_str()])
        .first()
        .map(|(_, at)| *at);
    Ok(WikiReadResult {
        page: format!("{name}:{}", page.id),
        title: page.title.clone(),
        link: page.link.clone(),
        changed: wiki::changed(page, commit),
        file: wiki::file_of(&wiki, &page.id),
        heading: read.heading,
        text: read.text,
        stops_at_line: read.stops_at_line,
        others: read
            .others
            .into_iter()
            .map(|h| OtherSection {
                section: h.section + 1,
                heading: h.heading,
            })
            .collect(),
        more: read.more,
    })
}

#[derive(Debug, Serialize)]
pub struct WikiReadResult {
    pub page: String,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The day of its last change, `2026-12-14`.
    pub changed: String,
    pub file: String,
    /// The section shown; none when the page is shown whole.
    pub heading: Option<String>,
    pub text: String,
    /// The text ends before its section does, at this line of the file.
    pub stops_at_line: Option<usize>,
    /// The page's other sections, the nearest ones when there are many.
    pub others: Vec<OtherSection>,
    /// How many other headings are not listed.
    pub more: usize,
}

#[derive(Debug, Serialize)]
pub struct OtherSection {
    pub section: usize,
    pub heading: String,
}

impl WikiReadResult {
    fn cut_short(&self) -> Option<String> {
        self.stops_at_line
            .map(|n| format!("the section goes on at line {n} of {}", self.file))
    }

    fn other_lines(&self) -> Vec<String> {
        let mut lines: Vec<String> = self
            .others
            .iter()
            .map(|o| {
                format!("  #{} {}", o.section, o.heading)
                    .trim_end()
                    .to_string()
            })
            .collect();
        if self.more > 0 {
            lines.push(format!("  and {} more", self.more));
        }
        lines
    }
}

impl Report for WikiReadResult {
    fn view(&self, v: &mut View) {
        v.answer(Mark::Plain, self.title.clone());
        let mut facts = vec![format!("changed {}", friendly_date(&self.changed))];
        facts.extend(self.heading.clone().filter(|h| !h.is_empty()));
        facts.extend(self.link.clone());
        v.context(facts.join(" · "));
        v.raw(self.text.lines().map(str::to_string).collect());
        if let Some(line) = self.cut_short() {
            v.paragraph(line);
        }
        if !self.others.is_empty() {
            v.section("Other headings").raw(self.other_lines());
            v.next(
                format!(
                    "roj wiki read {}",
                    wiki::typed(&format!("{}#{}", self.page, self.others[0].section))
                ),
                None,
            );
        }
    }

    fn lines(&self) -> Vec<String> {
        let text: Vec<&str> = self.text.lines().collect();
        let mut lines = vec![format!(
            "page: {}  changed {}  {}",
            wiki::typed(&self.page),
            self.changed,
            self.title
        )];
        lines.extend(self.link.iter().map(|l| format!("link: {l}")));
        lines.extend(
            self.heading
                .iter()
                .filter(|h| !h.is_empty())
                .map(|h| format!("section: {h}")),
        );
        // The count says where the page's words end, whatever they look like.
        lines.push(format!("text[{} lines]:", text.len()));
        lines.extend(text.into_iter().map(str::to_string));
        lines.extend(self.cut_short());
        if !self.others.is_empty() {
            lines.push("other headings, each read by its number in place of this one's:".into());
            lines.extend(self.other_lines());
        }
        lines
    }
}
