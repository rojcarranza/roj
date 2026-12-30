//! Intent: issue #269, `roj upgrade` puts the newest released roj in place of the installed one,
//! changes nothing when there is none, and leaves a roj that runs whatever goes wrong (ADR-0055).
//! Layer: end to end with the real program, curl and tar, on a folder laid out as GitHub lays out
//! a release and a home as the installer leaves it, because what counts is which program is in
//! place and whether it starts.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::support::*;
use assert_cmd::Command;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command as Std, Stdio};

const NEWER: &str = "9.9.9";
const PROGRAM: &str = if cfg!(windows) { "roj.exe" } else { "roj" };
const STOP: &str = "ROJ_TEST_ABORT_AT_UPGRADE_STEP";
const FAIL: &str = "ROJ_TEST_FAIL_FILE_STEP";

/// What the program in a release's archive is.
enum Inside {
    Newer,
    /// A file no system can start.
    Broken,
    /// The newer one, in an archive that was put out cut short.
    CutShort,
}

/// A computer where the install line put roj, and the folder its releases are read from.
struct Computer {
    h: Home,
    old: String,
    target: String,
}

impl Computer {
    fn new() -> Computer {
        let h = Home::new();
        let version = ok_json(h.roj().arg("version"));
        let c = Computer {
            old: version["version"].as_str().unwrap().into(),
            target: version["target"].as_str().unwrap().into(),
            h,
        };
        std::fs::create_dir_all(c.bin()).unwrap();
        std::fs::create_dir_all(c.h.data()).unwrap();
        c.put_the_old_one();
        c.receipt(&c.bin(), "flat");
        c
    }

    /// The same with a newer release out.
    fn with_release(inside: &Inside) -> Computer {
        let c = Computer::new();
        c.release(NEWER, inside);
        c
    }

    fn bin(&self) -> PathBuf {
        self.h.dir.path().join(".local/bin")
    }

    fn program(&self) -> PathBuf {
        self.bin().join(PROGRAM)
    }

    /// Puts the program under test in place. On Unix never by writing it from this process: a
    /// program that another test's thread starts at that moment takes the open file along, and
    /// Linux refuses to start a file that is open to write.
    fn put_the_old_one(&self) {
        let (from, to) = (assert_cmd::cargo::cargo_bin("roj"), self.program());
        let _ = std::fs::remove_file(&to);
        if std::fs::hard_link(&from, &to).is_ok() {
            return;
        }
        if cfg!(unix) {
            assert!(Std::new("cp").args([from, to]).status().unwrap().success());
        } else {
            std::fs::copy(from, to).unwrap();
        }
    }

    fn receipt_folder(&self) -> PathBuf {
        let home = self.h.dir.path();
        if cfg!(windows) {
            home.join("AppData/Local/roj")
        } else {
            home.join(".config/roj")
        }
    }

    /// The record the installer of release 0.2.0 writes, less what nothing reads.
    fn receipt(&self, prefix: &Path, layout: &str) {
        let record = json!({
            "install_prefix": prefix,
            "install_layout": layout,
            "binaries": [PROGRAM],
            "source": {"release_type": "github", "owner": "rojcarranza", "name": "roj", "app_name": "roj"},
            "version": self.old,
        });
        write(
            &self.receipt_folder(),
            "roj-receipt.json",
            &record.to_string(),
        );
    }

    fn releases(&self) -> PathBuf {
        self.h.dir.path().join("web/rojcarranza/roj/releases")
    }

    fn archive(&self) -> PathBuf {
        let kind = if cfg!(windows) { "gz" } else { "xz" };
        self.releases()
            .join(format!("download/v{NEWER}"))
            .join(format!("roj-{}.tar.{kind}", self.target))
    }

    /// Puts a release out: its archive, laid out as `dist` does, and its manifest.
    fn release(&self, version: &str, inside: &Inside) {
        let archive = self.archive();
        let folder = archive.parent().unwrap();
        let top = format!("roj-{}", self.target);
        write(folder, &format!("{top}/README.md"), "# roj\n");
        let program = folder.join(&top).join(PROGRAM);
        match inside {
            Inside::Newer | Inside::CutShort => {
                std::fs::copy(newer_roj(), &program).unwrap();
            }
            Inside::Broken => {
                std::fs::copy(newer_roj(), &program).unwrap();
                std::fs::write(&program, "no program\n").unwrap();
            }
        }
        let name = archive.file_name().unwrap().to_str().unwrap();
        // Not compressed when cut short: with `xz` between them, `xz` and `tar` would both say
        // what is wrong, in no fixed order.
        let how = match inside {
            Inside::CutShort => "-cf",
            _ if cfg!(windows) => "-czf",
            _ => "-cJf",
        };
        let made = Std::new("tar")
            .current_dir(folder)
            .args([how, name, &top])
            .status()
            .unwrap();
        assert!(made.success());
        if matches!(inside, Inside::CutShort) {
            let whole = std::fs::read(&archive).unwrap();
            std::fs::write(&archive, &whole[..whole.len() / 2]).unwrap();
        }
        let sha256 = format!("{:x}", Sha256::digest(std::fs::read(&archive).unwrap()));
        self.manifest(version, |m| {
            m["artifacts"][name] = json!({
                "name": name,
                "kind": "executable-zip",
                "target_triples": [self.target],
                "checksums": {"sha256": sha256},
            });
        });
    }

    /// The manifest of release 0.2.0 with this version, without its file for this system.
    fn manifest(&self, version: &str, change: impl FnOnce(&mut Value)) {
        let real = include_str!("../../../../fixtures/upgrade/dist-manifest.json");
        let mut manifest: Value = serde_json::from_str(real).unwrap();
        manifest["releases"][0]["app_version"] = json!(version);
        manifest["artifacts"]
            .as_object_mut()
            .unwrap()
            .retain(|_, a| a["target_triples"][0] != self.target.as_str());
        change(&mut manifest);
        let latest = self.releases().join("latest/download");
        write(&latest, "dist-manifest.json", &manifest.to_string());
    }

    /// The program at `path`, started as a person on this computer starts it.
    fn started(&self, path: &Path) -> Std {
        let mut cmd = self.h.at_home(Std::new(path));
        cmd.env("LOCALAPPDATA", self.h.dir.path().join("AppData/Local"))
            .env(
                "ROJ_INSTALLER_GITHUB_BASE_URL",
                file_url(&self.h.dir.path().join("web")),
            )
            .env("ROJ_TEST_REAL_ROJ", assert_cmd::cargo::cargo_bin("roj"));
        cmd
    }

    fn upgrade(&self) -> Command {
        let mut cmd = Command::from_std(self.started(&self.program()));
        cmd.arg("upgrade");
        cmd
    }

    /// The version the program at `path` gives, or none when it is not there or does not start.
    fn version_at(&self, path: &Path) -> Option<String> {
        let out = self
            .started(path)
            .args(["--version", "--format", "agent"])
            .output()
            .ok()?;
        let said = String::from_utf8(out.stdout).ok()?;
        Some(said.split_whitespace().nth(1)?.to_string())
    }

    fn installed(&self) -> Option<String> {
        self.version_at(&self.program())
    }

    /// The file names beside the program.
    fn beside(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.bin())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .filter(|n| n != PROGRAM)
            .collect();
        names.sort();
        names
    }
}

/// Source: issue #269, "One command looks up the newest release and upgrades the installed roj to
/// it" and "The skill files roj wrote are refreshed, and removed starter skills stay removed".
#[test]
fn the_newest_release_takes_the_old_program_s_place_and_the_skill_files_are_refreshed() {
    let c = Computer::with_release(&Inside::Newer);
    let claude = c.h.dir.path().join(".claude");
    std::fs::create_dir_all(&claude).unwrap();
    ok_json(Command::from_std(c.started(&c.program())).arg("setup"));
    let skill = claude.join("skills/roj/SKILL.md");
    let older = std::fs::read_to_string(&skill).unwrap() + "\nA line of an older roj.\n";
    std::fs::write(&skill, older).unwrap();
    let registry = snapshot(&c.h.config());
    if cfg!(windows) {
        write(&c.bin(), "roj-0.1.0.old", "set aside by an earlier upgrade");
    }

    let done = ok_json(&mut c.upgrade());

    assert_eq!(
        (&done["from"], &done["newest"], &done["upgraded"]),
        (&json!(c.old), &json!(NEWER), &json!(true))
    );
    assert_eq!(done["setup_failed"], Value::Null);
    assert_eq!(c.installed().as_deref(), Some(NEWER));
    let now = std::fs::read_to_string(&skill).unwrap();
    assert!(!now.contains("older roj"), "{now}");
    assert_eq!(snapshot(&c.h.config()), registry);
    let left = if cfg!(windows) {
        vec![format!("roj-{}.old", c.old)]
    } else {
        vec![]
    };
    assert_eq!(c.beside(), left);
}

/// Source: ADR-0055, "written to disk before the swap": a rename that a power cut keeps, of a
/// program whose bytes it does not, would leave no roj that runs.
#[test]
fn the_new_program_is_on_disk_before_it_takes_the_old_one_s_place() {
    let c = Computer::with_release(&Inside::Newer);
    let log = c.h.dir.path().join("steps.log");
    ok_json(c.upgrade().env("ROJ_TEST_FILE_STEPS", &log));
    let steps = std::fs::read_to_string(log).unwrap();
    let new = Path::new(".roj-upgrade").join(PROGRAM);
    let at = |step: &str| {
        steps.lines().position(|l| {
            let mut parts = l.split('\t');
            parts.next() == Some(step) && Path::new(parts.next().unwrap()).ends_with(&new)
        })
    };
    let (synced, renamed) = (at("sync"), at("rename"));
    assert!(synced.is_some() && synced < renamed, "{steps}");
}

/// Source: the tech spec, "A command that fetches from the network says so while it waits", for
/// both of an upgrade's fetches.
#[cfg(unix)]
#[test]
fn a_terminal_shows_the_look_up_and_the_download_while_they_run() {
    use super::fetch_progress::{last_row, plain, run_on_terminal};
    let c = Computer::with_release(&Inside::Newer);
    let ran = run_on_terminal(plain(c.started(&c.program())), "text", &["upgrade"]);
    for line in [
        "Fetching roj's release manifest  1 of 1 \u{2026}",
        "Fetching roj 9.9.9  2 of 2 \u{2026}",
    ] {
        assert!(ran.err.contains(line), "{line}: {:?}", ran.err);
    }
    assert_eq!(last_row(&ran.err), "");
    assert!(ran.out.contains("9.9.9"), "{}", ran.out);
}

/// Source: issue #269, "When roj is already the newest, nothing changes". A release older than
/// the program, as before a new one is out, is no reason to go back.
#[test]
fn nothing_changes_when_no_newer_release_is_out() {
    let c = Computer::new();
    let own = c.old.clone();
    for (newest, said) in [
        (own.as_str(), format!("roj {own} is the newest release")),
        (
            "0.0.9",
            format!("roj {own} is newer than the newest release, 0.0.9"),
        ),
    ] {
        c.manifest(newest, |_| {});
        let before = snapshot(c.h.dir.path());
        let out = c.upgrade().args(["--format", "agent"]).output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{newest}");
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            format!("{said}\nnothing changed\n")
        );
        assert_unchanged(&before, &snapshot(c.h.dir.path()));
    }
}

type BreakIt = fn(&Computer, &mut Command);

/// Each way an upgrade fails: what is in the release, what else is broken, and why it says it
/// failed.
const FAILURES: [(&str, Inside, BreakIt, &str); 11] = [
    (
        "no network",
        Inside::Newer,
        // Nothing listens on port 9 of this computer.
        |_, cmd| {
            cmd.env("ROJ_INSTALLER_GITHUB_BASE_URL", "http://127.0.0.1:9");
        },
        "cannot look up the newest roj: curl: (7)",
    ),
    (
        "an answer that is no manifest",
        Inside::Newer,
        |c, _| {
            let latest = c.releases().join("latest/download");
            write(&latest, "dist-manifest.json", "<html>Sign in</html>");
        },
        "dist-manifest.json is not JSON",
    ),
    (
        "no file for this system",
        Inside::Newer,
        |c, _| c.manifest(NEWER, |_| {}),
        "roj 9.9.9 has no file for this system",
    ),
    (
        "the archive is missing",
        Inside::Newer,
        |c, _| std::fs::remove_file(c.archive()).unwrap(),
        "cannot download roj 9.9.9: curl: (37)",
    ),
    (
        "the archive is cut short",
        Inside::Newer,
        |c, _| {
            let whole = std::fs::read(c.archive()).unwrap();
            std::fs::write(c.archive(), &whole[..whole.len() / 2]).unwrap();
        },
        "the download of roj 9.9.9 is not the released file",
    ),
    (
        "the archive is whole, but not the released one",
        Inside::Newer,
        |c, _| {
            let released = c.releases().join("latest/download/dist-manifest.json");
            let manifest = std::fs::read(&released).unwrap();
            c.release(NEWER, &Inside::Broken);
            std::fs::write(released, manifest).unwrap();
        },
        "the download of roj 9.9.9 is not the released file",
    ),
    (
        "the archive was put out cut short",
        Inside::CutShort,
        |_, _| {},
        // The first line of what tar says; its last one only says that it stops.
        if cfg!(target_os = "linux") {
            "tar: Unexpected EOF in archive"
        } else {
            "Truncated"
        },
    ),
    (
        "the new program does not start",
        Inside::Broken,
        |_, _| {},
        "the new roj 9.9.9 does not start",
    ),
    (
        "the new program is another version",
        Inside::Newer,
        |c, _| {
            c.release("9.9.8", &Inside::Newer);
            // The archive is in the folder of 9.9.9, as its program is.
            let to = c.releases().join("download/v9.9.8");
            std::fs::rename(c.archive().parent().unwrap(), to).unwrap();
        },
        "the new program does not say it is roj 9.9.8: roj 9.9.9",
    ),
    (
        "the first rename of the swap fails",
        Inside::Newer,
        |_, cmd| {
            cmd.env(FAIL, "rename:roj@1");
        },
        "cannot put the new roj in place",
    ),
    (
        "the last rename of the swap fails",
        Inside::Newer,
        |_, cmd| {
            let last = if cfg!(windows) { 2 } else { 1 };
            cmd.env(FAIL, format!("rename:roj@{last}"));
        },
        "cannot put the new roj in place",
    ),
];

/// Source: issue #269, "A failed or interrupted upgrade leaves a roj that runs", for each way an
/// upgrade fails before the swap and for a swap that fails.
#[test]
fn an_upgrade_that_fails_leaves_the_old_program_in_place() {
    for (case, inside, break_it, why) in FAILURES {
        let c = Computer::with_release(&inside);
        let mut cmd = c.upgrade();
        break_it(&c, &mut cmd);
        let (code, said) = fails(&mut cmd);
        let message = said["error"]["message"].as_str().unwrap();
        assert!(message.contains(why), "{case}: {message}");
        assert_ne!(code, 0, "{case}");
        assert_eq!(c.installed().as_ref(), Some(&c.old), "{case}");
        assert_eq!(c.beside(), Vec::<String>::new(), "{case}");
    }
}

/// Source: the rule of ADR-0055, checked at every step the program has: until the swap is done
/// the old roj is in its place and runs; after it, the new one does. Windows needs two renames,
/// and between them the old one runs under the name it was set aside as. The next upgrade then
/// works, whatever the killed one left.
#[test]
fn a_kill_at_any_step_leaves_the_old_program_until_the_swap_and_the_new_one_after_it() {
    // Leftovers removed, folder made, downloaded, checksum right, unpacked, tried.
    let before_the_swap = 6;
    let aside = usize::from(cfg!(windows));
    let c = Computer::with_release(&Inside::Newer);
    for step in 1..=before_the_swap + aside + 1 {
        c.put_the_old_one();
        let killed = c.upgrade().env(STOP, step.to_string()).output().unwrap();
        assert!(!killed.status.success(), "step {step} was not reached");
        let place = if step <= before_the_swap || step > before_the_swap + aside {
            c.program()
        } else {
            c.bin().join(format!("roj-{}.old", c.old))
        };
        let expected = if step <= before_the_swap + aside {
            &c.old
        } else {
            NEWER
        };
        assert_eq!(
            c.version_at(&place).as_deref(),
            Some(expected),
            "step {step}"
        );
    }
}

/// Source: the same rule for a new program that this computer cannot start: at no step is it in
/// the old one's place.
#[test]
fn a_kill_at_any_step_never_leaves_a_program_that_does_not_start() {
    let c = Computer::with_release(&Inside::Broken);
    // Without the last step before the swap, which only a program that starts gets to.
    for step in 1..=5 {
        let killed = c.upgrade().env(STOP, step.to_string()).output().unwrap();
        assert_eq!(killed.stdout, b"", "step {step} was not reached");
        assert_eq!(killed.stderr, b"", "step {step} was not reached");
        assert_eq!(c.installed().as_ref(), Some(&c.old), "step {step}");
    }
    let (_, said) = fails(c.upgrade().env(STOP, "6"));
    let message = said["error"]["message"].as_str().unwrap();
    assert!(message.contains("does not start"), "{message}");
    assert_eq!(c.installed().as_ref(), Some(&c.old));
}

/// Source: issue #269, "A copy that cargo or something else installed is left alone, with the line
/// that updates it".
#[test]
fn a_copy_the_installer_did_not_make_gets_its_own_line_and_stays() {
    type Made = fn(&Computer);
    let install = include_str!("../../../../docs/install.md")
        .lines()
        .find(|l| l.contains("roj-installer.sh | sh"))
        .unwrap();
    let cargo = "cargo install roj && roj setup";
    let cases: [(&str, Made, &str); 4] = [
        (
            "no record",
            |c| std::fs::remove_dir_all(c.receipt_folder()).unwrap(),
            install,
        ),
        (
            "a record of another folder",
            |c| {
                let other = c.h.dir.path().join("other");
                std::fs::create_dir_all(&other).unwrap();
                c.receipt(&other, "flat");
            },
            install,
        ),
        (
            "cargo's own list names it",
            |c| {
                let list = "[v1]\n\"roj 0.2.0 (registry+https://github.com/rust-lang/crates.io-index)\" = [\"roj\"]\n";
                write(c.bin().parent().unwrap(), ".crates.toml", list);
            },
            cargo,
        ),
        (
            "cargo's own list names only other programs",
            |c| {
                let list = "[v1]\n\"rojo 7.4.4 (registry+https://github.com/rust-lang/crates.io-index)\" = [\"rojo\"]\n";
                write(c.bin().parent().unwrap(), ".crates.toml", list);
                std::fs::remove_dir_all(c.receipt_folder()).unwrap();
            },
            install,
        ),
    ];
    for (case, made, line) in cases {
        let c = Computer::with_release(&Inside::Newer);
        made(&c);
        let before = snapshot(c.h.dir.path());
        let (code, said) = fails(&mut c.upgrade());
        assert_eq!(code, 3, "{case}");
        assert_eq!(said["error"]["next"], line, "{case}");
        // Broken over two lines, a shell would run half of it.
        let shown = c.upgrade().args(["--format", "text"]).output().unwrap();
        let shown = String::from_utf8(shown.stderr).unwrap();
        assert_eq!(shown.lines().last(), Some(&*format!("hint: {line}")));
        assert_unchanged(&before, &snapshot(c.h.dir.path()));
    }
}

/// Source: the installer's own layouts: with cargo's folder as the place to install, its record
/// names the folder above `bin`.
#[test]
fn a_record_that_names_the_folder_above_bin_is_the_installers_too() {
    let c = Computer::with_release(&Inside::Newer);
    c.receipt(c.bin().parent().unwrap(), "cargo-home");
    ok_json(&mut c.upgrade());
    assert_eq!(c.installed().as_deref(), Some(NEWER));
}

/// Source: issue #269's failed upgrade, after the swap: the new roj stays, and the person is told
/// what is left to do.
#[test]
fn a_setup_that_fails_after_the_swap_keeps_the_new_program_and_says_so() {
    let c = Computer::with_release(&Inside::Newer);
    let own = c.h.dir.path().join(".claude/skills/roj");
    write(&own, "SKILL.md", "a skill of the person's own\n");
    let out = c.upgrade().output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    let said = json(&out.stdout);
    let why = said["setup_failed"].as_str().unwrap();
    assert!(why.contains("SKILL.md"), "{why}");
    assert_eq!(said["next"], "roj setup");
    assert_eq!(c.installed().as_deref(), Some(NEWER));
}

/// Source: the approved plan, "also with a second roj still running": an editor keeps `roj mcp`
/// open, and it goes on as the old version.
#[test]
fn a_roj_that_an_editor_keeps_running_goes_on_while_another_is_upgraded() {
    let c = Computer::with_release(&Inside::Newer);
    let mut editor = c
        .started(&c.program())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = editor.stdin.take().unwrap();
    let mut from = BufReader::new(editor.stdout.take().unwrap()).lines();
    let hello = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "capabilities": {},
        "clientInfo": {"name": "editor", "version": "1"}}});
    writeln!(to, "{hello}").unwrap();
    assert_eq!(json(from.next().unwrap().unwrap().as_bytes())["id"], 1);

    ok_json(&mut c.upgrade());
    assert_eq!(c.installed().as_deref(), Some(NEWER));

    let started = json!({"jsonrpc": "2.0", "method": "notifications/initialized"});
    let ask = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"});
    writeln!(to, "{started}\n{ask}").unwrap();
    assert_eq!(json(from.next().unwrap().unwrap().as_bytes())["id"], 2);
    drop(to);
    assert!(editor.wait().unwrap().success());
}

/// Source: the rule of ADR-0055 with two upgrades at once: the second would write in the folder
/// the first one tries its download in.
#[test]
fn a_second_upgrade_at_the_same_time_is_refused() {
    let c = Computer::with_release(&Inside::Newer);
    let lock = std::fs::File::create(c.receipt_folder().join("roj-upgrade.lock")).unwrap();
    lock.lock().unwrap();
    let (code, said) = fails(&mut c.upgrade());
    assert_eq!(code, 3);
    assert_eq!(said["error"]["message"], "another roj upgrade is running");
    assert_eq!(c.installed().as_ref(), Some(&c.old));
    // Not by closing it: a program that another test's thread starts at that moment holds a copy.
    lock.unlock().unwrap();
    ok_json(&mut c.upgrade());
    assert_eq!(c.installed().as_deref(), Some(NEWER));
}
