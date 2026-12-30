//! The person's own documentation: folders of Markdown files a profile names as its wikis,
//! searched offline by section (ADR-0047). The `roj-wiki` library cuts and ranks; this module
//! says which folders a profile has, keeps each one's index in the data folder, and names a
//! page as `<wiki>:<file>#<section>`. A copy of a Confluence space (ADR-0049) is such a folder
//! too, for as long as it is not too old.

use crate::atomic_file;
use crate::clock;
use crate::commands::route::RouteArgs;
use crate::error::{Error, Kind, Result};
use crate::fetch;
use crate::harmless::harmless;
use crate::manifest::Manifest;
use crate::paths::display;
use crate::registry::Ctx;
use crate::search_lines;
use crate::view::{Cell, Row, View, friendly_date, plural};
use crate::wiki_ask::Asked;
use crate::wiki_copy::{self, Held, Source};
use roj_wiki::{Changes, Index, Line, Page};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// How many sections a search gives.
const HITS: usize = 5;
/// How many lines of search words a search takes beside the need.
const LINES: usize = 3;

/// A `[profiles.<profile>.wikis.<name>]` table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Wiki {
    pub name: String,
    /// Empty for a space that was not copied yet.
    pub folder: String,
    /// The Confluence space the folder is a copy of, which is Roj's to fill; none for a folder of
    /// the person's own. Only the computer's own `roj.toml` says so: a cloned folder must not
    /// choose that Roj writes in it.
    pub copy: Option<Source>,
}

/// The wikis of this profile and no other, from the computer's own `roj.toml` only: a project's
/// file comes with a clone, and must not choose which folders of the computer an agent reads.
pub(crate) fn of_profile(ctx: &Ctx, profile: &str) -> Result<Vec<Wiki>> {
    let mut wikis = Manifest::load(&ctx.machine().manifest)?.wikis(profile);
    for wiki in &mut wikis {
        if let Some(held) = held(ctx, profile, wiki) {
            wiki.folder = display(&held.folder);
        }
    }
    Ok(wikis)
}

/// The finished copy behind a wiki, when it is one of a space and was made.
pub(crate) fn held(ctx: &Ctx, profile: &str, wiki: &Wiki) -> Option<Held> {
    wiki_copy::held(ctx, profile, &wiki.name, wiki.copy.as_ref()?)
}

/// A copy to make again: it is older than the person's setting, or was never made.
#[derive(Debug, Clone, Serialize)]
pub struct WikiOffer {
    pub wiki: String,
    /// How many days ago the space was copied; none when it never was.
    pub days: Option<i64>,
    /// Whether its pages were searched all the same.
    pub searched: bool,
}

impl WikiOffer {
    /// None while the copy is new enough to say nothing about.
    pub(crate) fn of(wiki: &Wiki, held: Option<&Held>) -> Option<WikiOffer> {
        let source = wiki.copy.as_ref()?;
        let days = held.map(Held::days);
        let searched = days.is_some_and(|d| d <= i64::from(source.stop_after_days));
        let new = days.is_some_and(|d| d <= i64::from(source.offer_after_days));
        (!(new && searched)).then(|| WikiOffer {
            wiki: wiki.name.clone(),
            days,
            searched,
        })
    }

    pub(crate) fn said(&self) -> String {
        let Some(days) = self.days else {
            return format!("{} was not copied yet", self.wiki);
        };
        format!(
            "{} was copied {days} {} ago{}",
            self.wiki,
            plural(usize::try_from(days).unwrap_or(0), "day", "days"),
            if self.searched {
                ""
            } else {
                ", too long to be searched"
            }
        )
    }

    pub(crate) fn command(&self) -> String {
        format!("roj wiki update {}", self.wiki)
    }
}

/// The error of a command that needs the pages of a space nobody copied yet.
pub(crate) fn not_copied(wiki: &Wiki) -> Option<Error> {
    let offer = WikiOffer::of(wiki, None).filter(|_| wiki.folder.is_empty())?;
    Some(Error::new(Kind::State, offer.said()).next(offer.command()))
}

/// Why no search reads this copy: it is too old, or was never made.
pub(crate) fn not_searched(ctx: &Ctx, profile: &str, wiki: &Wiki) -> Option<Error> {
    let offer = WikiOffer::of(wiki, held(ctx, profile, wiki).as_ref()).filter(|o| !o.searched)?;
    Some(Error::new(Kind::State, offer.said()).next(offer.command()))
}

/// Where a wiki's index is kept: on this computer, outside every store that is shared.
pub(crate) fn index_file(ctx: &Ctx, profile: &str, name: &str) -> PathBuf {
    ctx.dirs
        .data
        .join("wiki")
        .join(profile)
        .join(format!("{name}.jsonl"))
}

/// A wiki's index, brought up to date with its folder.
pub(crate) struct Opened {
    pub wiki: Wiki,
    pub index: Index,
    pub changes: Changes,
    /// The index could not be kept, so the next search reads every page again.
    pub not_kept: Option<String>,
    /// What is wrong with the file of search lines; the pages are found by their text all the
    /// same.
    pub lines_problem: Option<String>,
    /// How many kept lines are of pages that left.
    pub lines_gone: usize,
    /// The lines of pages whose file is there and cannot be used now, such as one another
    /// program holds. They stay for when it can.
    pub lines_waiting: Vec<Line>,
}

/// Brings a wiki's index up to date and keeps it. With `again` every page is read, else those
/// that changed. A page that left takes its search line along.
pub(crate) fn open(ctx: &Ctx, profile: &str, wiki: &Wiki, again: bool) -> Result<Opened> {
    let lines = search_lines::read(ctx, profile, wiki);
    let opened = read_in(ctx, profile, wiki, again, lines)?;
    if opened.lines_gone == 0 {
        return Ok(opened);
    }
    let dropped = search_lines::lock(ctx).and_then(|_lock| {
        // Read again under the lock: another command may have saved lines since.
        let lines = search_lines::read(ctx, profile, wiki)?;
        let opened = read_in(ctx, profile, wiki, false, Ok(lines))?;
        search_lines::write(ctx, profile, &opened)?;
        Ok(opened)
    });
    Ok(match dropped {
        Ok(now) => Opened {
            changes: opened.changes,
            lines_problem: opened.lines_problem.or(now.lines_problem),
            ..now
        },
        Err(e) => Opened {
            lines_problem: Some(format!(
                "a search line of a page that left wiki {} is still kept: {}",
                wiki.name, e.message
            )),
            ..opened
        },
    })
}

/// The same without dropping lines, for a caller that holds their lock. `lines` is the file of
/// them, read before the folder is looked at, so a line saved for a page made just now is not
/// taken for one whose page left. A caller that writes them stops when they could not be read.
pub(crate) fn read_in(
    ctx: &Ctx,
    profile: &str,
    wiki: &Wiki,
    again: bool,
    lines: Result<String>,
) -> Result<Opened> {
    if let Some(e) = not_copied(wiki) {
        return Err(e);
    }
    let folder = Path::new(&wiki.folder);
    let failed = |why: String| {
        Error::new(
            Kind::NotFound,
            format!("wiki {} cannot be read: {why}", wiki.name),
        )
        .next(format!(
            "bring the folder back, or roj wiki remove {}",
            wiki.name
        ))
    };
    if !folder.is_absolute() {
        return Err(failed(format!(
            "{} is not a whole path from the root",
            wiki.folder
        )));
    }
    let file = index_file(ctx, profile, &wiki.name);
    // An index that cannot be read is made again, like a damaged one.
    let kept = atomic_file::read_to_string_if_exists(&file)
        .ok()
        .flatten()
        .unwrap_or_default();
    let mut index = Index::from_text(&kept, &wiki.folder);
    let changes = roj_wiki::refresh(&mut index, folder, again)
        .map_err(|e| failed(format!("{}: {}", wiki.folder, e.source)))?;
    let not_kept = if changes.worth_keeping || kept.is_empty() {
        index
            .to_text()
            .map_err(|e| e.to_string())
            .and_then(|text| atomic_file::write_atomic(&file, &text).map_err(|e| e.message))
            .err()
    } else {
        None
    };
    let mut lines_gone = 0;
    let mut lines_waiting = Vec::new();
    let lines_problem = match lines {
        Ok(text) => {
            let unplaced = index.put_lines(&text);
            let skipped = |line: &Line| changes.skipped.iter().any(|s| s.holds(&line.page));
            let (waiting, gone): (Vec<Line>, Vec<Line>) =
                unplaced.gone.into_iter().partition(skipped);
            (lines_waiting, lines_gone) = (waiting, gone.len());
            (unplaced.unreadable > 0).then(|| {
                format!(
                    "{} of the search lines of wiki {} cannot be read; their pages need new ones",
                    unplaced.unreadable, wiki.name
                )
            })
        }
        Err(e) => Some(format!(
            "the search lines of wiki {} cannot be read: {}",
            wiki.name, e.message
        )),
    };
    Ok(Opened {
        wiki: wiki.clone(),
        index,
        changes,
        not_kept,
        lines_problem,
        lines_gone,
        lines_waiting,
    })
}

impl Opened {
    /// How many pages have no search line, or one older than the page.
    pub(crate) fn lines_due(&self) -> usize {
        self.index.pages().filter(|p| p.needs_line()).count()
    }

    /// The wiki was given search lines before, so its person said yes to them.
    pub(crate) fn has_lines(&self) -> bool {
        self.index.pages().any(|p| p.line().is_some())
    }
}

/// One section a search found.
#[derive(Debug, Clone, Serialize)]
pub struct WikiHit {
    /// What `roj wiki read` takes: `<wiki>:<file>#<section>`.
    pub page: String,
    pub title: String,
    /// The headings of the section; empty for the text above a page's first heading.
    pub heading: String,
    /// The page's address, when it names one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The day of its last change, `2026-12-14`.
    pub changed: String,
    pub line: String,
    /// For a page of a copy: what a look at the page itself is compared with.
    #[serde(flatten)]
    pub copied: Option<CopiedPage>,
}

/// Which page of the wiki a copied page is, and which version of it.
#[derive(Debug, Clone, Serialize)]
pub struct CopiedPage {
    pub page_id: String,
    pub version: u64,
    /// The day the space was copied, `2026-12-14`.
    pub copied: String,
}

/// What a search of a profile's wikis found.
#[derive(Debug, Default, Serialize)]
pub struct WikiPages {
    /// The wikis searched.
    pub wikis: Vec<String>,
    /// How many pages they hold.
    pub pages: usize,
    pub hits: Vec<WikiHit>,
    /// How many pages are new or changed since the search lines were written, in the wikis that
    /// have any.
    #[serde(skip_serializing_if = "is_zero")]
    pub lines_due: usize,
    /// Copies to make again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<WikiOffer>,
    /// A wiki that could not be searched or kept, with the reason.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<String>,
    /// What the profile's other wikis have, when the request names wikis and none of their pages
    /// was found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<Box<WikiPages>>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // serde gives a reference
fn is_zero(n: &usize) -> bool {
    *n == 0
}

pub(crate) fn check_words(words: &[String]) -> Result<()> {
    if words.len() > LINES {
        return Err(Error::new(
            Kind::Usage,
            format!(
                "--words is given at most {LINES} times, not {}",
                words.len()
            ),
        )
        .next("keep the lines most like the words of a page"));
    }
    Ok(())
}

/// Searches the wikis a request names, and the others only when those have no page for it; all
/// of them when it names none (ADR-0054).
pub(crate) fn find_asked(
    ctx: &Ctx,
    profile: &str,
    wikis: Vec<Wiki>,
    asked: &Asked,
    words: &[String],
) -> Result<WikiPages> {
    let (named, others): (Vec<Wiki>, Vec<Wiki>) = wikis
        .into_iter()
        .partition(|w| asked.named.is_empty() || asked.named.contains(&w.name));
    let mut found = find(ctx, profile, named, &asked.need, words)?;
    if found.hits.is_empty() && !others.is_empty() {
        let apart = find(ctx, profile, others, &asked.need, words)?;
        found.elsewhere = Some(Box::new(apart)).filter(|w| !w.hits.is_empty());
    }
    Ok(found)
}

/// Searches these wikis of the profile. A wiki that cannot be read is a problem beside the
/// others' pages, not the end of the search.
pub(crate) fn find(
    ctx: &Ctx,
    profile: &str,
    among: Vec<Wiki>,
    need: &str,
    words: &[String],
) -> Result<WikiPages> {
    check_words(words)?;
    let mut found = WikiPages::default();
    let mut wikis = Vec::new();
    let mut indexes = Vec::new();
    let mut copies = Vec::new();
    for wiki in among {
        let held = held(ctx, profile, &wiki);
        let offer = WikiOffer::of(&wiki, held.as_ref());
        let too_old = offer.as_ref().is_some_and(|o| !o.searched);
        found.offers.extend(offer);
        if too_old {
            continue;
        }
        match open(ctx, profile, &wiki, false) {
            Ok(o) => {
                if o.has_lines() {
                    found.lines_due += o.lines_due();
                }
                found.problems.extend(o.lines_problem.clone());
                found.wikis.push(wiki.name.clone());
                found.pages += o.index.pages().count();
                found.problems.extend(
                    o.not_kept
                        .map(|why| format!("the index of wiki {} was not kept: {why}", wiki.name)),
                );
                wikis.push(wiki);
                indexes.push(o.index);
                copies.push(held);
            }
            Err(e) => found.problems.push(e.message),
        }
    }
    let best = roj_wiki::search(&indexes, need, words, HITS);
    let mut committed = BTreeMap::new();
    for (n, wiki) in wikis.iter().enumerate() {
        let files: Vec<&str> = best
            .iter()
            .filter(|f| f.wiki == n)
            .map(|f| f.page.id.as_str())
            .collect();
        for (file, at) in last_commits(Path::new(&wiki.folder), &files) {
            committed.insert((n, file), at);
        }
    }
    let lines: Vec<_> = copies
        .iter()
        .map(|held| held.as_ref().map(|h| (h.day(), h.pages())))
        .collect();
    for f in &best {
        let wiki = &wikis[f.wiki];
        // A page that went away since the search still shows its title, without a line.
        let text = atomic_file::read_to_string(Path::new(&wiki.folder).join(&f.page.id))
            .unwrap_or_default();
        let hit = f.hit(&text, need, words);
        found.hits.push(WikiHit {
            page: format!("{}:{}#{}", wiki.name, f.page.id, f.section + 1),
            title: f.page.title.clone(),
            heading: hit.heading,
            link: f.page.link.clone(),
            changed: changed(
                f.page,
                committed.get(&(f.wiki, f.page.id.as_str())).copied(),
            ),
            line: hit.line,
            copied: lines[f.wiki].as_ref().and_then(|(day, pages)| {
                let page = pages.get(&f.page.id)?;
                Some(CopiedPage {
                    page_id: page.id.clone(),
                    version: page.version,
                    copied: day.clone(),
                })
            }),
        });
    }
    Ok(found)
}

/// The day a page last changed: what the page itself says, else its last commit, else its
/// file's time. A clone gives every file the time of the clone, so the commit comes first.
pub(crate) fn changed(page: &Page, commit: Option<i64>) -> String {
    let said = page.changed.as_deref().and_then(clock::parse);
    let at = said
        .or(commit)
        .unwrap_or_else(|| i64::try_from(page.modified).unwrap_or_default());
    clock::rfc3339(at).chars().take(10).collect()
}

/// When each of these files was last committed. A file that is not committed as it stands, or a
/// folder in no repository, is left out.
pub(crate) fn last_commits<'a>(folder: &Path, files: &[&'a str]) -> Vec<(&'a str, i64)> {
    let in_a_repository = folder.ancestors().any(|d| d.join(".git").exists());
    if files.is_empty() || !in_a_repository {
        return Vec::new();
    }
    let mut args = vec![
        "diff",
        "--name-only",
        "--relative",
        "--no-ext-diff",
        "-z",
        "HEAD",
        "--",
    ];
    args.extend(files);
    let edited = fetch::read_only(folder, &args);
    let logs: Vec<_> = files
        .iter()
        .map(|f| {
            let args = ["log", "-1", "--no-show-signature", "--format=%ct", "--", f];
            (*f, fetch::read_only(folder, &args))
        })
        .collect();
    // All are started before the first is waited for, so five files take the time of one.
    let Some(edited) = edited.and_then(fetch::printed) else {
        return Vec::new();
    };
    logs.into_iter()
        .filter_map(|(f, log)| Some((f, fetch::printed(log?)?)))
        .filter(|(f, _)| !edited.split('\0').any(|e| e == *f))
        .filter_map(|(f, at)| Some((f, at.trim().parse().ok()?)))
        .collect()
}

/// Which wiki, file and section `<wiki>:<file>#<section>` names. The section may be left out.
pub(crate) fn split_page(page: &str) -> Option<(&str, &str, Option<usize>)> {
    let (wiki, rest) = page.split_once(':')?;
    let section = rest
        .rsplit_once('#')
        .and_then(|(file, n)| Some((file, n.parse::<usize>().ok()?)))
        .filter(|(_, n)| *n > 0);
    Some(match section {
        Some((file, n)) => (wiki, file, Some(n - 1)),
        None => (wiki, rest, None),
    })
}

/// A page's name as a shell takes it: a file may hold spaces, or signs a shell would run.
pub(crate) fn typed(page: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_-./:#@+,".contains(c);
    if page.chars().all(plain) {
        page.to_string()
    } else {
        format!("'{}'", page.replace('\'', r"'\''"))
    }
}

/// The search `roj route` puts into a plan: a problem, or words that ask for the wiki, once the
/// profile has one. A named skill is the whole plan (ADR-0045), so then only the words count and
/// `is_a_problem` is false.
pub(crate) fn for_plan(
    ctx: &Ctx,
    profile: &str,
    args: &RouteArgs,
    wikis: Vec<Wiki>,
    asked: Option<Asked>,
    is_a_problem: bool,
) -> Result<Option<WikiPages>> {
    check_words(&args.words)?;
    let asked = asked.or_else(|| {
        is_a_problem.then(|| Asked {
            named: Vec::new(),
            need: args.need.clone(),
        })
    });
    match asked {
        Some(asked) if !args.no_terminal && !wikis.is_empty() => {
            find_asked(ctx, profile, wikis, &asked, &args.words).map(Some)
        }
        _ => Ok(None),
    }
}

impl WikiPages {
    /// The next command once there is something to open.
    pub(crate) fn next(&self) -> Option<String> {
        let elsewhere = self.elsewhere.iter().flat_map(|w| &w.hits);
        self.hits
            .iter()
            .chain(elsewhere)
            .next()
            .map(|h| format!("roj wiki read {}", typed(&h.page)))
    }

    /// A search found something to open, in a wiki the request names or in another.
    pub(crate) fn any(&self) -> bool {
        !self.hits.is_empty() || self.elsewhere.is_some()
    }

    pub(crate) fn lines(&self) -> Vec<String> {
        let mut lines = vec![if self.wikis.is_empty() {
            "wiki: none searched".to_string()
        } else {
            format!(
                "wiki: {}  pages: {}  found: {}",
                self.wikis.join(" "),
                self.pages,
                self.hits.len()
            )
        }];
        for h in &self.hits {
            lines.push(format!("  {}  changed {}", typed(&h.page), h.changed));
            lines.push(format!("    {}", h.named()));
            lines.extend(h.link.iter().map(|l| format!("    {l}")));
            lines.extend(h.copied.iter().map(|c| format!("    {}", c.said())));
            if !h.line.is_empty() {
                lines.push(format!("    {}", h.line));
            }
        }
        lines.extend(
            self.offers
                .iter()
                .map(|o| format!("  offer: {}: {}", o.said(), o.command())),
        );
        if self.lines_due > 0 {
            lines.push(format!(
                "  search lines due: {}, for pages new or changed",
                self.lines_due
            ));
        }
        lines.extend(self.problems.iter().map(|p| format!("  problem: {p}")));
        if let Some(others) = &self.elsewhere {
            let mut apart = others.lines();
            apart[0] = apart[0].replacen("wiki:", "other wikis:", 1);
            lines.extend(apart);
        }
        lines
    }

    pub(crate) fn show(&self, v: &mut View) {
        v.table(
            self.hits
                .iter()
                .map(|h| {
                    let mut detail = vec![typed(&h.page)];
                    detail.extend(h.link.clone());
                    detail.extend(h.copied.as_ref().map(CopiedPage::said));
                    detail.extend(Some(h.line.clone()).filter(|l| !l.is_empty()));
                    Row::new(vec![
                        Cell::name(h.named()),
                        Cell::dim(format!("changed {}", friendly_date(&h.changed))),
                    ])
                    .detail(detail.iter().map(|l| harmless(l)).collect())
                })
                .collect(),
        );
        for o in &self.offers {
            v.paragraph(format!("{}: {}", o.said(), o.command()));
        }
        for p in &self.problems {
            v.paragraph(p.clone());
        }
        if let Some(others) = &self.elsewhere {
            v.section(format!("In other wikis: {}", others.wikis.join(", ")));
            others.show(v);
        }
    }
}

impl CopiedPage {
    fn said(&self) -> String {
        format!(
            "copy: page {} version {}, made {}",
            self.page_id, self.version, self.copied
        )
    }
}

impl WikiHit {
    fn named(&self) -> String {
        if self.heading.is_empty() {
            self.title.clone()
        } else if self.heading.starts_with("(part ") {
            format!("{} {}", self.title, self.heading)
        } else {
            format!("{} > {}", self.title, self.heading)
        }
    }
}

/// The name of a page's file as a person reads it.
pub(crate) fn file_of(wiki: &Wiki, id: &str) -> String {
    display(&Path::new(&wiki.folder).join(id))
}
