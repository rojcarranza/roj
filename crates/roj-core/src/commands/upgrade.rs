//! `roj upgrade`: looks up the newest released roj and puts it in place of the installed one
//! (ADR-0055). Until the last step, the swap, the installed program is not touched, so a run
//! that fails or is stopped leaves a roj that runs.

use crate::atomic_file::{self, Scratch};
use crate::error::{Error, Kind, Result};
use crate::fetch;
use crate::host;
use crate::output::Report;
use crate::paths::display;
use crate::registry::Ctx;
use crate::view::{Mark, View};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const GITHUB: &str = "https://github.com";
/// Where releases are read from in place of `GITHUB`; the installer reads the same variable.
const BASE_URL: &str = "ROJ_INSTALLER_GITHUB_BASE_URL";
const REPOSITORY: &str = "rojcarranza/roj";

/// The line `docs/install.md` gives; a test holds the two together.
const INSTALL_LINE: &str = "curl --proto '=https' --tlsv1.2 -LsSf https://github.com/rojcarranza/roj/releases/latest/download/roj-installer.sh | sh && export PATH=\"$HOME/.local/bin:$PATH\" && roj init";
/// Ends in `roj setup`, because `roj init` brings back starter skills the person removed.
const CARGO_LINE: &str = "cargo install roj && roj setup";

const PROGRAM: &str = if cfg!(windows) { "roj.exe" } else { "roj" };
/// Beside the program, because a rename cannot cross disks. One name is enough under the lock.
const FOLDER: &str = ".roj-upgrade";

const LOOK_UP: Duration = Duration::from_mins(2);
const DOWNLOAD: Duration = Duration::from_mins(30);
const UNPACK: Duration = Duration::from_mins(5);
/// Security software may read a new program whole before it lets it start.
const TRIAL: Duration = Duration::from_mins(2);

pub struct UpgradeArgs<'a> {
    /// The running program's own version and the system it was built for.
    pub version: &'a str,
    pub target: &'a str,
}

#[derive(Debug, Serialize)]
pub struct UpgradeResult {
    /// The version that ran the command.
    pub from: String,
    pub newest: String,
    pub upgraded: bool,
    /// The program in place now.
    pub program: String,
    /// Why the new program's `roj setup` could not refresh the skill files.
    pub setup_failed: Option<String>,
}

pub fn upgrade(ctx: &Ctx, args: &UpgradeArgs) -> Result<UpgradeResult> {
    let running =
        std::env::current_exe().map_err(|e| Error::io("the path of the running roj", &e))?;
    let place = atomic_file::canonicalize(&running)?;
    let base = base_url();
    let newest = newest(ctx, &base)?;
    let mut result = UpgradeResult {
        from: args.version.to_string(),
        newest: newest.version.clone(),
        upgraded: false,
        program: display(&place),
        setup_failed: None,
    };
    let installed = Number::read(args.version)
        .ok_or_else(|| Error::new(Kind::Internal, "roj cannot read its own version"))?;
    if newest.number <= installed {
        return Ok(result);
    }
    let refused = |why: String, line: &str| {
        let message = format!("roj {} is out, but {why}; nothing changed", newest.version);
        Err(Error::new(Kind::Refused, message).next_to_paste(line))
    };
    let this = format!("this copy of roj {}", args.version);
    let receipt = match copy_at(&place) {
        Copy::Installers { receipt } => receipt,
        Copy::Cargos => return refused(format!("cargo installed {this}"), CARGO_LINE),
        Copy::Other => {
            let why = format!("the install line did not put {this} here");
            return refused(why, INSTALL_LINE);
        }
    };
    let release = newest.file_for(args.target)?;
    replace(ctx, args, &release, &base, &place, &receipt)?;
    result.upgraded = true;
    stop_point();
    // By the path the person starts, which is the one the skill files then name.
    result.setup_failed = set_up(&running).err();
    Ok(result)
}

/// Everything up to and including the swap.
fn replace(
    ctx: &Ctx,
    args: &UpgradeArgs,
    release: &Release,
    base: &str,
    place: &Path,
    receipt: &Path,
) -> Result<()> {
    let stays = |e: Error| {
        let message = format!("{}; roj {} stays in place", e.message, args.version);
        Error { message, ..e }
    };
    let Some(home) = place.parent() else {
        return Err(Error::new(Kind::Internal, "the program is in no folder"));
    };
    let _lock = lock(receipt)?;
    remove_set_aside(home);
    stop_point();
    let folder = Folder::new(home.join(FOLDER)).map_err(stays)?;
    stop_point();
    let new = ctx
        .progress
        .fetching(&format!("roj {}", release.version), || {
            download(release, base, &folder.0)
        })
        .and_then(|()| unpack(release, &folder.0))
        .and_then(|new| try_out(release, &new, &folder.0).map(|()| new))
        .map_err(stays)?;
    stop_point();
    let aside = cfg!(windows).then(|| free_name(home, args.version));
    swap(&new, place, aside.as_deref())
}

/// A version as numbers, and whether it is a release: `0.3.0-rc.1` comes before `0.3.0`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Number([u64; 3], bool);

impl Number {
    fn read(version: &str) -> Option<Number> {
        let version = version.split('+').next()?;
        let (numbers, release) = match version.split_once('-') {
            Some((numbers, _)) => (numbers, false),
            None => (version, true),
        };
        let parts: Vec<u64> = numbers
            .split('.')
            .map(|p| p.parse().ok())
            .collect::<Option<_>>()?;
        Some(Number(parts.try_into().ok()?, release))
    }
}

/// The newest release, as its own `dist-manifest.json` describes it.
struct Newest {
    version: String,
    number: Number,
    manifest: Value,
}

/// Its file for one system.
struct Release {
    version: String,
    archive: String,
    sha256: String,
}

fn base_url() -> String {
    let set = std::env::var(BASE_URL).ok().filter(|v| !v.is_empty());
    let base = set.as_deref().unwrap_or(GITHUB);
    base.trim_end_matches('/').to_string()
}

/// Reads the file every release carries, not GitHub's API, which allows one network address 60
/// calls an hour.
fn newest(ctx: &Ctx, base: &str) -> Result<Newest> {
    let scratch = Scratch::new(&ctx.dirs.data, "upgrade")?;
    let url = format!("{base}/{REPOSITORY}/releases/latest/download/dist-manifest.json");
    let cannot = "cannot look up the newest roj";
    let out = ctx.progress.fetching("roj's release manifest", || {
        printed(curl(base, &url), scratch.path(), LOOK_UP, cannot)
    })?;
    Newest::read(&out.stdout)
}

fn unreadable(what: &str) -> Error {
    let message = format!("the newest release's dist-manifest.json {what}");
    Error::new(Kind::Parse, message)
}

impl Newest {
    fn read(text: &[u8]) -> Result<Newest> {
        let manifest: Value =
            serde_json::from_slice(text).map_err(|e| unreadable(&format!("is not JSON: {e}")))?;
        let version = manifest["releases"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|r| r["app_name"] == "roj")
            .and_then(|r| r["app_version"].as_str())
            .ok_or_else(|| unreadable("names no version of roj"))?
            .to_string();
        let number = Number::read(&version)
            .filter(|n| n.1)
            .ok_or_else(|| unreadable(&format!("names a version roj cannot read: {version}")))?;
        Ok(Newest {
            version,
            number,
            manifest,
        })
    }

    fn file_for(self, target: &str) -> Result<Release> {
        let Newest {
            version, manifest, ..
        } = self;
        let file = manifest["artifacts"]
            .as_object()
            .into_iter()
            .flatten()
            .find(|(_, a)| {
                a["kind"] == "executable-zip"
                    && a["target_triples"]
                        .as_array()
                        .is_some_and(|t| t.iter().any(|t| t == target))
            });
        let Some((name, about)) = file else {
            return Err(Error::new(
                Kind::NotFound,
                format!("roj {version} has no file for this system, {target}"),
            ));
        };
        // The name becomes a file name, a part of an address and an argument.
        let plain = |c: char| c.is_ascii_alphanumeric() || "._-".contains(c);
        if !name.starts_with("roj-") || !name.chars().all(plain) {
            return Err(unreadable(&format!(
                "names a file roj will not take: {name}"
            )));
        }
        let sha256 = about["checksums"]["sha256"]
            .as_str()
            .ok_or_else(|| unreadable(&format!("has no SHA-256 for {name}")))?;
        Ok(Release {
            version,
            archive: name.clone(),
            sha256: sha256.to_string(),
        })
    }
}

/// Who put the running program where it is.
enum Copy {
    Installers { receipt: PathBuf },
    Cargos,
    Other,
}

fn copy_at(place: &Path) -> Copy {
    let Some(home) = place.parent() else {
        return Copy::Other;
    };
    // Asked first: cargo would go on counting a program it installed as its own.
    let cargos = home.parent().map(|root| root.join(".crates.toml"));
    if let Some(Ok(text)) = cargos.map(atomic_file::read_to_string)
        && text.lines().any(|l| l.starts_with("\"roj "))
    {
        return Copy::Cargos;
    }
    if place.file_name().is_none_or(|n| n != PROGRAM) {
        return Copy::Other;
    }
    receipts()
        .into_iter()
        .find(|r| folder_named_by(r).is_some_and(|f| f == home))
        .map_or(Copy::Other, |receipt| Copy::Installers { receipt })
}

/// Where the installer keeps its record. An agent's shell can set `XDG_CONFIG_HOME` where the
/// installer's shell had not, so both folders are looked in.
fn receipts() -> Vec<PathBuf> {
    let set = |name| {
        std::env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    let local = set("LOCALAPPDATA").filter(|_| cfg!(windows));
    let own = host::home().ok().map(|h| h.join(".config"));
    [local, set("XDG_CONFIG_HOME"), own]
        .into_iter()
        .flatten()
        .map(|dir| dir.join("roj").join("roj-receipt.json"))
        .collect()
}

/// The folder a record says the installer put the program in, with links resolved.
fn folder_named_by(receipt: &Path) -> Option<PathBuf> {
    let record: Value = serde_json::from_str(&atomic_file::read_to_string(receipt).ok()?).ok()?;
    let prefix = PathBuf::from(record["install_prefix"].as_str()?);
    // In these layouts the record names the folder above `bin`.
    let folder = match record["install_layout"].as_str() {
        Some("cargo-home" | "hierarchical") => prefix.join("bin"),
        _ => prefix,
    };
    atomic_file::canonicalize(folder).ok()
}

/// One upgrade of a copy at a time: a second one would write in the folder the first one tries
/// its download in.
fn lock(receipt: &Path) -> Result<File> {
    let path = receipt.with_file_name("roj-upgrade.lock");
    let file = atomic_file::open_lock_file(&path)?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => {
            Err(Error::new(Kind::State, "another roj upgrade is running")
                .next("wait for it to finish, then run roj upgrade"))
        }
        Err(TryLockError::Error(e)) => Err(Error::io(display(&path), &e)),
    }
}

/// The folder a new roj is downloaded, unpacked and tried in, removed however the run ends. One
/// that a killed run left is removed by the next.
struct Folder(PathBuf);

impl Folder {
    fn new(path: PathBuf) -> Result<Folder> {
        if atomic_file::there(&path)? {
            atomic_file::remove_dir_all(&path)?;
        }
        atomic_file::create_dir_all(&path)?;
        Ok(Folder(path))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = atomic_file::remove_dir_all(&self.0);
    }
}

fn curl(base: &str, url: &str) -> Command {
    let mut curl = Command::new("curl");
    // As in the install line. An address the person set may be a folder of their own.
    if base.starts_with("https://") {
        curl.args(["--proto", "=https", "--tlsv1.2"]);
    }
    curl.args([
        "-LsSf",
        "--globoff",
        "--connect-timeout",
        "30",
        "--url",
        url,
    ]);
    curl
}

fn download(release: &Release, base: &str, folder: &Path) -> Result<()> {
    let Release {
        version, archive, ..
    } = release;
    let url = format!("{base}/{REPOSITORY}/releases/download/v{version}/{archive}");
    let mut curl = curl(base, &url);
    curl.current_dir(folder).args(["-o", archive]);
    printed(
        curl,
        folder,
        DOWNLOAD,
        &format!("cannot download roj {version}"),
    )?;
    stop_point();
    let digest = Sha256::digest(atomic_file::read(folder.join(archive))?);
    let found = crate::skill::hex(&digest);
    if !found.eq_ignore_ascii_case(&release.sha256) {
        return Err(Error::new(
            Kind::Network,
            format!(
                "the download of roj {version} is not the released file: its SHA-256 is {found}, not {}",
                release.sha256
            ),
        )
        .next("roj upgrade"));
    }
    stop_point();
    Ok(())
}

fn unpack(release: &Release, folder: &Path) -> Result<PathBuf> {
    let mut tar = Command::new("tar");
    // The plain name, in its folder: Git Bash's tar reads the `C:` of a path as a computer.
    tar.current_dir(folder)
        .args(["-xf", &release.archive])
        .args(["--no-same-owner", "--strip-components", "1"]);
    let cannot = format!("cannot unpack {}", release.archive);
    printed(tar, folder, UNPACK, &cannot)?;
    let new = folder.join(PROGRAM);
    // Before the swap, or its rename could outlive a power cut that the program's bytes do not.
    atomic_file::flush(&new)?;
    stop_point();
    Ok(new)
}

/// Starts the new program, so one that this computer refuses never takes the old one's place.
fn try_out(release: &Release, new: &Path, folder: &Path) -> Result<()> {
    let mut trial = Command::new(new);
    trial.args(["--version", "--format", "agent"]);
    let cannot = format!("the new roj {} does not start", release.version);
    let out = printed(trial, folder, TRIAL, &cannot)?;
    let said = String::from_utf8_lossy(&out.stdout);
    let mut words = said.split_whitespace();
    if (words.next(), words.next()) == (Some("roj"), Some(&release.version)) {
        return Ok(());
    }
    Err(Error::new(
        Kind::Io,
        format!(
            "the new program does not say it is roj {}: {}",
            release.version,
            said.lines().next().unwrap_or("it says nothing")
        ),
    ))
}

/// Runs a command that must succeed; `cannot` opens the message when it does not.
fn printed(command: Command, keep: &Path, within: Duration, cannot: &str) -> Result<Output> {
    let program = command.get_program().to_string_lossy().into_owned();
    let kind = if program == "curl" {
        Kind::Network
    } else {
        Kind::Io
    };
    let out = match fetch::output_by(command, keep, Instant::now() + within) {
        Ok(Some(out)) => out,
        Ok(None) => {
            return Err(Error::new(kind, format!("{cannot}: it took too long")).next("roj upgrade"));
        }
        Err(e)
            if e.kind() == std::io::ErrorKind::NotFound && ["curl", "tar"].contains(&&*program) =>
        {
            return Err(
                Error::new(Kind::Io, format!("{cannot}: {program} is not on the path"))
                    .next(format!("install {program}, then run roj upgrade")),
            );
        }
        Err(e) => return Err(Error::io(cannot, &e)),
    };
    if out.status.success() {
        return Ok(out);
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let why = said
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map_or_else(|| out.status.to_string(), str::to_string);
    let err = Error::new(kind, format!("{cannot}: {why}"));
    Err(if kind == Kind::Network {
        err.next("roj upgrade")
    } else {
        err
    })
}

/// Puts the new program in the old one's place. Windows refuses to replace a program that runs
/// but lets it be renamed, so there the old one is set `aside` first; if the program is stopped
/// between the two renames, the old one is still there under that name.
fn swap(new: &Path, place: &Path, aside: Option<&Path>) -> Result<()> {
    let stays = |e: Error| {
        let message = format!("cannot put the new roj in place: {}", e.message);
        Error { message, ..e }
    };
    let Some(aside) = aside else {
        return atomic_file::rename(new, place).map_err(stays);
    };
    atomic_file::rename(place, aside).map_err(stays)?;
    stop_point();
    let Err(e) = atomic_file::rename(new, place) else {
        return Ok(());
    };
    match atomic_file::rename(aside, place) {
        Ok(()) => Err(stays(e)),
        Err(back) => Err(Error::new(
            Kind::Io,
            format!(
                "cannot put the new roj in place: {}; nor the old one back: {}",
                e.message, back.message
            ),
        )
        .next(format!("rename {} to {PROGRAM}", display(aside)))),
    }
}

/// A free name for the old program. It does not end in `.exe`, so no shell finds it as a command.
fn free_name(home: &Path, version: &str) -> PathBuf {
    let numbered = (2..).map(|n| format!("roj-{version}.{n}.old"));
    std::iter::once(format!("roj-{version}.old"))
        .chain(numbered)
        .map(|name| home.join(name))
        .find(|path| !path.exists())
        .unwrap_or_default()
}

/// Removes the programs earlier upgrades set aside. One that still runs stays until a later one.
fn remove_set_aside(home: &Path) {
    let Ok(entries) = atomic_file::read_dir(home) else {
        return;
    };
    for entry in entries.flatten().filter(|_| cfg!(windows)) {
        let name = entry.file_name();
        let version = name
            .to_str()
            .and_then(|n| n.strip_prefix("roj-")?.strip_suffix(".old"));
        if version.is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit())) {
            let _ = atomic_file::remove_file(entry.path());
        }
    }
}

/// Has the new program refresh the skill files. Without a limit: it changes the registry's files,
/// and it ends by itself.
fn set_up(program: &Path) -> std::result::Result<(), String> {
    let out = Command::new(program)
        .args(["setup", "--format", "agent"])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let why = said.lines().find_map(|l| l.strip_prefix("message: "));
    Err(why.map_or_else(|| out.status.to_string(), str::to_string))
}

/// Lets a test end the program at the n-th step of an upgrade, to see which roj is then in place.
/// Not in release builds.
#[cfg(debug_assertions)]
fn stop_point() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static STEPS: AtomicUsize = AtomicUsize::new(0);
    let step = STEPS.fetch_add(1, Ordering::SeqCst) + 1;
    let wanted = std::env::var("ROJ_TEST_ABORT_AT_UPGRADE_STEP").ok();
    if wanted.and_then(|v| v.parse().ok()) == Some(step) {
        std::process::abort();
    }
}

#[cfg(not(debug_assertions))]
fn stop_point() {}

impl UpgradeResult {
    fn said(&self) -> (String, String) {
        let UpgradeResult { from, newest, .. } = self;
        if !self.upgraded {
            let first = if from == newest {
                format!("roj {from} is the newest release")
            } else {
                format!("roj {from} is newer than the newest release, {newest}")
            };
            return (first, "nothing changed".into());
        }
        let files = match &self.setup_failed {
            None => "/roj skill files: refreshed".to_string(),
            Some(why) => format!("/roj skill files: not refreshed: {why}"),
        };
        (format!("roj {from} → {newest}"), files)
    }
}

impl Report for UpgradeResult {
    fn view(&self, v: &mut View) {
        let (first, second) = self.said();
        let mark = if self.setup_failed.is_some() {
            Mark::Attention
        } else {
            Mark::Ok
        };
        v.answer(mark, first).context(second);
        if let Some(next) = self.next() {
            v.next(next, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let (first, second) = self.said();
        vec![first, second]
    }

    fn next(&self) -> Option<String> {
        self.setup_failed.as_ref().map(|_| "roj setup".into())
    }

    fn exit(&self) -> u8 {
        u8::from(self.setup_failed.is_some())
    }
}
