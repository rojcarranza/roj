// Records the commit the program was built from, for `roj version`.
use std::path::Path;
use std::process::Command;

/// Where this crate sits in Roj's repository.
const IN_REPOSITORY: &str = "crates/roj/";
/// The file cargo adds to a package made from a Git checkout.
const PACKAGED: &str = ".cargo_vcs_info.json";

fn main() {
    let dir = std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default();
    let commit = commit_of(Path::new(&dir)).unwrap_or_else(|| "unknown".into());
    println!("cargo:rustc-env=ROJ_COMMIT={commit}");
    println!(
        "cargo:rustc-env=ROJ_TARGET={}",
        std::env::var("TARGET").unwrap_or_default()
    );
    println!("cargo:rerun-if-changed={}", watched(Path::new(&dir)));
}

/// The file cargo looks at to decide whether to run this again.
/// A missing one runs this at every build, so a checkout whose Git keeps no log of `HEAD` still
/// gets the right commit.
fn watched(dir: &Path) -> String {
    if dir.join(PACKAGED).exists() {
        return PACKAGED.into();
    }
    // `HEAD` itself only names the branch, so a commit or a reset leaves it as it was; Git adds a
    // line to its log each time. In a worktree `.git` is a file, so only Git knows where the log is.
    git(dir, &["rev-parse", "--git-path", "logs/HEAD"]).unwrap_or_else(|| "../../.git/HEAD".into())
}

/// The first seven characters of the commit the crate in `dir` comes from: the one cargo wrote
/// into the package, or the one checked out when `dir` is this crate in Roj's repository.
/// `None` when neither says, so another repository around `dir` never gives its own.
fn commit_of(dir: &Path) -> Option<String> {
    match std::fs::read_to_string(dir.join(PACKAGED)) {
        Ok(info) => return packaged_commit(&info),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return None,
    }
    // cargo adds this file to every package, also to one made outside Git, which has no commit.
    if dir.join("Cargo.toml.orig").exists() {
        return None;
    }
    // A copy of the source inside another repository is elsewhere in it, or not tracked by it.
    if git(dir, &["rev-parse", "--show-prefix"])? != IN_REPOSITORY {
        return None;
    }
    git(dir, &["ls-files", "--error-unmatch", "build.rs"])?;
    git(dir, &["rev-parse", "--short=7", "HEAD"])
}

/// The value of `"sha1"` in the file cargo writes: `{"git": {"sha1": "<commit>"}, ...}`.
fn packaged_commit(info: &str) -> Option<String> {
    let mut texts = info.split('"').skip_while(|text| *text != "sha1");
    let sha = texts.nth(2)?;
    (sha.len() >= 40 && sha.bytes().all(|b| b.is_ascii_hexdigit())).then(|| sha[..7].to_string())
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .args(args)
        .current_dir(dir)
        // A Git hook sets these for its own repository, which need not be the one around `dir`.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_PREFIX")
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    out.status.success().then(|| text.trim().to_string())
}
