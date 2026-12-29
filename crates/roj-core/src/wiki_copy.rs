//! A copy of one Confluence space, kept in a private Git repository of the person's and in the
//! data folder, where a search reads it (ADR-0049). `update` is all or nothing: it lists the
//! space, reads the pages that changed, checks every file for secrets, replaces the
//! repository's one commit, and only then lets this computer's search see the new copy.

pub(crate) mod choose;
pub(crate) mod confluence;
mod leaks;
pub(crate) mod marker;
mod repository;
pub(crate) mod storage;

#[cfg(test)]
mod rules;

use crate::atomic_file::{self, Scratch};
use crate::clock;
use crate::error::{Error, Kind, Result};
use crate::fetch;
use crate::paths::{ScopeKind, display};
use crate::registry::Ctx;
use crate::search_lines::{self, IN_A_COPY as LINES};
use crate::tool::{self, ToolInfo, ToolKind};
use choose::{Reading, open_places};
use confluence::{Ask, Failure, Listed, Listing, Space};
use leaks::Scanner;
use marker::{Marker, PageLine};
use repository::{Remote, Repository};
use roj_wiki::Line;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::TryLockError;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

pub(crate) use leaks::{INSTALL as INSTALL_SCANNER, PROGRAM as SCANNER};
pub(crate) use repository::address_problem;

const MARKER: &str = "roj-wiki.toml";
const PAGES: &str = "pages.jsonl";
/// Names the folder that holds the finished copy.
const CURRENT: &str = "current";
/// Why the last update ended without a new copy, for `roj doctor`.
const FAILED: &str = "failed";
/// The library skips a larger file, so a page that large would be a page nobody finds.
const LARGEST: usize = 2 * 1024 * 1024;
/// The section on installing confluence-cli and signing in to it.
const CONNECT: &str =
    "https://github.com/rojcarranza/roj/blob/main/docs/usage.md#your-wiki-searched-first";
const ONE_REQUEST: Duration = Duration::from_secs(120);
const A_DAY: i64 = 86_400;

pub(crate) const OFFER_AFTER: u32 = 7;
pub(crate) const STOP_AFTER: u32 = 45;

/// What `[profiles.<profile>.wikis.<name>]` says of a space to copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Source {
    pub tool: String,
    pub space: String,
    pub repo: String,
    /// Older than this many days, `/roj` offers to update the copy.
    pub offer_after_days: u32,
    /// Older than this many days, no search reads it.
    pub stop_after_days: u32,
}

/// Why a space's key cannot be used; none when it can. It goes into a query and a folder's name.
pub(crate) fn space_problem(key: &str) -> Option<String> {
    if key.starts_with('~') {
        return Some(format!(
            "{key} is someone's personal space, which is not copied"
        ));
    }
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let ok = key.starts_with(|c: char| c.is_ascii_alphanumeric())
        && key.len() <= 255
        && key.chars().all(plain);
    (!ok).then(|| format!("{key:?} is not a space's key, as in a page's address"))
}

/// The folder of a space's pages in the copy.
fn pages_folder(space: &str) -> String {
    let lower = space.to_ascii_lowercase();
    let device = ["con", "prn", "aux", "nul"].contains(&lower.as_str())
        || (lower.len() == 4
            && (lower.starts_with("com") || lower.starts_with("lpt"))
            && lower.ends_with(|c: char| c.is_ascii_digit()));
    if device || lower == "node_modules" {
        // Windows opens a device by these names, and the search skips the last one.
        format!("space-{space}")
    } else {
        space.to_string()
    }
}

/// Where a wiki's copy is kept: everything `roj wiki remove` deletes.
pub(crate) fn home(ctx: &Ctx, profile: &str, name: &str) -> PathBuf {
    ctx.dirs.data.join("wiki-copies").join(profile).join(name)
}

/// A finished copy on this computer.
#[derive(Debug, Clone)]
pub(crate) struct Held {
    pub folder: PathBuf,
    pub marker: Marker,
}

impl Held {
    /// How many whole days ago the wiki was read. A clock set back counts as today.
    pub(crate) fn days(&self) -> i64 {
        (clock::now_secs() - self.marker.seconds()).max(0) / A_DAY
    }

    /// The day the wiki was read, `2026-12-14`.
    pub(crate) fn day(&self) -> String {
        self.marker.updated.chars().take(10).collect()
    }

    /// Each page's line, by the page's file.
    pub(crate) fn pages(&self) -> BTreeMap<String, PageLine> {
        page_lines(&self.folder, &self.marker.space)
    }
}

fn page_lines(folder: &Path, space: &str) -> BTreeMap<String, PageLine> {
    let folder_name = pages_folder(space);
    atomic_file::read_to_string(folder.join(PAGES))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| serde_json::from_str::<PageLine>(l).ok())
        // The number becomes part of a request and a file's name, and the repository's file may
        // have been changed by hand.
        .filter(|p| !p.id.is_empty() && p.id.bytes().all(|b| b.is_ascii_digit()))
        .map(|p| (p.file(&folder_name), p))
        .collect()
}

/// The finished copy, when there is one of this very space.
pub(crate) fn held(ctx: &Ctx, profile: &str, name: &str, source: &Source) -> Option<Held> {
    let home = home(ctx, profile, name);
    let current = atomic_file::read_to_string(home.join(CURRENT)).ok()?;
    let folder = home.join("copies").join(current.trim());
    let marker = Marker::parse(&atomic_file::read_to_string(folder.join(MARKER)).ok()?)?;
    (marker.space == source.space).then_some(Held { folder, marker })
}

/// Why the last update of this copy ended without one.
pub(crate) fn last_failure(ctx: &Ctx, profile: &str, name: &str) -> Option<String> {
    atomic_file::read_to_string(home(ctx, profile, name).join(FAILED)).ok()
}

/// What an update did.
#[derive(Debug, Default)]
pub(crate) struct Outcome {
    pub added: usize,
    pub changed: usize,
    pub removed: usize,
    /// How many pages' text was asked for.
    pub read: usize,
    /// Pages with a read restriction, their own or from above. They are counted, not named.
    pub restricted: usize,
    /// Pages whose restriction the wiki did not say in full.
    pub unknown: usize,
    /// The pages left out because a secret was found in them, each by its title, or by its number
    /// when the title may hold the secret.
    pub secrets: Vec<String>,
    /// The pages left out because the wiki could not give their text or it could not be written as
    /// Markdown, by number, with the reason. No scan has seen their titles.
    pub unreadable: Vec<String>,
    /// The numbers of the pages the new copy has as the last one had them, because the wiki could
    /// not give their new text.
    pub kept: Vec<String>,
}

/// Runs the wiki's tool, once a request.
struct Tool<'a> {
    ctx: &'a Ctx,
    program: PathBuf,
    name: String,
    work: PathBuf,
}

impl Tool<'_> {
    /// Sends one request; none when the tool was stopped because no answer came in time.
    fn send(&self, path: &str, fields: &[(&str, &str)]) -> Result<Option<Output>> {
        let mut command = Command::new(&self.program);
        command
            .current_dir(&self.work)
            // The tool refuses everything but a read in this mode, whatever it is asked.
            .env("CONFLUENCE_READ_ONLY", "true")
            .args(["--json", "api", "-X", "GET", path]);
        for (name, value) in fields {
            command.args(["-f", &format!("{name}={value}")]);
        }
        self.ctx
            .progress
            .fetching(&self.name, || {
                fetch::output_by(command, &self.work, Instant::now() + ONE_REQUEST)
            })
            .map_err(|e| self.failed(Kind::Io, &e.to_string()))
    }

    fn failed(&self, kind: Kind, why: &str) -> Error {
        Error::new(kind, format!("{}: {why}", self.name))
    }
}

impl Ask for Tool<'_> {
    fn get(&self, path: &str, fields: &[(&str, &str)]) -> std::result::Result<Value, Failure> {
        let name = &self.name;
        let mut out = self.send(path, fields).map_err(Failure::Other)?;
        if out.is_none() {
            // One of a large space's hundred requests may stall and be answered at once when it is
            // sent again (ADR-0049). It only reads, so sending it twice changes nothing.
            out = self.send(path, fields).map_err(Failure::Other)?;
        }
        let out = out.ok_or_else(|| {
            let why = "the wiki did not answer in time, asked twice";
            Failure::Other(self.failed(Kind::Network, why))
        })?;
        if out.status.success() {
            return match serde_json::from_slice::<Value>(&out.stdout) {
                Ok(v) if v.is_object() => Ok(v),
                _ => Err(Failure::NotConfluence),
            };
        }
        let said = String::from_utf8_lossy(&out.stderr);
        let answer: Value = serde_json::from_str(said.trim()).unwrap_or_default();
        match answer["status"].as_u64() {
            // 410: Cloud says so of requests it took away.
            Some(404 | 410) => Err(Failure::Missing),
            Some(status @ (401 | 403)) => {
                let refused = Error::new(Kind::Network, "the wiki refused the sign-in").next(
                    format!("sign in to {name} again, then run it again; nothing was changed"),
                );
                // Data Center's words for a page the caller may not view. `valid` only says that the
                // request had no errors: a caller whose sign-in has ended gets the same words, which
                // is why `Space::still_shown` asks again.
                let said = &answer["details"]["data"];
                Err(
                    if status == 403 && said["valid"] == true && said["authorized"] == false {
                        Failure::NotShown(refused)
                    } else {
                        Failure::Other(refused)
                    },
                )
            }
            status => {
                let why = answer["error"]
                    .as_str()
                    .or_else(|| said.lines().map(str::trim).find(|l| !l.is_empty()))
                    .unwrap_or("it failed without a word");
                let why: String = why.chars().take(200).collect();
                let failed = self.failed(Kind::Network, &why);
                Err(if status == Some(500) {
                    Failure::Broke(failed)
                } else {
                    Failure::Other(failed)
                })
            }
        }
    }
}

/// The tool that reads the wiki, from the computer's own file: a project's file comes with a
/// clone and must not choose it.
pub(crate) fn wiki_tool(ctx: &Ctx, name: &str) -> Result<ToolInfo> {
    let tools: Vec<ToolInfo> = tool::all_tools(ctx)?
        .into_iter()
        .filter(|t| t.scope == ScopeKind::Machine && t.kind == ToolKind::Program)
        .collect();
    tool::find_tool(&tools, name).cloned().map_err(|_| {
        Error::new(
            Kind::NotRegistered,
            format!("tool {name} is not registered on this computer"),
        )
        .next(format!(
            "roj tool add {name} --use \"<what it does>\" --outside, once it is installed and signed in; for confluence-cli see {CONNECT}"
        ))
    })
}

/// Copies the space again. Nothing the person has changes unless every step went well.
pub(crate) fn update(ctx: &Ctx, profile: &str, name: &str, source: &Source) -> Result<Outcome> {
    let home = home(ctx, profile, name);
    atomic_file::create_dir_all(&home)?;
    let lock_path = home.join("update.lock");
    let lock = atomic_file::open_lock_file(&lock_path)?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            return Err(Error::new(
                Kind::State,
                format!("wiki {name} is being updated by another command"),
            )
            .next("wait for it to finish"));
        }
        Err(TryLockError::Error(e)) => return Err(Error::io(display(&lock_path), &e)),
    }
    // What an update that was killed left; the lock says none is running.
    let _ = std::fs::remove_dir_all(home.join("tmp"));
    sweep_copies(&home);
    let ended = copy(ctx, profile, name, source, &home);
    let note = home.join(FAILED);
    // Only for `roj doctor`: a note that cannot be kept changes nothing about the update.
    let _ = match &ended {
        Ok(_) if note.exists() => atomic_file::remove_file(&note),
        Ok(_) => Ok(()),
        Err(e) => atomic_file::write_atomic(&note, &e.message),
    };
    ended
}

/// Deletes the copy on this computer. The repository is the person's to delete.
pub(crate) fn remove(ctx: &Ctx, profile: &str, name: &str) -> Result<()> {
    let home = home(ctx, profile, name);
    if !home.exists() {
        return Ok(());
    }
    let lock = atomic_file::open_lock_file(&home.join("update.lock"))?;
    if lock.try_lock().is_err() {
        return Err(
            Error::new(Kind::State, format!("wiki {name} is being updated"))
                .next("wait for it to finish, then remove it"),
        );
    }
    // Windows deletes no folder with an open file in it.
    drop(lock);
    atomic_file::remove_dir_all(&home)
}

/// Deletes the copies no search reads. Another program may hold a file of one open on Windows;
/// the next update tries again.
fn sweep_copies(home: &Path) {
    let current = atomic_file::read_to_string(home.join(CURRENT)).unwrap_or_default();
    let Ok(entries) = std::fs::read_dir(home.join("copies")) else {
        return;
    };
    for entry in entries.filter_map(std::result::Result::ok) {
        if entry.file_name().to_string_lossy() != current.trim() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn copy(ctx: &Ctx, profile: &str, name: &str, source: &Source, home: &Path) -> Result<Outcome> {
    let tool = wiki_tool(ctx, &source.tool)?;
    let program = tool.found.clone().ok_or_else(|| {
        Error::new(Kind::NotFound, format!("{} is not on the path", tool.name)).next(
            tool.install
                .clone()
                .unwrap_or_else(|| format!("install {}, then run it again", tool.name)),
        )
    })?;
    let scratch = Scratch::new(home, "update")?;
    let work = scratch.path();
    let ask = Tool {
        ctx,
        program,
        name: tool.name,
        work: work.to_path_buf(),
    };
    let scanner = Scanner::ready(work)?;
    let repository = Repository::open(&source.repo, work)?;
    repository.refuse_public()?;
    let remote = repository.read()?;
    refuse_others(&remote, &source.space, None)?;

    // The published copy comes first: a new computer has one even when the wiki does not answer.
    let base = published(&repository, &remote, work)?;
    let mine = held(ctx, profile, name, source);
    let lines = merged_lines(mine.as_ref(), base.as_ref())?;
    let base = match (base, mine) {
        (Some(base), mine)
            if mine
                .as_ref()
                .is_none_or(|m| m.marker.seconds() < base.marker.seconds()) =>
        {
            let commit = remote.commit.as_deref().unwrap_or_default();
            let folder = install(ctx, profile, name, source, &base.folder, commit)?;
            Some(Held { folder, ..base })
        }
        (base, _) => base,
    };

    // Read now, because the folder may be gone once the new copy is in place.
    let was: BTreeMap<String, u64> = base
        .iter()
        .flat_map(|b| b.pages().into_values().map(|p| (p.id, p.version)))
        .collect();

    let space = confluence::find_space(&ask, &source.space)?;
    refuse_others(&remote, &source.space, Some(&space.site))?;
    let mut outcome = Outcome::default();
    let new = work.join("new");
    let files = write_copy(
        &ask,
        &space,
        source,
        base.as_ref(),
        &lines,
        &new,
        &mut outcome,
    )?;
    let files = without_secrets(&scanner, &new, files, source, &space.site, &mut outcome)?;

    let commit = repository.commit(&new, &files.names())?;
    repository.publish(&commit, remote.commit.as_deref())?;
    install(ctx, profile, name, source, &new, &commit).map_err(|e| {
        Error::new(
            e.kind,
            format!(
                "the repository has the new copy, and this computer still the old one: {}",
                e.message
            ),
        )
        .next("run it again")
    })?;
    sweep_copies(home);
    let now: BTreeMap<&String, u64> = files.pages.iter().map(|(id, p)| (id, p.version)).collect();
    outcome.added = now.keys().filter(|id| !was.contains_key(**id)).count();
    outcome.changed = now
        .iter()
        .filter(|(id, v)| was.get(**id).is_some_and(|old| old != *v))
        .count();
    outcome.removed = was.keys().filter(|id| !now.contains_key(id)).count();
    Ok(outcome)
}

fn refuse_others(remote: &Remote, space: &str, site: Option<&str>) -> Result<()> {
    if let Some(why) = choose::refusal(&remote.found, space, site) {
        return Err(
            Error::new(Kind::Refused, format!("{why}, so it is left as it is"))
                .next("make a new, empty repository for this copy, without a first file"),
        );
    }
    if remote.marker.as_ref().is_some_and(Marker::newer_format) {
        return Err(
            Error::new(Kind::State, "a newer Roj wrote the copy in the repository")
                .next("update Roj on this computer, then run it again"),
        );
    }
    Ok(())
}

/// The repository's copy, checked out; none when it has none or not a whole one.
fn published(repository: &Repository, remote: &Remote, work: &Path) -> Result<Option<Held>> {
    let Some(marker) = remote.marker.clone().filter(Marker::same_format) else {
        return Ok(None);
    };
    let folder = work.join("published");
    repository.check_out(&folder)?;
    let held = Held { folder, marker };
    let pages = held.pages();
    let whole = pages.len() == held.marker.pages
        && pages.keys().all(|file| held.folder.join(file).is_file());
    Ok(whole.then_some(held))
}

/// Makes `from` the copy a search reads: its folder moves beside the old one, and one small
/// file that is replaced in one step says which of the two counts. The lines saved on this
/// computer go along, also those saved while the wiki was read: the next update publishes them.
fn install(
    ctx: &Ctx,
    profile: &str,
    name: &str,
    source: &Source,
    from: &Path,
    commit: &str,
) -> Result<PathBuf> {
    let home = home(ctx, profile, name);
    let _lines = search_lines::lock(ctx)?;
    if let Some(mine) = held(ctx, profile, name, source) {
        let next = Held {
            folder: from.to_path_buf(),
            marker: mine.marker.clone(),
        };
        let lines = merged_lines(Some(&mine), Some(&next))?;
        let pages = next.pages();
        let text = lines_of(pages.iter().map(|(file, p)| (&p.id, file.clone())), &lines)?;
        atomic_file::write(from.join(LINES), text)?;
    }
    let to = home.join("copies").join(commit);
    atomic_file::create_dir_all(home.join("copies"))?;
    if to.exists() {
        atomic_file::remove_dir_all(&to)?;
    }
    atomic_file::rename(from, &to)?;
    atomic_file::write_atomic(&home.join(CURRENT), commit)?;
    Ok(to)
}

/// The pages of a new copy, by their number.
struct Files {
    pages: BTreeMap<String, PageLine>,
    folder_name: String,
}

impl Files {
    fn names(&self) -> BTreeSet<String> {
        self.pages
            .values()
            .map(|p| p.file(&self.folder_name))
            .chain([MARKER, PAGES, LINES].map(str::to_string))
            .collect()
    }
}

fn write_copy(
    ask: &dyn Ask,
    space: &Space,
    source: &Source,
    base: Option<&Held>,
    lines: &BTreeMap<String, Line>,
    new: &Path,
    outcome: &mut Outcome,
) -> Result<Files> {
    let mut listing = space.list(ask)?;
    let old: BTreeMap<String, (String, PageLine)> = base
        .iter()
        .flat_map(|b| b.pages())
        .map(|(file, p)| (p.id.clone(), (file, p)))
        .collect();
    whole(ask, space, &listing, old.keys())?;

    let open = open_places(&listing.places());
    let due: Vec<String> = listing
        .pages
        .values()
        .filter(|p| open.contains(&p.id))
        .filter(|p| old.get(&p.id).is_none_or(|(_, o)| o.version != p.version))
        .map(|p| p.id.clone())
        .collect();
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    let mut textless = BTreeSet::new();
    for text in space.texts(ask, &due, listing.pages.len())? {
        let id = text.page.id.clone();
        listing.pages.insert(id.clone(), text.page);
        if let Some(storage) = text.storage {
            texts.insert(id, storage);
        } else {
            textless.insert(id);
        }
    }
    for id in due
        .iter()
        .filter(|id| !texts.contains_key(*id) && !textless.contains(*id))
    {
        // It went away between the list and now, and what is below it is no longer known.
        listing.pages.remove(id);
    }
    space.still_shown(ask)?;
    outcome.read = texts.len();
    // Asked again, because the texts came with a newer answer on who may read each page.
    let open = open_places(&listing.places());
    if !textless.is_empty() {
        let unchanged = old.keys().filter(|id| !due.contains(*id));
        let others: Vec<&String> = texts
            .keys()
            .chain(unchanged)
            .filter(|id| open.contains(*id))
            .collect();
        space.still_gives_texts(ask, &others)?;
    }

    let folder_name = pages_folder(&source.space);
    atomic_file::create_dir_all(new.join(&folder_name))?;
    let mut pages = BTreeMap::new();
    for page in listing.pages.values() {
        if !open.contains(&page.id) {
            if left_out_for_lack_of_an_answer(page, &listing) {
                outcome.unknown += 1;
            } else {
                outcome.restricted += 1;
            }
            continue;
        }
        let last = old.get(&page.id);
        let line = match last {
            // With its old version too, so the next update asks for its new text again.
            Some((_, line)) if textless.contains(&page.id) => line.clone(),
            _ => PageLine::new(&space.site, page),
        };
        let body = match (texts.get(&page.id), last, base) {
            (Some(storage), ..) => storage::markdown(storage),
            (None, Some((file, _)), Some(b)) => {
                let text = atomic_file::read_to_string(b.folder.join(file))?;
                marker::body(&text)
                    .map(str::to_string)
                    .ok_or_else(|| "its file in the repository was changed by hand".into())
            }
            _ => Err("the wiki answered 500 for its text".into()),
        };
        let text = body.map(|b| line.front() + &b).and_then(|t| {
            if t.len() > LARGEST {
                Err("it is larger than 2 MB".to_string())
            } else {
                Ok(t)
            }
        });
        match text {
            Ok(text) => {
                atomic_file::write(new.join(line.file(&folder_name)), text)?;
                if textless.contains(&page.id) {
                    outcome.kept.push(page.id.clone());
                }
                pages.insert(page.id.clone(), line);
            }
            Err(why) => outcome.unreadable.push(format!("page {}: {why}", line.id)),
        }
    }
    let files = Files { pages, folder_name };
    write_lists(new, &files, lines, source, &space.site)?;
    Ok(files)
}

/// Whether nothing the wiki said restricts the page: its setting, or one above it, is missing.
fn left_out_for_lack_of_an_answer(page: &Listed, listing: &Listing) -> bool {
    let places = listing.places();
    let mut next = vec![page.id.clone()];
    let mut seen = BTreeSet::new();
    while let Some(id) = next.pop() {
        let Some(place) = places.get(&id) else {
            continue;
        };
        if place.reading == Reading::Restricted {
            return false;
        }
        if seen.insert(id) {
            next.extend(place.above.iter().flatten().cloned());
        }
    }
    true
}

/// Refuses a list that leaves out a page the last copy has and the wiki still shows: pages move
/// between two requests, and a page that fell between them must not count as deleted.
fn whole<'a>(
    ask: &dyn Ask,
    space: &Space,
    listing: &Listing,
    old: impl Iterator<Item = &'a String>,
) -> Result<()> {
    for id in old.filter(|id| !listing.pages.contains_key(*id)) {
        if space.still_there(ask, id)? {
            return Err(Error::new(
                Kind::State,
                "the wiki's list of pages is not whole: it left out one that is still there",
            )
            .next("run it again; nothing was changed"));
        }
    }
    Ok(())
}

/// Writes the marker, the list of pages and the search lines of exactly these pages.
fn write_lists(
    new: &Path,
    files: &Files,
    lines: &BTreeMap<String, Line>,
    source: &Source,
    site: &str,
) -> Result<()> {
    let internal = |e: String| Error::new(Kind::Internal, e);
    let mut list = String::new();
    for page in files.pages.values() {
        list.push_str(&serde_json::to_string(page).map_err(|e| internal(e.to_string()))?);
        list.push('\n');
    }
    let named = files
        .pages
        .iter()
        .map(|(id, p)| (id, p.file(&files.folder_name)));
    let search = lines_of(named, lines)?;
    let marker = Marker::new(&source.space, site, files.pages.len());
    atomic_file::write(new.join(PAGES), list)?;
    atomic_file::write(new.join(LINES), search)?;
    atomic_file::write(new.join(MARKER), marker.text().map_err(internal)?)
}

/// The file of the lines of exactly these pages, each given by its number and its file.
fn lines_of<'a>(
    pages: impl Iterator<Item = (&'a String, String)>,
    lines: &BTreeMap<String, Line>,
) -> Result<String> {
    let mut text = String::new();
    for (id, file) in pages {
        if let Some(line) = lines.get(id) {
            // A page with a new title has a new file, and its line goes along.
            let line = Line {
                page: file,
                ..line.clone()
            };
            let line = serde_json::to_string(&line)
                .map_err(|e| Error::new(Kind::Internal, format!("a search line: {e}")))?;
            text.push_str(&line);
            text.push('\n');
        }
    }
    Ok(text)
}

/// The search lines of both copies, by page number. Of two lines for a page, one written for the
/// page as its copy has it counts before an older one, then the one beside the newer version of
/// the page, then this computer's.
fn merged_lines(mine: Option<&Held>, base: Option<&Held>) -> Result<BTreeMap<String, Line>> {
    let of = |held: Option<&Held>| -> Result<BTreeMap<String, (u64, Line)>> {
        let Some(held) = held else {
            return Ok(BTreeMap::new());
        };
        let pages = held.pages();
        let text = search_lines::in_copy(&held.folder)?;
        Ok(text
            .lines()
            .filter_map(|l| serde_json::from_str::<Line>(l).ok())
            .filter_map(|l| {
                let page = pages.get(&l.page)?;
                Some((page.id.clone(), (page.version, l)))
            })
            .collect())
    };
    let rank = |held: Option<&Held>, (version, line): &(u64, Line)| {
        let text = held.and_then(|h| atomic_file::read_to_string(h.folder.join(&line.page)).ok());
        let current = text.is_some_and(|t| roj_wiki::version_of(&t) == line.version);
        (current, *version)
    };
    let mut out = of(base)?;
    for (id, line) in of(mine)? {
        let theirs = out.get(&id).filter(|o| **o != line);
        if theirs.is_none_or(|o| rank(mine, &line) >= rank(base, o)) {
            out.insert(id, line);
        }
    }
    Ok(out.into_iter().map(|(id, (_, line))| (id, line)).collect())
}

/// Leaves out every page a secret is found in, in its text, its title or its search line, until
/// the scanner finds nothing in the files that are left.
fn without_secrets(
    scanner: &Scanner,
    new: &Path,
    mut files: Files,
    source: &Source,
    site: &str,
    outcome: &mut Outcome,
) -> Result<Files> {
    // Each round takes at least one page out, so it ends.
    loop {
        let leaks = scanner.scan(new)?;
        if leaks.is_empty() {
            return Ok(files);
        }
        let by_file: BTreeMap<String, String> = files
            .pages
            .iter()
            .map(|(id, p)| (p.file(&files.folder_name), id.clone()))
            .collect();
        let order: Vec<String> = files.pages.keys().cloned().collect();
        let lines = atomic_file::read_to_string(new.join(LINES))?;
        let with_lines: Vec<Option<String>> = lines
            .lines()
            .map(|l| {
                let line: Line = serde_json::from_str(l).ok()?;
                by_file.get(&line.page).cloned()
            })
            .collect();
        // Each page a finding is in, and whether its title may be shown. Its search line names
        // its file, which is made of the title.
        let mut named: BTreeMap<String, bool> = BTreeMap::new();
        for leak in &leaks {
            let at = leak.line.checked_sub(1);
            let (id, in_body) = match leak.file.as_str() {
                PAGES => (at.and_then(|n| order.get(n)).cloned(), false),
                LINES => (at.and_then(|n| with_lines.get(n)).cloned().flatten(), false),
                file => {
                    let id = by_file.get(file).cloned();
                    let front = id
                        .as_ref()
                        .and_then(|id| files.pages.get(id))
                        .map_or(0, |p| p.front().lines().count());
                    (id, leak.line > front)
                }
            };
            if let Some(id) = id {
                *named.entry(id).or_insert(true) &= in_body;
            }
        }
        if named.is_empty() {
            return Err(Error::new(
                Kind::Refused,
                "gitleaks found a secret in the copy's own list, so nothing is copied",
            )
            .next(format!("check the settings of space {}", source.space)));
        }
        let kept: BTreeMap<String, Line> = lines
            .lines()
            .zip(&with_lines)
            .filter_map(|(l, id)| Some((id.clone()?, serde_json::from_str(l).ok()?)))
            .collect();
        for (id, title_is_clean) in named {
            if let Some(page) = files.pages.remove(&id) {
                atomic_file::remove_file(new.join(page.file(&files.folder_name)))?;
                outcome.kept.retain(|kept| *kept != id);
                outcome.secrets.push(if title_is_clean {
                    page.title
                } else {
                    format!("page {id}")
                });
            }
        }
        write_lists(new, &files, &kept, source, site)?;
    }
}
