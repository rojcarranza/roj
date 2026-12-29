//! Intent: issue #138, when a stored tool copy or an untouched skill copy is missing, the
//! commands Roj prints work as printed for any registered source and keep its address, its ref
//! and whether it is followed.
//! Layer: end to end, because each command is typed in the shell an agent uses.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Lost {
    Tool,
    Skill,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    /// All of it, kept current by `roj route --refresh`.
    Followed,
    Whole,
    /// All but one skill.
    Partly,
}

/// Whether `roj add` of its address registers the same source.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AsAdded {
    Yes,
    /// `roj.toml` has a name of the person's own.
    OwnName,
    /// `roj.toml` has a path with `..` in it, and `roj add` writes the folder's real one.
    OwnPath,
}

/// One registered source and what became of it.
#[derive(Clone, Debug)]
struct Case {
    lost: Lost,
    part: Part,
    scope: &'static str,
    branch: Option<&'static str>,
    /// A `[prefer]` line names a skill of it, so a plain `roj remove` refuses.
    preferred: bool,
    /// The other scope registers it too, so a plain `roj remove` asks which.
    in_both: bool,
    /// Another skill of it has the person's edit.
    edited: bool,
    as_added: AsAdded,
    address: usize,
}

const EDIT: &str = "\nMy own step.\n";

/// The skill whose copy is lost.
const LOST: &str = "debug it";

/// The same collection behind each kind of address a source can have. The branch `stable` is one
/// commit behind the default one. The GitHub owner has the name of the repository, so `roj add`
/// reads the address as a skill of the source for as long as the source is registered.
struct Upstream {
    github: PathBuf,
    addresses: [String; 4],
}

impl Upstream {
    fn new(base: &Path) -> Upstream {
        let pack = |folder: &str| {
            let text = |s| skill_md(s, "Read what fails, on the stable branch.");
            let dir = collection(base, folder, &[]);
            for skill in [LOST, "tdd", "review"] {
                write(&dir, &format!("skills/{skill}/SKILL.md"), &text(skill));
            }
            let run = "use = \"lint\"\nrun = [\"sh\", \"tools/lint.sh\"]\n";
            write(&dir, "tools/lint.toml", run);
            write(&dir, "tools/lint.sh", "echo stable\n");
            git(&dir, &["add", "-A"]);
            git(&dir, &["commit", "-qm", "stable"]);
            git(&dir, &["branch", "stable"]);
            write(&dir, "tools/lint.sh", "echo default\n");
            replace(
                &dir.join("skills").join(LOST).join("SKILL.md"),
                "stable",
                "default",
            );
            git(&dir, &["commit", "-qam", "default"]);
            dir
        };
        // The address `roj add` writes for a folder.
        let folder = |dir: PathBuf| {
            let real = path_arg(&dir.canonicalize().unwrap());
            real.trim_start_matches("//?/").to_string()
        };
        pack("github/pack/pack.git");
        Upstream {
            github: base.join("github"),
            addresses: [
                folder(pack("pack")),
                folder(pack("Ana's $HOME (work) & more/my pack")),
                "pack/pack".into(),
                file_url(&pack("served/pack")),
            ],
        }
    }
}

fn folder_in(dir: &Path, wanted: impl Fn(&str) -> bool) -> PathBuf {
    std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| wanted(&p.file_name().unwrap().to_string_lossy()))
        .unwrap_or_else(|| panic!("not in {}", dir.display()))
}

/// The store names a project by a hash.
fn scope_dir(dir: &Path, project: bool) -> PathBuf {
    folder_in(dir, |name| (name == "machine") != project)
}

/// The lines of the one `[[source]]` table in `roj.toml`: its skills, then all the others.
fn table(file: &Path) -> (String, Vec<String>) {
    let text = std::fs::read_to_string(file).unwrap();
    let (_, table) = text
        .split_once("[[source]]")
        .unwrap_or_else(|| panic!("no source: {text}"));
    let lines = table.lines().map(str::to_string);
    let (skills, mut rest): (Vec<_>, Vec<_>) = lines
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.is_empty())
        .partition(|l| l.starts_with("skills"));
    rest.sort();
    (skills.concat(), rest)
}

impl Case {
    fn name(&self) -> &'static str {
        match self.as_added {
            AsAdded::OwnName => "my own",
            _ if self.address == 1 => "my pack",
            _ => "pack",
        }
    }

    fn in_project(&self) -> bool {
        self.scope == "project"
    }

    fn write_manifest(&self, file: &Path, address: &str, follow: bool, prefer: bool) {
        let name = self.name();
        let line = |wanted: bool, text: String| if wanted { text } else { String::new() };
        let text = [
            "version = 1\n".into(),
            line(prefer, format!("\n[prefer]\nbug = \"{name}/{LOST}\"\n")),
            format!("\n[[source]]\nname = \"{name}\"\nrepo = \"{address}\"\n"),
            self.branch
                .map_or_else(String::new, |b| format!("ref = \"{b}\"\n")),
            "skills = [\"*\"]\n".into(),
            line(follow, "follow = true\n".into()),
        ]
        .concat();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    fn check(&self, up: &Upstream) {
        let h = Home::new();
        let dir = project(&h, "app");
        let run = |mut cmd: assert_cmd::Command| {
            cmd.current_dir(&dir).envs(github_at(&up.github));
            cmd
        };
        let roj = |args: &[&str]| {
            let mut cmd = run(h.roj());
            cmd.args(args);
            cmd
        };
        let files = [h.config().join("roj.toml"), dir.join("roj.toml")];
        let [mine, other] = if self.in_project() { [1, 0] } else { [0, 1] };
        let address = match self.as_added {
            AsAdded::OwnPath => format!("{}/../pack", path_arg(&up.github)),
            _ => up.addresses[self.address].clone(),
        };
        for (i, file) in files.iter().enumerate() {
            if i == mine || self.in_both {
                let follow = i == mine && self.part == Part::Followed;
                self.write_manifest(file, &address, follow, i == 0 && self.preferred);
            }
        }
        if self.preferred && self.in_project() && !self.in_both {
            let line = format!(
                "version = 1\n\n[prefer]\nbug = \"{}/{LOST}\"\n",
                self.name()
            );
            write(&h.config(), "roj.toml", &line);
        }
        ok_json(&mut roj(&["update", "--yes"]));
        let skill = |s: &str| format!("{}/{s}", self.name());
        if self.part == Part::Partly {
            ok_json(&mut roj(&[
                "remove",
                &skill("review"),
                "--scope",
                self.scope,
            ]));
        }
        let store = h.data().join("store");
        let tdd = || {
            let copies = scope_dir(&store.join("work"), self.in_project()).join(self.name());
            copies.join("tdd/SKILL.md")
        };
        if self.edited {
            let text = std::fs::read_to_string(tdd()).unwrap();
            std::fs::write(tdd(), text + EDIT).unwrap();
        }

        let manifest = std::fs::read_to_string(&files[mine]).unwrap();
        let (skills, before) = table(&files[mine]);
        let elsewhere = std::fs::read(&files[other]).ok();
        let said = self.lose_a_copy(&store, &files[mine], &roj);
        for step in told(&said) {
            if step.starts_with("roj ") {
                run(h.line(&step)).assert().success();
                continue;
            }
            let put = format!(
                "put the [[source]] table of {} back in ",
                self.name().replace("my own", "'my own'")
            );
            let (file, whole) = step
                .strip_prefix(&put)
                .and_then(|rest| rest.split_once(" as it is now"))
                .unwrap_or_else(|| panic!("{step}\n{put}"));
            // On macOS the temporary folder is behind a link, so one file has two spellings.
            let named = Path::new(file).canonicalize().unwrap();
            assert_eq!(named, files[mine].canonicalize().unwrap(), "{step}");
            let whole = whole.strip_prefix(" but with ");
            let text = whole.map_or(manifest.clone(), |w| manifest.replace(&skills, w));
            std::fs::write(&files[mine], text).unwrap();
        }

        let (skills_after, after) = table(&files[mine]);
        assert_eq!(after, before, "{said}");
        assert_eq!(std::fs::read(&files[other]).ok(), elsewhere, "{said}");
        let stored = match self.lost {
            Lost::Tool => scope_dir(&store.join("tools"), self.in_project())
                .join(self.name())
                .join("tools/lint.sh"),
            Lost::Skill => {
                let copies = store.join("pristine").join(self.name());
                folder_in(&copies, |name| name.starts_with(&format!("{LOST}@"))).join("SKILL.md")
            }
        };
        let text = std::fs::read_to_string(&stored).unwrap_or_else(|e| panic!("{said}: {e}"));
        assert!(
            text.contains(self.branch.unwrap_or("default")),
            "{said}: {text}"
        );
        // A skill's copy can come back on its own, so an edit elsewhere in the source stays,
        // unless only the whole source keeps the follow.
        if self.edited && self.lost == Lost::Skill && self.part != Part::Followed {
            let text = std::fs::read_to_string(tdd()).unwrap();
            assert!(text.ends_with(EDIT), "{said}");
        } else if self.part != Part::Partly || self.lost == Lost::Tool {
            assert_eq!(skills_after, "skills = [\"*\"]", "{said}");
        }
    }

    /// Loses the copy and returns what the commands that need it say.
    fn lose_a_copy(
        &self,
        store: &Path,
        manifest: &Path,
        roj: &dyn Fn(&[&str]) -> assert_cmd::Command,
    ) -> String {
        let next = |args: &[&str]| {
            let (_, error) = fails(&mut roj(args));
            error["error"]["next"].as_str().unwrap().to_string()
        };
        if self.lost == Lost::Skill {
            std::fs::remove_dir_all(store.join("pristine").join(self.name())).unwrap();
            let lock = manifest.with_file_name("roj.lock");
            let text = std::fs::read_to_string(&lock).unwrap();
            let lost = format!("name = \"{}/{LOST}\"", self.name());
            let kept: Vec<&str> = text
                .split("[[skill]]")
                .filter(|entry| !entry.contains(&lost))
                .collect();
            std::fs::write(&lock, kept.join("[[skill]]")).unwrap();
            let skill = format!("{}/{LOST}", self.name());
            return next(&["update", &skill, "--scope", self.scope, "--yes"]);
        }
        std::fs::remove_dir_all(scope_dir(&store.join("tools"), self.in_project())).unwrap();
        let doctor = ok_json(&mut roj(&["doctor"]));
        let warnings = doctor["warnings"].as_array().unwrap().iter();
        let said = warnings
            .filter_map(Value::as_str)
            .find_map(|w| w.split_once("its stored copy is missing or changed; "))
            .unwrap_or_else(|| panic!("{doctor}"))
            .1;
        // With a tool in both scopes these two take the project's.
        if self.in_project() || !self.in_both {
            let tool = format!("{}/lint", self.name());
            assert_eq!(next(&["tool", "allow", &tool]), said);
            assert_eq!(next(&["run", &tool]), said);
        }
        said.to_string()
    }
}

/// Every combination of the ways a source under the name `roj add` gives it is registered, with
/// the four kinds of address in turn; then each part and scope where `roj add` finds another.
fn cases(lost: Lost) -> Vec<Case> {
    let mut cases = Vec::new();
    let both = [false, true];
    // A project's `roj.toml` cannot follow a source.
    for (part, scope) in [
        (Part::Followed, "machine"),
        (Part::Whole, "machine"),
        (Part::Partly, "machine"),
        (Part::Whole, "project"),
        (Part::Partly, "project"),
    ] {
        for bits in 0..if lost == Lost::Skill { 16 } else { 8 } {
            cases.push(Case {
                lost,
                part,
                scope,
                branch: both[bits & 1].then_some("stable"),
                preferred: both[bits >> 1 & 1],
                in_both: both[bits >> 2 & 1],
                edited: both[bits >> 3 & 1],
                as_added: AsAdded::Yes,
                address: cases.len() % 4,
            });
        }
        for (as_added, address) in [(AsAdded::OwnName, 0), (AsAdded::OwnPath, 0)] {
            cases.push(Case {
                lost,
                part,
                scope,
                branch: Some("stable"),
                preferred: true,
                in_both: true,
                edited: lost == Lost::Skill,
                as_added,
                address,
            });
        }
    }
    cases
}

/// Windows takes minutes for all of them, because it starts programs slowly. What differs there is
/// the paths and the shell, and every seventh case still has each address, part, scope and flag.
const EVERY: usize = if cfg!(windows) { 7 } else { 1 };

/// One test per part and scope, with no threads of its own: the runner then never starts more at
/// once than the computer has room for, and the refresh tests beside these keep their five seconds.
fn check_all(lost: Lost, part: Part, scope: &str) {
    let base = tempfile::TempDir::new().unwrap();
    let up = Upstream::new(base.path());
    let all = cases(lost);
    let mine = all.iter().step_by(EVERY);
    let mut checked = 0;
    for case in mine.filter(|c| c.part == part && c.scope == scope) {
        let run = std::panic::AssertUnwindSafe(|| case.check(&up));
        assert!(std::panic::catch_unwind(run).is_ok(), "{case:?}");
        checked += 1;
    }
    assert!(checked > 0, "no case for {part:?} {scope}");
}

/// Source: issue #138.
#[test]
fn a_lost_tool_copy_of_a_followed_source_comes_back_as_it_was() {
    check_all(Lost::Tool, Part::Followed, "machine");
}

/// Source: issue #138.
#[test]
fn a_lost_tool_copy_of_a_whole_source_comes_back_as_it_was() {
    check_all(Lost::Tool, Part::Whole, "machine");
}

/// Source: issue #138.
#[test]
fn a_lost_tool_copy_of_a_partly_registered_source_comes_back_as_it_was() {
    check_all(Lost::Tool, Part::Partly, "machine");
}

/// Source: issue #138.
#[test]
fn a_lost_tool_copy_of_a_whole_project_source_comes_back_as_it_was() {
    check_all(Lost::Tool, Part::Whole, "project");
}

/// Source: issue #138.
#[test]
fn a_lost_tool_copy_of_a_partly_registered_project_source_comes_back_as_it_was() {
    check_all(Lost::Tool, Part::Partly, "project");
}

/// Source: issue #138.
#[test]
fn a_lost_skill_copy_of_a_followed_source_comes_back_as_it_was() {
    check_all(Lost::Skill, Part::Followed, "machine");
}

/// Source: issue #138.
#[test]
fn a_lost_skill_copy_of_a_whole_source_comes_back_as_it_was() {
    check_all(Lost::Skill, Part::Whole, "machine");
}

/// Source: issue #138.
#[test]
fn a_lost_skill_copy_of_a_partly_registered_source_comes_back_as_it_was() {
    check_all(Lost::Skill, Part::Partly, "machine");
}

/// Source: issue #138.
#[test]
fn a_lost_skill_copy_of_a_whole_project_source_comes_back_as_it_was() {
    check_all(Lost::Skill, Part::Whole, "project");
}

/// Source: issue #138.
#[test]
fn a_lost_skill_copy_of_a_partly_registered_project_source_comes_back_as_it_was() {
    check_all(Lost::Skill, Part::Partly, "project");
}

const SEED: u64 = 0x0013_8000;
const SOURCES: usize = 250;

/// xorshift64*: the cases only need to be spread and the same on every run.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        usize::try_from(self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33).unwrap() % n
    }

    /// Up to eight pieces that addresses and branch names hold, or that a shell acts on.
    fn text(&mut self) -> String {
        const PIECES: [&str; 40] = [
            "work", "ana", "v1.2", "release", "0", "é", "日本", "/", ".", "-", "_", "@", ":", "+",
            "=", ",", "%20", " ", "  ", "'", "''", "\"", "\\", "$", "$(id)", "`id`", ";", "&&",
            "|", ">x", "<", "(", ")", "{a,b}", "[a]", "*", "?", "~", "!", "#",
        ];
        (0..=self.below(8))
            .map(|_| PIECES[self.below(PIECES.len())])
            .collect()
    }
}

/// Source: issue #138, the commands work as printed for any registered source, so the shell
/// reads each name, address and ref as the very text `roj.toml` has. A project's `roj.toml`
/// arrives with cloned code, so none of them must run as a command either.
#[test]
fn a_shell_reads_each_printed_name_address_and_ref_as_the_manifest_has_it() {
    let h = Home::new();
    let mut rng = Rng(SEED);
    let quoted = |s: &str| serde_json::to_string(s).unwrap();
    let mut manifest = vec!["version = 1\n".to_string()];
    let mut wanted = Vec::new();
    for i in 0..SOURCES {
        // `roj.toml` with one of these three in a source's name is refused.
        let name = format!("p{i}_{}", rng.text()).replace(['/', '\\', ':'], "");
        // The name `roj add` gives this address; for another one the way out is not two commands.
        let repo = format!("https://example.com/{}/{name}", rng.text());
        let git_ref = format!("b{}", rng.text());
        // A followed source registered in part is one that doctor prints the commands for.
        manifest.push(format!(
            "[[source]]\nname = {}\nrepo = {}\nref = {}\nskills = []\nfollow = true\n",
            quoted(&name),
            quoted(&repo),
            quoted(&git_ref)
        ));
        let words = ["remove", &name, "add", &repo, "--ref", &git_ref, "--follow"];
        wanted.push(words.map(str::to_string));
    }
    write(&h.config(), "roj.toml", &manifest.concat());
    let doctor = ok_json(h.roj().arg("doctor"));
    let mut script = String::from("roj() { printf '%s\\0' \"$@\"; }\n");
    let warnings = doctor["warnings"].as_array().unwrap();
    for w in warnings.iter().filter_map(Value::as_str) {
        let (_, commands) = w
            .split_once("To follow it: ")
            .unwrap_or_else(|| panic!("{w}"));
        script += &commands.replace(", then ", "\n");
        script.push('\n');
    }
    let out = h
        .line("eval \"$(cat)\"")
        .write_stdin(script)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    let read = String::from_utf8(out.stdout).unwrap();
    let read: Vec<&str> = read.split_terminator('\0').collect();
    for (i, (got, want)) in read.chunks(7).zip(&wanted).enumerate() {
        assert_eq!(got, want, "seed {SEED:#x}, case {i}: {said}");
    }
    assert_eq!(read.len(), 7 * SOURCES, "{said}");
}

/// Source: issue #138, the commands work as printed. While a source's folder is away its `roj
/// add` cannot, and the `roj remove` before it would already have taken the source out.
#[test]
fn a_source_whose_folder_is_away_needs_it_back_first() {
    let h = Home::new();
    let up = Upstream::new(&h.dir.path().join("up"));
    ok_json(h.roj().args(["add", &up.addresses[0], "--yes"]));
    std::fs::remove_dir_all(h.data().join("store/tools")).unwrap();
    std::fs::rename(&up.addresses[0], h.dir.path().join("away")).unwrap();
    let (_, error) = fails(h.roj().args(["run", "pack/lint"]));
    let next = error["error"]["next"].as_str().unwrap();
    let first = format!(
        "first bring back its folder {}, then roj remove",
        up.addresses[0]
    );
    assert!(next.starts_with(&first), "{next}");
}
