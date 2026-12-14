//! The three-way merge of a skill folder (ADR-0007, ADR-0035). The base is the untouched copy of
//! the version the working copy was written from, "mine" is the working copy, and
//! "theirs" is the new upstream copy. Text is merged by the installed `git merge-file`.
//! Line endings are made equal before any comparison or merge, and a merged file keeps
//! the line endings of the user's copy. A conflict is reported and never written.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::skill::{files, normalize_newlines, rel};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

/// One file of a skill folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct File {
    pub data: Vec<u8>,
    pub exec: bool,
}

/// A skill folder's files by their path below it, with forward slashes.
pub(crate) type Tree = BTreeMap<String, File>;

pub(crate) fn read_tree(dir: &Path) -> Result<Tree> {
    let mut tree = Tree::new();
    for path in files(dir)? {
        let data = atomic_file::read(&path)?;
        let exec = is_exec(&path)?;
        tree.insert(rel(dir, &path), File { data, exec });
    }
    Ok(tree)
}

pub(crate) fn write_tree(tree: &Tree, dir: &Path) -> Result<()> {
    atomic_file::create_dir_all(dir)?;
    for (path, file) in tree {
        let target = dir.join(path);
        if let Some(parent) = target.parent() {
            atomic_file::create_dir_all(parent)?;
        }
        atomic_file::write(&target, &file.data)?;
        if file.exec {
            set_exec(&target)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn is_exec(path: &Path) -> Result<bool> {
    use std::os::unix::fs::PermissionsExt;
    Ok(atomic_file::metadata(path)?.permissions().mode() & 0o111 != 0)
}

/// Windows has no executable bit; every file reads as not executable.
// Same signature as the Unix version so callers need no cfg.
#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn is_exec(_path: &Path) -> Result<bool> {
    Ok(false)
}

#[cfg(unix)]
fn set_exec(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = atomic_file::metadata(path)?.permissions();
    perms.set_mode(perms.mode() | 0o111);
    atomic_file::set_permissions(path, perms)?;
    Ok(())
}

// Same signature as the Unix version so callers need no cfg.
#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps)]
fn set_exec(_path: &Path) -> Result<()> {
    Ok(())
}

/// Which side `roj update --resolve` keeps where both sides changed the same lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolve {
    Mine,
    Theirs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// The user's copy stands: upstream left the file alone or made the same change.
    KeepMine,
    /// Upstream's copy is taken: the user left the file alone.
    TakeTheirs,
    /// Both sides changed the file and the changes merged cleanly.
    Merged,
    /// Both sides changed the same lines and `--resolve` picked a side for them.
    Resolved,
    /// Both sides changed the same lines and no side was picked.
    Conflict,
}

/// Why both sides' changes to a file could not merge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clash {
    /// Text changed in the same place on both sides, in this many places.
    Text(usize),
    /// A file that is not text, changed on both sides.
    Binary,
    /// One side deleted the file and the other changed it.
    DeleteVsModify,
}

impl Clash {
    pub(crate) fn describe(self) -> String {
        match self {
            Clash::Text(1) => "both sides changed the same lines".into(),
            Clash::Text(n) => format!("both sides changed the same lines in {n} places"),
            Clash::Binary => "a file that is not text changed on both sides".into(),
            Clash::DeleteVsModify => "one side deleted the file and the other changed it".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FilePlan {
    pub path: String,
    pub action: Action,
    /// The file as it will be written; `None` when it is deleted or in conflict.
    pub result: Option<File>,
    pub clash: Option<Clash>,
}

/// Plans every path of the three folders, sorted by path. `scratch` is an empty folder
/// the merge may write its working files into.
pub(crate) fn merge(
    base: &Tree,
    mine: &Tree,
    theirs: &Tree,
    resolve: Option<Resolve>,
    scratch: &Path,
) -> Result<Vec<FilePlan>> {
    let paths: BTreeSet<&String> = base
        .keys()
        .chain(mine.keys())
        .chain(theirs.keys())
        .collect();
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        let sides = (base.get(path), mine.get(path), theirs.get(path));
        out.push(merge_file(path, sides, resolve, scratch)?);
    }
    Ok(out)
}

/// The folder a plan writes: every file that has a result.
pub(crate) fn result_tree(plans: &[FilePlan]) -> Tree {
    plans
        .iter()
        .filter_map(|p| p.result.clone().map(|f| (p.path.clone(), f)))
        .collect()
}

/// Paths whose file differs between two folders once line endings are made equal.
pub(crate) fn changed_paths(a: &Tree, b: &Tree) -> Vec<String> {
    let paths: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    paths
        .into_iter()
        .filter(|p| !same(a.get(*p), b.get(*p)))
        .cloned()
        .collect()
}

type Sides<'a> = (Option<&'a File>, Option<&'a File>, Option<&'a File>);

fn merge_file(
    path: &str,
    (base, mine, theirs): Sides,
    resolve: Option<Resolve>,
    scratch: &Path,
) -> Result<FilePlan> {
    let plan = |action, result, clash| FilePlan {
        path: path.to_string(),
        action,
        result,
        clash,
    };
    if same(mine, base) {
        let result = match (base, mine, theirs) {
            // A copy that differs from the base only in line endings keeps its own.
            (Some(b), Some(m), Some(t)) if m.data != b.data && is_text(&t.data) => Some(File {
                data: encode_like(&m.data, normalize_newlines(&t.data)),
                exec: t.exec,
            }),
            _ => theirs.cloned(),
        };
        return Ok(plan(Action::TakeTheirs, result, None));
    }
    if same(theirs, base) || same(mine, theirs) {
        return Ok(plan(Action::KeepMine, mine.cloned(), None));
    }
    let text = [base, mine, theirs]
        .into_iter()
        .flatten()
        .all(|f| is_text(&f.data));
    // The whitespace rule settles only what Git cannot: run before Git, it would drop a
    // trailing-space edit or an executable bit that merges cleanly beside the other side.
    let settle_whitespace = || {
        if !text {
            return None;
        }
        whitespace_only(base, mine, theirs).map(|side| match side {
            Resolve::Theirs => {
                let result = match (mine, theirs) {
                    (Some(m), Some(t)) => Some(File {
                        data: encode_like(&m.data, normalize_newlines(&t.data)),
                        exec: t.exec,
                    }),
                    _ => theirs.cloned(),
                };
                plan(Action::TakeTheirs, result, None)
            }
            Resolve::Mine => plan(Action::KeepMine, mine.cloned(), None),
        })
    };
    let (Some(m), Some(t)) = (mine, theirs) else {
        if let Some(settled) = settle_whitespace() {
            return Ok(settled);
        }
        return Ok(pick(path, mine, theirs, resolve, Clash::DeleteVsModify));
    };
    if !text {
        return Ok(pick(path, mine, theirs, resolve, Clash::Binary));
    }
    let empty = File {
        data: Vec::new(),
        exec: false,
    };
    let b = base.unwrap_or(&empty);
    let exec = if m.exec == b.exec { t.exec } else { m.exec };
    let (conflicts, merged) = merge_text(scratch, &b.data, &m.data, &t.data, None)?;
    if conflicts == 0 {
        let data = encode_like(&m.data, merged);
        return Ok(plan(Action::Merged, Some(File { data, exec }), None));
    }
    if let Some(settled) = settle_whitespace() {
        return Ok(settled);
    }
    let Some(side) = resolve else {
        return Ok(plan(Action::Conflict, None, Some(Clash::Text(conflicts))));
    };
    let (_, merged) = merge_text(scratch, &b.data, &m.data, &t.data, Some(side))?;
    let data = encode_like(&m.data, merged);
    Ok(plan(
        Action::Resolved,
        Some(File { data, exec }),
        Some(Clash::Text(conflicts)),
    ))
}

/// A whole-file conflict: the picked side's file as it is, or a conflict.
fn pick(
    path: &str,
    mine: Option<&File>,
    theirs: Option<&File>,
    resolve: Option<Resolve>,
    clash: Clash,
) -> FilePlan {
    let (action, result) = match resolve {
        None => (Action::Conflict, None),
        Some(Resolve::Mine) => (Action::Resolved, mine.cloned()),
        Some(Resolve::Theirs) => (Action::Resolved, theirs.cloned()),
    };
    FilePlan {
        path: path.to_string(),
        action,
        result,
        clash: Some(clash),
    }
}

/// Equal once line endings are made equal, with the same executable bit.
fn same(a: Option<&File>, b: Option<&File>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => {
            a.exec == b.exec
                && (a.data == b.data || normalize_newlines(&a.data) == normalize_newlines(&b.data))
        }
        _ => false,
    }
}

/// Git's own test for text: no NUL byte.
fn is_text(data: &[u8]) -> bool {
    !data.contains(&0)
}

/// Re-encodes LF text with the line endings of `reference`: CRLF when it has more CRLF
/// than lone LF line endings.
pub(crate) fn encode_like(reference: &[u8], lf: Vec<u8>) -> Vec<u8> {
    // The bytecount crate would count faster; a new crate is not worth it for line endings.
    #[allow(clippy::naive_bytecount)]
    let all = reference.iter().filter(|&&b| b == b'\n').count();
    let crlf = reference.windows(2).filter(|w| w == b"\r\n").count();
    if crlf > all - crlf {
        let mut out = Vec::with_capacity(lf.len() + lf.len() / 20);
        for &b in &lf {
            if b == b'\n' {
                out.push(b'\r');
            }
            out.push(b);
        }
        out
    } else {
        lf
    }
}

/// Settles a conflict where one side changed only line endings or trailing spaces and
/// tabs: the other side wins. Deleting a file is never a whitespace change.
fn whitespace_only(
    base: Option<&File>,
    mine: Option<&File>,
    theirs: Option<&File>,
) -> Option<Resolve> {
    let base = base.map_or(&[][..], |f| &f.data);
    if mine.is_some_and(|m| same_lines(base, &m.data)) {
        return Some(Resolve::Theirs);
    }
    if theirs.is_some_and(|t| same_lines(base, &t.data)) {
        return Some(Resolve::Mine);
    }
    None
}

/// The same lines once line endings are made equal and trailing spaces and tabs are
/// trimmed; indentation and line breaks still count.
fn same_lines(a: &[u8], b: &[u8]) -> bool {
    let (a, b) = (normalize_newlines(a), normalize_newlines(b));
    let trim = |l: &[u8]| -> Vec<u8> {
        let end = l
            .iter()
            .rposition(|&c| c != b' ' && c != b'\t')
            .map_or(0, |i| i + 1);
        l[..end].to_vec()
    };
    let la: Vec<_> = a.split(|&c| c == b'\n').map(trim).collect();
    let lb: Vec<_> = b.split(|&c| c == b'\n').map(trim).collect();
    la == lb
}

/// Runs `git merge-file` on the three texts with line endings made equal and returns the
/// number of conflicting places with the merged text. With `favour`, Git keeps that side's
/// lines in each conflicting place and reports none.
fn merge_text(
    scratch: &Path,
    base: &[u8],
    mine: &[u8],
    theirs: &[u8],
    favour: Option<Resolve>,
) -> Result<(usize, Vec<u8>)> {
    let dir = scratch.join("merge-file");
    atomic_file::create_dir_all(&dir)?;
    for (name, data) in [("mine", mine), ("base", base), ("theirs", theirs)] {
        atomic_file::write(dir.join(name), normalize_newlines(data))?;
    }
    let mut cmd = Command::new("git");
    cmd.current_dir(&dir);
    // The user's Git settings (conflict style, diff algorithm, line-ending conversion)
    // must not change the result, so no configuration file is read.
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    let null = if cfg!(windows) { "NUL" } else { "/dev/null" };
    cmd.env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", null)
        .env("GIT_CEILING_DIRECTORIES", scratch);
    cmd.args(["-c", "core.autocrlf=false", "merge-file", "-p"]);
    cmd.args(["-L", "mine", "-L", "base", "-L", "theirs"]);
    match favour {
        Some(Resolve::Mine) => {
            cmd.arg("--ours");
        }
        Some(Resolve::Theirs) => {
            cmd.arg("--theirs");
        }
        None => {}
    }
    cmd.args(["mine", "base", "theirs"]);
    let out = cmd.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            Error::new(Kind::Git, "git is not installed or not on the path")
                .next("install Git, then run the command again")
        } else {
            Error::io("git", &e)
        }
    })?;
    // Git exits with the number of conflicting places, at most 127, or above that on failure.
    match out.status.code().map(usize::try_from) {
        Some(Ok(n)) if n <= 127 => Ok((n, out.stdout)),
        _ => Err(Error::new(
            Kind::Git,
            format!(
                "git merge-file failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        )),
    }
}

#[cfg(test)]
mod tests {
    //! Intent: ROJ's update brief, "the old tool's merge cases pass as fixtures"; the cases
    //! and expected results are the old tool's merge plan tests (`internal/merge/plan_test.go`
    //! and the pre-resolve cases of `classify_test.go`), with Roj's names for the actions.
    //! Layer: unit, against the installed git, because the decision per file is the fact.
    use super::*;

    fn f(data: &str) -> File {
        File {
            data: data.as_bytes().to_vec(),
            exec: false,
        }
    }

    fn tree(files: &[(&str, &str)]) -> Tree {
        files.iter().map(|(p, d)| (p.to_string(), f(d))).collect()
    }

    const BASE5: &str = "a\nb\nc\nd\ne\n";

    fn run(base: &Tree, mine: &Tree, theirs: &Tree, resolve: Option<Resolve>) -> Vec<FilePlan> {
        let dir = tempfile::tempdir().unwrap();
        merge(base, mine, theirs, resolve, dir.path()).unwrap()
    }

    fn at<'a>(plans: &'a [FilePlan], path: &str) -> &'a FilePlan {
        plans
            .iter()
            .find(|p| p.path == path)
            .unwrap_or_else(|| panic!("no plan for {path} in {plans:?}"))
    }

    fn text(p: &FilePlan) -> String {
        String::from_utf8(p.result.as_ref().expect("a result").data.clone()).unwrap()
    }

    #[test]
    fn an_unedited_file_takes_upstream_including_new_and_deleted_files() {
        let plans = run(
            &tree(&[("SKILL.md", BASE5), ("gone.md", "x\n"), ("same.md", "s\n")]),
            &tree(&[("SKILL.md", BASE5), ("gone.md", "x\n"), ("same.md", "s\n")]),
            &tree(&[
                ("SKILL.md", "a\nB\nc\nd\ne\n"),
                ("new.md", "n\n"),
                ("same.md", "s\n"),
            ]),
            None,
        );
        let paths: Vec<_> = plans.iter().map(|p| p.path.as_str()).collect();
        assert_eq!(paths, ["SKILL.md", "gone.md", "new.md", "same.md"]);
        assert_eq!(at(&plans, "SKILL.md").action, Action::TakeTheirs);
        assert_eq!(text(at(&plans, "SKILL.md")), "a\nB\nc\nd\ne\n");
        assert_eq!(at(&plans, "gone.md").action, Action::TakeTheirs);
        assert_eq!(at(&plans, "gone.md").result, None);
        assert_eq!(text(at(&plans, "new.md")), "n\n");
        assert_eq!(text(at(&plans, "same.md")), "s\n");
    }

    #[test]
    fn a_file_upstream_left_alone_keeps_the_users_copy_and_deletions() {
        let plans = run(
            &tree(&[("SKILL.md", BASE5), ("gone.md", "x\n")]),
            &tree(&[("SKILL.md", "A\nb\nc\nd\ne\n"), ("local.md", "l\n")]),
            &tree(&[("SKILL.md", BASE5), ("gone.md", "x\n")]),
            None,
        );
        assert_eq!(at(&plans, "SKILL.md").action, Action::KeepMine);
        assert_eq!(text(at(&plans, "SKILL.md")), "A\nb\nc\nd\ne\n");
        assert_eq!(at(&plans, "gone.md").action, Action::KeepMine);
        assert_eq!(at(&plans, "gone.md").result, None);
        assert_eq!(text(at(&plans, "local.md")), "l\n");
    }

    #[test]
    fn a_deletion_against_an_unchanged_side_deletes() {
        let plans = run(
            &tree(&[("a.md", "a\n"), ("b.md", "b\n")]),
            &tree(&[("b.md", "b\n")]),
            &tree(&[("a.md", "a\n")]),
            None,
        );
        assert_eq!(at(&plans, "a.md").action, Action::KeepMine);
        assert_eq!(at(&plans, "a.md").result, None);
        assert_eq!(at(&plans, "b.md").action, Action::TakeTheirs);
        assert_eq!(at(&plans, "b.md").result, None);
    }

    #[test]
    fn the_same_change_on_both_sides_keeps_it() {
        let x = "a\nX\nc\nd\ne\n";
        let plans = run(
            &tree(&[("SKILL.md", BASE5)]),
            &tree(&[("SKILL.md", x)]),
            &tree(&[("SKILL.md", x)]),
            None,
        );
        assert_eq!(at(&plans, "SKILL.md").action, Action::KeepMine);
        assert_eq!(text(at(&plans, "SKILL.md")), x);
    }

    #[test]
    fn changes_to_different_lines_merge() {
        let plans = run(
            &tree(&[("SKILL.md", BASE5)]),
            &tree(&[("SKILL.md", "A\nb\nc\nd\ne\n")]),
            &tree(&[("SKILL.md", "a\nb\nc\nd\nE\n")]),
            None,
        );
        let p = at(&plans, "SKILL.md");
        assert_eq!((p.action, p.clash), (Action::Merged, None));
        assert_eq!(text(p), "A\nb\nc\nd\nE\n");
    }

    #[test]
    fn changes_to_the_same_line_conflict_and_write_nothing() {
        let plans = run(
            &tree(&[("SKILL.md", BASE5)]),
            &tree(&[("SKILL.md", "a\nb\nOURS\nd\ne\n")]),
            &tree(&[("SKILL.md", "a\nb\nTHEIRS\nd\ne\n")]),
            None,
        );
        let p = at(&plans, "SKILL.md");
        assert_eq!(
            (p.action, p.clash),
            (Action::Conflict, Some(Clash::Text(1)))
        );
        assert_eq!(p.result, None);
    }

    #[test]
    fn a_conflict_below_upstream_insertions_is_still_one_conflict() {
        let plans = run(
            &tree(&[("SKILL.md", "1\n2\n3\n4\n5\n6\n7\n8\n")]),
            &tree(&[("SKILL.md", "1\n2\n3\n4\n5\n6\nO7\n8\n")]),
            &tree(&[("SKILL.md", "1\nt1\nt2\nt3\n2\n3\n4\n5\n6\nT7\n8\n")]),
            None,
        );
        let p = at(&plans, "SKILL.md");
        assert_eq!(
            (p.action, p.clash),
            (Action::Conflict, Some(Clash::Text(1)))
        );
    }

    #[test]
    fn a_binary_file_changed_on_both_sides_conflicts() {
        let bin = |s: &str| File {
            data: [&[0u8][..], s.as_bytes()].concat(),
            exec: false,
        };
        let one = |s| Tree::from([("img.bin".to_string(), bin(s))]);
        let plans = run(&one("base"), &one("ours"), &one("theirs"), None);
        let p = at(&plans, "img.bin");
        assert_eq!(
            (p.action, p.clash, &p.result),
            (Action::Conflict, Some(Clash::Binary), &None)
        );
    }

    #[test]
    fn a_deletion_against_a_change_conflicts_both_ways() {
        let plans = run(
            &tree(&[("a.md", "a\n"), ("b.md", "b\n")]),
            &tree(&[("b.md", "B ours\n")]),
            &tree(&[("a.md", "A theirs\n")]),
            None,
        );
        for path in ["a.md", "b.md"] {
            let p = at(&plans, path);
            assert_eq!(
                (p.action, p.clash),
                (Action::Conflict, Some(Clash::DeleteVsModify)),
                "{path}"
            );
        }
    }

    #[test]
    fn the_same_new_file_with_different_text_conflicts() {
        let plans = run(
            &tree(&[]),
            &tree(&[("new.md", "ours\n")]),
            &tree(&[("new.md", "theirs\n")]),
            None,
        );
        let p = at(&plans, "new.md");
        assert_eq!(
            (p.action, p.clash),
            (Action::Conflict, Some(Clash::Text(1)))
        );
    }

    #[test]
    fn a_crlf_copy_merges_and_keeps_crlf() {
        let plans = run(
            &tree(&[("SKILL.md", BASE5)]),
            &tree(&[("SKILL.md", "A\r\nb\r\nc\r\nd\r\ne\r\n")]),
            &tree(&[("SKILL.md", "a\nb\nc\nd\nE\n")]),
            None,
        );
        let p = at(&plans, "SKILL.md");
        assert_eq!(p.action, Action::Merged);
        assert_eq!(text(p), "A\r\nb\r\nc\r\nd\r\nE\r\n");
    }

    #[test]
    fn lines_that_look_like_conflict_markers_merge_as_text() {
        let base = "a\n<<<<<<< x\nb\n=======\nc\n>>>>>>> y\nd\n|||||||\ne\nf\n";
        let plans = run(
            &tree(&[("SKILL.md", base)]),
            &tree(&[(
                "SKILL.md",
                "A\n<<<<<<< x\nb\n=======\nc\n>>>>>>> y\nd\n|||||||\ne\nf\n",
            )]),
            &tree(&[(
                "SKILL.md",
                "a\n<<<<<<< x\nb\n=======\nc\n>>>>>>> y\nd\n|||||||\ne\nF\n",
            )]),
            None,
        );
        let p = at(&plans, "SKILL.md");
        assert_eq!(p.action, Action::Merged);
        assert_eq!(
            text(p),
            "A\n<<<<<<< x\nb\n=======\nc\n>>>>>>> y\nd\n|||||||\ne\nF\n"
        );
    }

    #[test]
    fn a_marker_like_base_line_in_a_conflict_is_still_a_conflict() {
        let plans = run(
            &tree(&[("SKILL.md", "a\n=======\nc\n")]),
            &tree(&[("SKILL.md", "a\nO\nc\n")]),
            &tree(&[("SKILL.md", "a\nT\nc\n")]),
            None,
        );
        let p = at(&plans, "SKILL.md");
        assert_eq!(
            (p.action, p.clash),
            (Action::Conflict, Some(Clash::Text(1)))
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_executable_bit_the_user_set_survives() {
        let base = tree(&[("run.sh", "echo\n")]);
        let mut mine = base.clone();
        mine.get_mut("run.sh").unwrap().exec = true;
        let p = run(&base, &mine, &base, None).remove(0);
        assert_eq!(p.action, Action::KeepMine);
        assert_eq!(
            p.result,
            Some(File {
                data: b"echo\n".to_vec(),
                exec: true
            })
        );
    }

    #[test]
    fn a_whitespace_only_side_gives_way_to_the_other_side() {
        let base = "a b\nc\n";
        let cases = [
            (
                "mine changed only line endings",
                "a b\r\nc\r\n",
                "X\n",
                Action::TakeTheirs,
                "X\r\n",
            ),
            (
                "theirs added only trailing spaces",
                "Y\n",
                "a b \t\nc  \n",
                Action::KeepMine,
                "Y\n",
            ),
        ];
        for (name, mine, theirs, action, want) in cases {
            let plans = run(
                &tree(&[("f.md", base)]),
                &tree(&[("f.md", mine)]),
                &tree(&[("f.md", theirs)]),
                None,
            );
            let p = at(&plans, "f.md");
            assert_eq!((p.action, text(p).as_str()), (action, want), "{name}");
        }
        let both = run(
            &tree(&[("f.md", base)]),
            &tree(&[("f.md", "Y\n")]),
            &tree(&[("f.md", "X\n")]),
            None,
        );
        assert_eq!(at(&both, "f.md").action, Action::Conflict);
    }

    #[test]
    fn a_trailing_space_edit_merges_beside_an_upstream_change() {
        // Source: ROJ's update brief, "an edited skill survives an update"; the old tool
        // gives way to a whitespace-only side only after Git reports a conflict.
        let hard_break = "a  \nb\nc\nd\ne\n";
        let plans = run(
            &tree(&[("SKILL.md", BASE5)]),
            &tree(&[("SKILL.md", hard_break)]),
            &tree(&[("SKILL.md", "a\nb\nc\nd\nE\n")]),
            None,
        );
        let p = at(&plans, "SKILL.md");
        assert_eq!(
            (p.action, text(p).as_str()),
            (Action::Merged, "a  \nb\nc\nd\nE\n")
        );
    }

    #[test]
    fn an_executable_bit_change_on_either_side_merges_beside_a_text_edit() {
        // Source: ROJ's update brief, "an edited skill survives an update", for both sides.
        let script = |data: &str, exec| {
            Tree::from([(
                "run.sh".to_string(),
                File {
                    data: data.as_bytes().to_vec(),
                    exec,
                },
            )])
        };
        let base = script("echo a\necho b\n", false);
        let edited = script("echo A\necho b\n", false);
        let upstream_chmod = run(&base, &edited, &script("echo a\necho b\n", true), None);
        assert_eq!(
            (upstream_chmod[0].action, upstream_chmod[0].result.clone()),
            (
                Action::Merged,
                Some(File {
                    data: b"echo A\necho b\n".to_vec(),
                    exec: true
                })
            ),
            "upstream made the edited script executable"
        );
        let user_chmod = run(
            &base,
            &script("echo a\necho b\n", true),
            &script("echo a\necho B\n", false),
            None,
        );
        assert_eq!(
            (user_chmod[0].action, user_chmod[0].result.clone()),
            (
                Action::Merged,
                Some(File {
                    data: b"echo a\necho B\n".to_vec(),
                    exec: true
                })
            ),
            "the user made the script executable"
        );
    }

    #[test]
    fn deleting_a_file_is_not_a_whitespace_change() {
        let plans = run(
            &tree(&[("f.md", "\n")]),
            &tree(&[]),
            &tree(&[("f.md", "X\n")]),
            None,
        );
        assert_eq!(at(&plans, "f.md").action, Action::Conflict);
    }

    #[test]
    fn indentation_and_line_breaks_are_real_changes() {
        let base = "def f():\n    return 1\n\nend\n";
        for (name, mine) in [
            ("indent", "def f():\n  return 1\n\nend\n"),
            ("join", "def f(): return 1\n\nend\n"),
            ("split", "def f():\n    return\n    1\n\nend\n"),
            ("blank insert", "def f():\n\n    return 1\n\nend\n"),
        ] {
            let plans = run(
                &tree(&[("f.py", base)]),
                &tree(&[("f.py", mine)]),
                &tree(&[("f.py", "X\n")]),
                None,
            );
            assert_eq!(at(&plans, "f.py").action, Action::Conflict, "{name}");
        }
    }

    #[test]
    fn resolve_keeps_the_picked_side_only_where_both_changed_the_same_lines() {
        // Source: the tech spec's `roj update --resolve mine|theirs`.
        let base = tree(&[("SKILL.md", "top\na\nb\nc\nbottom\n"), ("gone.md", "g\n")]);
        let mine = tree(&[("SKILL.md", "TOP\na\nMINE\nc\nbottom\n")]);
        let theirs = tree(&[
            ("SKILL.md", "top\na\nTHEIRS\nc\nBOTTOM\n"),
            ("gone.md", "G\n"),
        ]);
        let picked = |side| {
            let plans = run(&base, &mine, &theirs, Some(side));
            (
                text(at(&plans, "SKILL.md")),
                at(&plans, "gone.md").result.clone(),
            )
        };
        let (text_mine, gone_mine) = picked(Resolve::Mine);
        assert_eq!(text_mine, "TOP\na\nMINE\nc\nBOTTOM\n");
        assert_eq!(gone_mine, None);
        let (text_theirs, gone_theirs) = picked(Resolve::Theirs);
        assert_eq!(text_theirs, "TOP\na\nTHEIRS\nc\nBOTTOM\n");
        assert_eq!(gone_theirs, Some(f("G\n")));
    }

    #[test]
    fn a_line_ending_only_copy_takes_upstream_in_its_own_line_endings() {
        // Source: ROJ's update brief, "line endings are made equal before a merge".
        let plans = run(
            &tree(&[("SKILL.md", BASE5)]),
            &tree(&[("SKILL.md", "a\r\nb\r\nc\r\nd\r\ne\r\n")]),
            &tree(&[("SKILL.md", "a\nB\nc\nd\ne\n")]),
            None,
        );
        let p = at(&plans, "SKILL.md");
        assert_eq!(
            (p.action, text(p).as_str()),
            (Action::TakeTheirs, "a\r\nB\r\nc\r\nd\r\ne\r\n")
        );
    }

    #[test]
    fn a_merge_never_writes_a_conflict_marker() {
        let markers = ["<<<<<<<", "|||||||", "=======", ">>>>>>>"];
        let cases = [
            (BASE5, "a\nb\nOURS\nd\ne\n", "a\nb\nTHEIRS\nd\ne\n"),
            (BASE5, "A\nb\nc\nd\ne\n", "a\nb\nc\nd\nE\n"),
            ("", "ours\n", "theirs\n"),
        ];
        for (base, mine, theirs) in cases {
            for resolve in [None, Some(Resolve::Mine), Some(Resolve::Theirs)] {
                let plans = run(
                    &tree(&[("f.md", base)]),
                    &tree(&[("f.md", mine)]),
                    &tree(&[("f.md", theirs)]),
                    resolve,
                );
                if let Some(file) = &plans[0].result {
                    let s = String::from_utf8_lossy(&file.data);
                    assert!(
                        !s.lines().any(|l| markers.iter().any(|m| l.starts_with(m))),
                        "{s:?}"
                    );
                }
            }
        }
    }
}
