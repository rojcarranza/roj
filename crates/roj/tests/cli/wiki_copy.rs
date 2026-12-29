//! Intent: `roj wiki update` copies one Confluence space into a private Git repository and the
//! computer's own folder, and a search reads it there (ADR-0049; the request, "have separate
//! work bitbucket so it's private that stores about the content for my work confluence wiki";
//! the approved plan's part 3, whose checks each test names).
//! Layer: end to end, because each claim is about what the real program asks the wiki, puts in
//! a real Git repository and prints. The wiki answers with recorded pages of a public one
//! (`fixtures/wiki/README.md`) through `confluence_program.rs`.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod restricted;

use super::git_server::GitServer;
use super::support::*;
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const NEED: &str = "Maven fails with java.lang.OutOfMemoryError: Java heap space";
/// The page above the four others, and the one that answers `NEED`.
const PARENT: &str = "4588981";
const MEMORY: &str = "4588986";
const PLUGIN: &str = "4589160";
const PAGES: [&str; 5] = [PARENT, MEMORY, "30740239", PLUGIN, "5604505"];
/// A person's name as the wiki gives it with every page.
const AUTHOR: &str = "Quirine Voorbeeld";

/// The wiki the tool answers from: one file a page.
struct Wiki(PathBuf);

impl Wiki {
    fn new(base: &Path) -> Wiki {
        let wiki = Wiki(base.join("wiki"));
        for id in PAGES {
            let mut page: Value =
                serde_json::from_str(&std::fs::read_to_string(recorded(id)).unwrap()).unwrap();
            // The recording left the names out and has pages above that are not recorded.
            page["version"]["by"] = json!({ "type": "known", "displayName": AUTHOR });
            let above: Vec<Value> = page["ancestors"].as_array().unwrap().clone();
            page["ancestors"] = above.into_iter().filter(|a| a["id"] == PARENT).collect();
            wiki.put(id, &page);
        }
        let space = json!({ "key": "MAVEN", "type": "global", "creator": { "displayName": AUTHOR },
            "_links": { "base": "https://wiki.example.com" } });
        write(&wiki.0, "space.json", &space.to_string());
        write(&wiki.0, "part", "2");
        wiki.list(&PAGES);
        wiki
    }

    fn put(&self, id: &str, page: &Value) {
        write(&self.0, &format!("{id}.json"), &page.to_string());
    }

    fn list(&self, ids: &[&str]) {
        write(&self.0, "list", &ids.join("\n"));
    }

    /// Pages this person may no longer view, which the wiki's list then leaves out.
    fn hide(&self, ids: &[&str]) {
        write(&self.0, "hidden", &ids.join("\n"));
        let listed: Vec<&str> = PAGES.into_iter().filter(|p| !ids.contains(p)).collect();
        self.list(&listed);
    }

    fn page(&self, id: &str) -> Value {
        let text = std::fs::read_to_string(self.0.join(format!("{id}.json"))).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    fn change(&self, id: &str, how: impl Fn(&mut Value)) {
        let mut page = self.page(id);
        how(&mut page);
        self.put(id, &page);
    }

    /// Adds to a page's text, which makes it a new version.
    fn say(&self, id: &str, more: &str) {
        self.change(id, |p| {
            let text = p["body"]["storage"]["value"].as_str().unwrap().to_string();
            p["body"]["storage"]["value"] = (text + more).into();
            p["version"]["number"] = (p["version"]["number"].as_u64().unwrap() + 1).into();
        });
    }

    /// The requests since the last call.
    fn asked(&self) -> Vec<String> {
        let log = std::fs::read_to_string(self.0.join("log")).unwrap_or_default();
        let _ = std::fs::remove_file(self.0.join("log"));
        log.lines().map(str::to_string).collect()
    }
}

fn recorded(id: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/wiki/confluence")
        .join(format!("{id}.json"))
}

fn restrict(page: &mut Value) {
    page["restrictions"]["read"]["restrictions"]["group"] =
        json!({ "results": [{ "type": "group", "name": "managers" }], "size": 1 });
}

/// `roj` in the project, with the wiki's tool and the scanner on its PATH.
fn roj(h: &Home, dir: &Path, wiki: &Wiki) -> assert_cmd::Command {
    let mut cmd = roj_in(h, dir, "work");
    let mut path = path_with_git(wiki_dir());
    path = std::env::join_paths(
        std::iter::once(gitleaks_dir().to_path_buf()).chain(std::env::split_paths(&path)),
    )
    .unwrap();
    cmd.env("PATH", path)
        .env("PATHEXT", ".COM;.EXE;.BAT;.CMD")
        .env("WIKI_PAGES", &wiki.0);
    cmd
}

fn run(h: &Home, dir: &Path, wiki: &Wiki, args: &[&str]) -> Value {
    ok_json(roj(h, dir, wiki).args(args))
}

fn refused(h: &Home, dir: &Path, wiki: &Wiki, args: &[&str]) -> String {
    fails(roj(h, dir, wiki).args(args)).1.to_string()
}

fn update(h: &Home, dir: &Path, wiki: &Wiki) -> Value {
    run(h, dir, wiki, &["wiki", "update", "maven"])["wikis"][0].clone()
}

/// A home whose work profile copies the space into `repo`.
fn home(wiki: &Wiki, repo: &Path) -> (Home, PathBuf) {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let add = ["tool", "add", "confluence", "--use", "Read our wiki"];
    h.roj().args(add).arg("--outside").assert().success();
    let dir = project(&h, "app");
    add_space(&h, &dir, wiki, repo);
    (h, dir)
}

fn add_space(h: &Home, dir: &Path, wiki: &Wiki, repo: &Path) -> Value {
    let repo = path_arg(repo);
    let space = ["wiki", "add", "maven", "--space", "MAVEN", "--repo", &repo];
    let args = [&space[..], &["--tool", "confluence"]].concat();
    run(h, dir, wiki, &args)
}

struct Setup {
    base: tempfile::TempDir,
    wiki: Wiki,
    repo: PathBuf,
    h: Home,
    dir: PathBuf,
}

fn setup() -> Setup {
    let base = tempfile::tempdir().unwrap();
    let wiki = Wiki::new(base.path());
    let repo = base.path().join("copy.git");
    git(base.path(), &["init", "-q", "--bare", "copy.git"]);
    let (h, dir) = home(&wiki, &repo);
    Setup {
        base,
        wiki,
        repo,
        h,
        dir,
    }
}

impl Setup {
    fn update(&self) -> Value {
        update(&self.h, &self.dir, &self.wiki)
    }

    fn refused(&self) -> String {
        refused(&self.h, &self.dir, &self.wiki, &["wiki", "update", "maven"])
    }

    fn run(&self, args: &[&str]) -> Value {
        run(&self.h, &self.dir, &self.wiki, args)
    }

    /// Every file of the repository's branch, with its text.
    fn published(&self) -> Vec<(String, String)> {
        published(&self.repo)
    }

    /// The numbers of the pages in the repository, once this computer holds the same files.
    fn pages(&self) -> BTreeSet<String> {
        let published = self.published();
        let here = snapshot(&current(&self.h));
        let mut names: Vec<&String> = here
            .iter()
            .filter(|(_, v)| v.is_some())
            .map(|(k, _)| k)
            .collect();
        names.sort();
        assert_eq!(names, published.iter().map(|(n, _)| n).collect::<Vec<_>>());
        published
            .iter()
            .filter_map(|(name, _)| name.strip_prefix("MAVEN/")?.split_once('-'))
            .map(|(id, _)| id.to_string())
            .collect()
    }

    fn doctor(&self) -> String {
        let out = roj(&self.h, &self.dir, &self.wiki)
            .env("ROJ_FORMAT", "agent")
            .arg("doctor")
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    }

    /// Sets the day this computer's copy was made to `days` ago.
    fn age(&self, days: u64) {
        let marker = current(&self.h).join("roj-wiki.toml");
        let text = std::fs::read_to_string(&marker).unwrap();
        let line = text.lines().find(|l| l.starts_with("updated")).unwrap();
        // An hour more, so a test that takes a moment stays on the same day.
        let then =
            std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400 + 3_600);
        let then = humantime(then);
        replace(&marker, line, &format!("updated = \"{then}\""));
    }
}

/// RFC 3339, from the installed Git, which the tests need anyway.
fn humantime(at: std::time::SystemTime) -> String {
    let secs = at
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        .to_string();
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q"]);
    let day = format!("{secs} +0000");
    let out = std::process::Command::new("git")
        .current_dir(tmp.path())
        .envs([("GIT_COMMITTER_DATE", &day), ("GIT_AUTHOR_DATE", &day)])
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(["-c", "commit.gpgsign=false", "commit", "-q"])
        .args(["--allow-empty", "-m", "a day"])
        .status()
        .unwrap();
    assert!(out.success());
    git(
        tmp.path(),
        &[
            "log",
            "-1",
            "--date=format-local:%Y-%m-%dT%H:%M:%SZ",
            "--format=%ad",
        ],
    )
}

fn published(repo: &Path) -> Vec<(String, String)> {
    git(repo, &["ls-tree", "-r", "--name-only", "main"])
        .lines()
        .map(|name| {
            let text = git(repo, &["show", &format!("main:{name}")]);
            (name.to_string(), text)
        })
        .collect()
}

fn text_of(files: &[(String, String)]) -> String {
    let each = files.iter().map(|(name, text)| format!("{name}\n{text}\n"));
    each.collect()
}

/// The folder a search reads the copy from.
fn current(h: &Home) -> PathBuf {
    let home = h.data().join("wiki-copies/work/maven");
    let name = std::fs::read_to_string(home.join("current")).unwrap();
    home.join("copies").join(name)
}

/// Checks: "pages are listed and read ... with read-only GET requests, only changed pages
/// again", "the branch holds one commit". The stand-in refuses anything but a GET.
#[test]
fn an_update_copies_the_space_and_reads_only_changed_pages_again() {
    let s = setup();
    let first = s.update();
    assert_eq!([&first["added"], &first["copy"]["read"]], [5, 5], "{first}");
    assert_eq!(s.pages(), PAGES.map(str::to_string).into());
    let names: Vec<String> = s.published().into_iter().map(|(n, _)| n).collect();
    assert_eq!(names.len(), 5 + 3, "{names:?}");
    for name in ["roj-wiki.toml", "pages.jsonl", "search-lines.jsonl"] {
        assert!(names.contains(&name.to_string()), "{names:?}");
    }
    let hit = s.run(&["wiki", "search", NEED])["hits"][0].clone();
    assert_eq!(hit["title"], "OutOfMemoryError");
    assert_eq!([&hit["page_id"], &hit["changed"]], [MEMORY, "2011-08-02"]);
    assert_eq!(hit["version"], 10);
    // The line the skill looks for before it trusts a page (`wiki.md` beside the `/roj` skill).
    let mut printed = roj(&s.h, &s.dir, &s.wiki);
    printed
        .env("ROJ_FORMAT", "agent")
        .args(["wiki", "search", NEED]);
    let printed = String::from_utf8(printed.output().unwrap().stdout).unwrap();
    let copy = printed.lines().find(|l| l.starts_with("    copy: "));
    assert!(
        copy.is_some_and(|l| l.starts_with("    copy: page 4588986 version 10, made ")),
        "{printed}"
    );

    s.wiki.asked();
    let same = s.update();
    assert_eq!([&same["changed"], &same["copy"]["read"]], [0, 0], "{same}");
    let asked = s.wiki.asked();
    assert!(!asked.iter().any(|r| r.contains("body")), "{asked:#?}");

    s.wiki.say(PLUGIN, "<p>Also true of the zebra plugin.</p>");
    let changed = s.update();
    assert_eq!([&changed["changed"], &changed["copy"]["read"]], [1, 1]);
    let texts: Vec<String> = s.wiki.asked();
    let texts: Vec<&String> = texts.iter().filter(|r| r.contains("body")).collect();
    assert_eq!(texts.len(), 1, "{texts:?}");
    assert!(texts[0].contains(&format!("id in ({PLUGIN})")), "{texts:?}");
    let hit = s.run(&["wiki", "search", "zebra plugin"])["hits"][0].clone();
    assert_eq!(
        [&hit["page_id"], &hit["version"]],
        [&json!(PLUGIN), &json!(3)]
    );
    assert_eq!(git(&s.repo, &["rev-list", "--count", "main"]), "1");
    assert_eq!(
        git(&s.repo, &["for-each-ref", "--format=%(refname)"]),
        "refs/heads/main"
    );

    // A page that is gone from the wiki goes from the copy, and its title too.
    std::fs::remove_file(s.wiki.0.join(format!("{PLUGIN}.json"))).unwrap();
    s.wiki.list(&[PARENT, MEMORY, "30740239", "5604505"]);
    assert_eq!(s.update()["removed"], 1);
    assert!(!text_of(&s.published()).contains("NoPluginFound"));
    assert_eq!(s.pages().len(), 4);
}

/// Checks: "every code and noformat block in the public space appears in the copy", on the
/// recorded pages; the whole space is compared by hand.
#[test]
fn every_code_block_is_in_the_copy_letter_for_letter() {
    let s = setup();
    s.update();
    let published = s.published();
    let mut seen = 0;
    for id in PAGES {
        let page = s.wiki.page(id);
        let storage = page["body"]["storage"]["value"].as_str().unwrap();
        let start = format!("MAVEN/{id}-");
        let (_, copy) = published
            .iter()
            .find(|(n, _)| n.starts_with(&start))
            .unwrap();
        for block in storage.split("<ac:plain-text-body><![CDATA[").skip(1) {
            let block = block.split("]]>").next().unwrap().trim_matches('\n');
            assert!(copy.contains(&format!("\n{block}\n```")), "{id}: {block}");
            seen += 1;
        }
    }
    assert_eq!(seen, 7, "the recorded pages hold seven blocks");
}

/// Checks: "pictures, attachments, comments, author names and e-mail addresses are never
/// copied". The elements are the ones Confluence stores for each.
#[test]
fn no_person_picture_or_attachment_is_copied() {
    let s = setup();
    s.wiki.say(
        MEMORY,
        "<p>Ask <ac:link><ri:user ri:userkey=\"8a7f80\" /></ac:link> or heap.owner@example.com, \
         <a href=\"mailto:heap.owner@example.com\">by mail</a>.</p>\
         <p><ac:image ac:alt=\"screen of the crash\"><ri:attachment ri:filename=\"crash-screen.png\" /></ac:image>\
         <ac:link><ri:attachment ri:filename=\"heap-dump.zip\" /><ac:plain-text-link-body><![CDATA[the dump]]></ac:plain-text-link-body></ac:link></p>\
         <ac:structured-macro ac:name=\"code\"><ac:plain-text-body><![CDATA[git clone git@git.example.com:team/app.git]]></ac:plain-text-body></ac:structured-macro>",
    );
    s.wiki.change(MEMORY, |p| {
        p["metadata"]["labels"] = json!({ "results": [{ "name": "jvm-memory" }], "size": 1 });
    });
    s.update();
    let copy = text_of(&s.published());
    for gone in [
        AUTHOR,
        "heap.owner",
        "8a7f80",
        "crash-screen",
        "heap-dump",
        "screen of the crash",
    ] {
        assert!(!copy.contains(gone), "{gone} was copied");
    }
    // What the plan says is kept: the text around them, labels, and an address of a repository.
    for kept in [
        "[e-mail address]",
        "jvm-memory",
        "git clone git@git.example.com:team/app.git",
    ] {
        assert!(copy.contains(kept), "{kept} is missing");
    }
}

/// Checks: "pages with a read restriction, their own or from a page above, are left out, also
/// when the setting cannot be read"; and one restricted later leaves both copies.
#[test]
fn a_restricted_page_and_all_below_it_are_left_out() {
    let s = setup();
    assert_eq!(s.update()["added"], 5);
    s.wiki.change(PLUGIN, restrict);
    s.wiki.change("5604505", |p| {
        p.as_object_mut().unwrap().remove("restrictions");
    });
    let done = s.update();
    assert_eq!(done["removed"], 2, "{done}");
    assert_eq!(
        [&done["copy"]["restricted"], &done["copy"]["unknown"]],
        [1, 1]
    );
    assert_eq!(
        s.pages(),
        [PARENT, MEMORY, "30740239"].map(str::to_string).into()
    );
    let copy = text_of(&s.published());
    assert!(!copy.contains("NoPluginFound"), "its title is still there");
    assert_eq!(git(&s.repo, &["rev-list", "--count", "main"]), "1");

    // A page of its own, so that one stays when the page above the others is shut.
    s.wiki.change("30740239", |p| p["ancestors"] = json!([]));
    s.wiki.change(PARENT, restrict);
    s.update();
    assert_eq!(s.pages(), ["30740239".to_string()].into());
}

/// A bug this fixes: `add` given again, as a setup script does, said a copy was not made yet.
#[test]
fn a_copied_space_added_again_shows_its_copy() {
    let s = setup();
    let again = || add_space(&s.h, &s.dir, &s.wiki, &s.repo);
    s.update();
    let added = again();
    assert_eq!(added["pages"], 5, "{added}");
    assert_eq!(added["problem"], Value::Null);
    assert_eq!(added["next"], "roj wiki search \"<a problem>\"");
    // Its folder is Roj's to fill, so a copy with no page left asks for no file either.
    s.wiki.change(PARENT, restrict);
    s.update();
    let added = again();
    assert_eq!(added["pages"], 0, "{added}");
    assert_eq!(added["next"], "roj wiki update maven");
}

/// Checks: "an update is all or nothing", "an expired sign-in and a cut-off listing".
#[test]
fn an_update_cut_short_changes_nothing_and_says_so() {
    let s = setup();
    s.update();
    let before = (s.published(), snapshot(&current(&s.h)));
    s.wiki.say(MEMORY, "<p>New.</p>");
    // The first two requests find the space; the next three are the list; then the text.
    for fault in [
        "1 signed-out",
        "2 signed-out",
        "3 cut",
        "4 sign-in-page",
        "5 signed-out",
    ] {
        s.wiki.asked();
        write(&s.wiki.0, "fault", fault);
        let said = s.refused();
        assert!(said.contains("wiki"), "{fault}: {said}");
        assert_eq!(s.published(), before.0, "{fault}");
        assert_unchanged(&before.1, &snapshot(&current(&s.h)));
        assert!(s.doctor().contains("its last update failed: "), "{fault}");
    }
    std::fs::remove_file(s.wiki.0.join("fault")).unwrap();

    // A list that looks whole and names fewer pages than the wiki has.
    s.wiki.list(&[PARENT, MEMORY]);
    let said = s.refused();
    assert!(said.contains("not whole"), "{said}");
    assert_eq!(s.published(), before.0);

    s.wiki.list(&PAGES);
    assert_eq!(s.update()["changed"], 1);
    assert!(!s.doctor().contains("last update failed"));
}

/// Checks: "gitleaks with the added password rule checks every page and search line before the
/// commit, a finding leaves the page out, and without gitleaks nothing is copied".
#[test]
fn a_page_with_a_secret_is_left_out_and_named() {
    let s = setup();
    s.wiki
        .say(MEMORY, "<p>The password is Tulip-4417-river</p>");
    s.wiki
        .change(PLUGIN, |p| p["title"] = "Use glpat-0123456789".into());
    let done = s.update();
    let named: BTreeSet<&str> = done["copy"]["secrets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t.as_str().unwrap())
        .collect();
    // A title that holds a secret would show it.
    assert_eq!(named, ["OutOfMemoryError", "page 4589160"].into());
    assert!(!done.to_string().contains("glpat-"), "{done}");
    assert_eq!(s.pages().len(), 3);

    // A search line an AI wrote can hold one too.
    let lines = current(&s.h).join("search-lines.jsonl");
    let page = snapshot(&current(&s.h));
    let page = page.keys().find(|k| k.contains("30740239")).unwrap();
    let line =
        json!({ "page": page, "version": "", "phrases": [], "words": ["AKIAIOSFODNN7EXAMPLE"] });
    std::fs::write(&lines, format!("{line}\n")).unwrap();
    s.update();
    assert_eq!(s.pages(), [PARENT, "5604505"].map(str::to_string).into());
    let everything = git(&s.repo, &["log", "--all", "-p"]);
    for secret in ["Tulip-4417", "glpat-", "AKIA"] {
        assert!(!everything.contains(secret), "{secret} was published");
    }

    let before = s.published();
    let blind = fails(
        roj(&s.h, &s.dir, &s.wiki)
            .env("GITLEAKS_BLIND", "1")
            .args(["wiki", "update"]),
    );
    assert!(
        blind.1.to_string().contains("nothing is copied"),
        "{blind:?}"
    );
    let missing = fails(
        roj(&s.h, &s.dir, &s.wiki)
            .env("PATH", path_with_git(wiki_dir()))
            .args(["wiki", "update"]),
    );
    assert!(
        missing
            .1
            .to_string()
            .contains("without it nothing is copied"),
        "{missing:?}"
    );
    assert_eq!(s.published(), before);
}

/// Checks: "a finding leaves the page out": the scanner never sees a page that cannot be written,
/// so its title is not shown either.
#[test]
fn a_page_that_cannot_be_written_is_named_by_its_number() {
    let s = setup();
    s.wiki.change(PLUGIN, |p| {
        p["title"] = "Use glpat-0123456789".into();
        p["body"]["storage"]["value"] = "<p>Cut off here</p><!-- glpat-0123456789".into();
    });
    let done = s.update();
    let named = "page 4589160: its text is not what Confluence stores";
    assert_eq!(done["copy"]["unreadable"], json!([named]));
    assert!(!done.to_string().contains("glpat-"), "{done}");
    assert_eq!(s.pages().len(), 4);
}

/// Checks: "a search line per page" stays with its page, also when the page gets a new title,
/// and goes when the page goes.
#[test]
fn search_lines_go_along_with_their_pages() {
    let s = setup();
    s.update();
    let names: Vec<String> = s.published().into_iter().map(|(n, _)| n).collect();
    let mut lines = String::new();
    for name in names.iter().filter(|n| n.starts_with("MAVEN/")) {
        let words = [format!("words of {name}")];
        let line = json!({ "page": name, "version": "", "phrases": [], "words": words });
        writeln!(lines, "{line}").unwrap();
    }
    std::fs::write(current(&s.h).join("search-lines.jsonl"), lines).unwrap();
    s.wiki.change(MEMORY, |p| {
        p["title"] = "Out of memory".into();
        p["version"]["number"] = 11.into();
    });
    s.wiki.change(PLUGIN, restrict);
    s.update();
    let published = s.published();
    let (_, lines) = published
        .iter()
        .find(|(n, _)| n == "search-lines.jsonl")
        .unwrap();
    let lines: Vec<Value> = lines
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 4, "{lines:?}");
    let renamed = lines
        .iter()
        .find(|l| l["page"] == format!("MAVEN/{MEMORY}-out-of-memory.md"));
    let words = renamed.unwrap()["words"][0].as_str().unwrap();
    assert_eq!(
        words,
        format!("words of MAVEN/{MEMORY}-outofmemoryerror.md")
    );
}

/// A line for every page that needs one, with this word, as an AI hands them in.
fn lines_due(s: &Setup, word: &str) -> String {
    let next = s.run(&["wiki", "lines", "next", "maven", "--yes"]);
    let shown = next["show"].as_array().unwrap();
    let line = |p: &Value| json!({ "page": p["page"], "version": p["version"], "phrases": [], "words": [word] });
    shown.iter().map(|p| line(p).to_string() + "\n").collect()
}

fn save(s: &Setup, lines: String) -> Value {
    let mut cmd = roj(&s.h, &s.dir, &s.wiki);
    ok_json(cmd.args(["wiki", "lines", "save"]).write_stdin(lines))
}

/// Source: ADR-0048, "An AI was paid to write the lines", "two commands at once lose none", and
/// they go "where the private repository goes and no other computer pays for it again". One line
/// is saved while an update reads the wiki, and one before an update that then fails.
#[test]
fn a_line_saved_during_or_between_updates_is_kept_and_published() {
    let s = setup();
    let first = s.update();
    assert_eq!(first["lines"], 0, "{first}");
    let page = |s: &Setup, word: &str| {
        let hits = s.run(&["wiki", "search", word])["hits"].clone();
        hits.as_array().unwrap().len()
    };
    write(&s.wiki.0, "meanwhile-input", &lines_due(&s, "axolotl"));
    let program = path_arg(Path::new(env!("CARGO_BIN_EXE_roj")));
    let command = format!("{program}\nwiki\nlines\nsave\n--profile\nwork");
    write(&s.wiki.0, "meanwhile", &command);
    assert_eq!(s.update()["lines"], 5);
    assert_eq!(page(&s, "axolotl"), 5);
    assert!(!text_of(&s.published()).contains("axolotl"));

    // Another computer gets them once they are published, though no page changed.
    assert_eq!(s.update()["changed"], 0);
    let (h2, dir2) = home(&s.wiki, &s.repo);
    assert_eq!(update(&h2, &dir2, &s.wiki)["lines"], 5);

    // It publishes a newer copy; this one's own new line outlives an update that takes that
    // copy over and then fails.
    s.wiki.say(MEMORY, "<p>Also true of Java 8.</p>");
    s.update();
    assert_eq!(save(&s, lines_due(&s, "quokka"))["saved"], 1);
    s.age(1);
    update(&h2, &dir2, &s.wiki);
    s.wiki.asked();
    write(&s.wiki.0, "fault", "0 signed-out");
    s.refused();
    std::fs::remove_file(s.wiki.0.join("fault")).unwrap();
    assert_eq!(page(&s, "quokka"), 1);
    assert_eq!(s.update()["lines"], 5);
    assert!(text_of(&s.published()).contains("quokka"));
}

/// Source: ADR-0048's first yes, which names what the lines cost: none are asked for while no
/// search would read them.
#[test]
fn no_lines_are_asked_for_a_space_no_search_reads() {
    let s = setup();
    let next = ["wiki", "lines", "next", "maven", "--yes"];
    let said = refused(&s.h, &s.dir, &s.wiki, &next);
    assert!(said.contains("maven was not copied yet"), "{said}");
    s.update();
    s.age(46);
    let said = refused(&s.h, &s.dir, &s.wiki, &next);
    assert!(said.contains("roj wiki update maven"), "{said}");
}

fn commit_in(repo: &Path, base: &Path, branch: &str, file: &str, text: &str) {
    let clone = base.join("someone");
    git(base, &["clone", "-q", &path_arg(repo), "someone"]);
    git(&clone, &["checkout", "-q", "-B", branch]);
    write(&clone, file, text);
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-q", "-m", "their own work"]);
    git(&clone, &["push", "-q", "origin", branch]);
    std::fs::remove_dir_all(clone).unwrap();
}

/// Checks: "Roj writes only to a repository that is empty or carries its marker".
#[test]
fn a_repository_that_is_not_this_copy_is_left_as_it_is() {
    let marker = "made_by = \"roj wiki update\"\nformat = 1\nspace = \"OTHER\"\nsite = \"https://wiki.example.com\"\nupdated = \"2026-12-01T00:00:00Z\"\npages = 0\n";
    for (branch, file, text) in [
        ("main", "README.md", "# My notes\n"),
        ("notes", "README.md", "# My notes\n"),
        ("main", "roj-wiki.toml", "space = \"MAVEN\"\n"),
        ("main", "roj-wiki.toml", marker),
    ] {
        let s = setup();
        commit_in(&s.repo, s.base.path(), branch, file, text);
        let before = git(&s.repo, &["for-each-ref"]);
        let said = s.refused();
        assert!(
            said.contains("so it is left as it is"),
            "{branch} {file}: {said}"
        );
        assert_eq!(git(&s.repo, &["for-each-ref"]), before, "{branch} {file}");
        assert!(
            s.doctor()
                .contains("its last update failed: the repository holds")
        );
        // It was refused before one page's text was asked for.
        assert_eq!(s.wiki.asked(), Vec::<String>::new());
    }
}

/// Checks: "replaced with a lease": a commit that arrives while this computer reads the wiki is
/// never lost, whoever made it.
#[test]
fn a_commit_that_arrives_meanwhile_stays() {
    let s = setup();
    s.update();
    let ours = git(&s.repo, &["rev-parse", "main"]);
    let base = s.base.path();
    git(base, &["init", "-q", "--bare", "elsewhere.git"]);
    let elsewhere = base.join("elsewhere.git");
    commit_in(&elsewhere, base, "main", "README.md", "their work\n");
    let theirs = git(&elsewhere, &["rev-parse", "main"]);
    let push = format!(
        "git\n-C\n{}\npush\n-q\n--force\n{}\nmain:main",
        path_arg(&elsewhere),
        path_arg(&s.repo)
    );
    write(&s.wiki.0, "meanwhile", &push);
    s.wiki.say(MEMORY, "<p>New.</p>");
    let said = s.refused();
    assert!(said.contains("updated the repository meanwhile"), "{said}");
    assert_eq!(git(&s.repo, &["rev-parse", "main"]), theirs);
    let here = std::fs::read_to_string(s.h.data().join("wiki-copies/work/maven/current"));
    assert_eq!(here.unwrap(), ours);
}

/// Checks: "a second or reset computer gets the copy back from the repository", also while the
/// wiki does not answer.
#[test]
fn another_computer_gets_the_copy_from_the_repository() {
    let s = setup();
    s.update();
    s.wiki.asked();
    let (h2, dir2) = home(&s.wiki, &s.repo);
    let done = update(&h2, &dir2, &s.wiki);
    assert_eq!([&done["added"], &done["copy"]["read"]], [0, 0], "{done}");
    let page = |hit: &Value| hit["hits"][0]["page_id"].clone();
    let need = ["wiki", "search", NEED];
    assert_eq!(page(&run(&h2, &dir2, &s.wiki, &need)), MEMORY);

    s.wiki.asked();
    write(&s.wiki.0, "fault", "0 signed-out");
    let (h3, dir3) = home(&s.wiki, &s.repo);
    refused(&h3, &dir3, &s.wiki, &["wiki", "update"]);
    assert_eq!(page(&run(&h3, &dir3, &s.wiki, &need)), MEMORY);
}

/// A server that answers every request the same way, until the test ends.
fn server(answer: &'static str) -> String {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    format!("http://{address}/team/copy.git")
}

/// Checks: "never to one that answers without a sign-in".
#[test]
fn a_repository_anyone_can_read_is_refused() {
    let base = tempfile::tempdir().unwrap();
    let wiki = Wiki::new(base.path());
    let public = server(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
    );
    let private = server(
        "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"git\"\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
    );
    let broken = server(
        "HTTP/1.1 500 Internal Server Error\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
    );
    // As a server does when Roj asks the wrong address of a repository that anyone can read.
    let elsewhere =
        server("HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    for (address, public_said, refused_said) in [
        (elsewhere, false, true),
        (public, true, false),
        (private, false, false),
        (broken, false, true),
    ] {
        let (h, dir) = home(&wiki, Path::new(&address));
        let said = refused(&h, &dir, &wiki, &["wiki", "update"]);
        assert_eq!(
            said.contains("answers without a sign-in, so"),
            public_said,
            "{said}"
        );
        assert_eq!(said.contains("cannot tell whether"), refused_said, "{said}");
        assert_eq!(wiki.asked(), Vec::<String>::new());
    }
}

/// The user's request: a "separate work bitbucket so it's private". A server that asks for a
/// sign-in is the only place an update can go besides a folder.
#[test]
fn a_private_repository_on_a_server_takes_each_update_until_anyone_can_read_it() {
    let base = tempfile::tempdir().unwrap();
    let wiki = Wiki::new(base.path());
    let repo = base.path().join("copy.git");
    git(base.path(), &["init", "-q", "--bare", "copy.git"]);
    let server = GitServer::start(base.path());
    let settings = server.sign_in(base.path());
    let (h, dir) = home(&wiki, Path::new(&server.address("copy.git")));
    let update = || {
        let mut cmd = roj(&h, &dir, &wiki);
        cmd.env("GIT_CONFIG_GLOBAL", &settings)
            .args(["wiki", "update", "maven"]);
        cmd
    };
    let commits = || git(&repo, &["rev-list", "--count", "--all"]);

    assert_eq!(ok_json(&mut update())["wikis"][0]["added"], 5);
    assert_eq!((published(&repo).len(), commits()), (8, "1".into()));
    wiki.say(MEMORY, "<p>Quokka words.</p>");
    let second = ok_json(&mut update());
    assert_eq!(second["wikis"][0]["changed"], 1, "{second}");
    assert!(text_of(&published(&repo)).contains("Quokka words."));
    assert_eq!(commits(), "1");

    let before = git(&repo, &["for-each-ref"]);
    server.let_anyone_read();
    wiki.say(MEMORY, "<p>Numbat words.</p>");
    let said = fails(&mut update()).1.to_string();
    assert!(said.contains("answers without a sign-in, so"), "{said}");
    assert_eq!(git(&repo, &["for-each-ref"]), before);
}

/// Checks: "/roj offers an update after 7 days and stops using a copy past 45", and then "the
/// plan is the one 1.3.0 makes", as it is with no fit.
#[test]
fn an_old_copy_is_offered_for_an_update_and_then_not_searched() {
    let s = setup();
    let route = ["route", "--kind", "bug", NEED];
    let plan = |s: &Setup, args: &[&str]| {
        let mut routed = s.run(args);
        let wiki = routed.as_object_mut().unwrap().remove("wiki");
        (routed, wiki.unwrap_or_default())
    };
    let (before, never) = plan(&s, &route);
    assert_eq!(never["offers"][0]["days"], Value::Null, "{never}");
    assert_ne!(never["offers"], Value::Null, "{never}");
    s.update();
    let (with, _) = plan(&s, &route);
    assert_eq!(with["playbook"], before["playbook"]);
    for (days, offered, searched) in [
        (7, false, true),
        (8, true, true),
        (45, true, true),
        (46, true, false),
    ] {
        s.age(days);
        let (plan, wiki) = plan(&s, &route);
        let offer = &wiki["offers"][0];
        assert_eq!(offer.is_object(), offered, "{days}: {wiki}");
        if offered {
            assert_eq!(
                [&offer["days"], &offer["searched"]],
                [&json!(days), &json!(searched)]
            );
        }
        assert_eq!(wiki["hits"][0].is_object(), searched, "{days}: {wiki}");
        // Past the last day even the next step is the one a computer with no wiki is given.
        let same = if searched { &with } else { &before };
        assert_eq!(&plan, same, "{days}");
        assert_eq!(s.doctor().contains("was copied"), offered, "{days}");
    }
    let page = format!("maven:MAVEN/{MEMORY}-outofmemoryerror.md");
    for args in [["wiki", "search", NEED], ["wiki", "read", &page]] {
        let said = refused(&s.h, &s.dir, &s.wiki, &args);
        assert!(said.contains("roj wiki update maven"), "{said}");
        assert!(said.contains("46 days ago"), "{said}");
    }
    s.age(45);
    s.run(&["wiki", "read", &page]);

    let nothing = ["route", "--kind", "bug", "quokka xylophone"];
    let (no_fit, wiki) = plan(&s, &nothing);
    assert_eq!(wiki["hits"], json!([]));
    s.run(&["wiki", "remove", "maven"]);
    let (without, wiki) = plan(&s, &nothing);
    assert_eq!((no_fit, wiki), (without, Value::Null));
    assert_eq!(plan(&s, &route), (before, Value::Null));
}

/// Rule: "no page text, title or link reaches the journal, a sync repository or a project".
/// Checks: "`roj wiki remove` deletes the copy on the computer", and the repository stays.
#[test]
fn the_copy_leaves_no_trace_elsewhere_and_goes_when_it_is_removed() {
    let s = setup();
    let project = snapshot(&s.dir);
    s.update();
    s.run(&["route", "--kind", "bug", NEED]);
    let page = s.run(&["wiki", "search", NEED])["hits"][0]["page"].clone();
    s.run(&["wiki", "read", page.as_str().unwrap()]);
    let load = [
        "load",
        "pack/systematic-debugging",
        "--need",
        "a failed build",
    ];
    let id = s.run(&load)["run"].clone();
    let id = id.as_str().unwrap();
    s.run(&["done", "--run", id, "--outcome", "done", "--wiki", "hit"]);
    let kept = || {
        [s.h.data(), s.h.config()]
            .iter()
            .flat_map(|at| snapshot(at))
            .filter_map(|(name, bytes)| Some((name, bytes?)))
            .map(|(name, bytes)| (name, String::from_utf8_lossy(&bytes).into_owned()))
            .collect::<Vec<_>>()
    };
    let words = [
        "PermGen",
        "MAVEN_OPTS",
        "OutOfMemoryError",
        "wiki.example.com",
    ];
    for (name, text) in kept() {
        let own = name.starts_with("wiki/") || name.starts_with("wiki-copies/");
        for word in words {
            assert!(own || !text.contains(word), "{name} keeps {word}");
        }
    }
    assert_unchanged(&project, &snapshot(&s.dir));

    let before = s.published();
    s.run(&["wiki", "remove", "maven"]);
    for (name, text) in kept() {
        assert!(!words.iter().any(|w| text.contains(w)), "{name} is left");
    }
    assert!(!s.h.data().join("wiki-copies/work/maven").exists());
    assert_eq!(s.published(), before);
}

/// Rule: the plan's "Never copied: ... personal spaces", and "Roj keeps no token".
#[test]
fn a_personal_space_and_an_address_with_a_token_are_refused() {
    let s = setup();
    let config = snapshot(&s.h.config());
    for (space, repo) in [
        ("~quirine", "https://git.example.com/copy.git"),
        ("OPS) or (space=HR", "https://git.example.com/copy.git"),
        ("OPS", "https://me:hunter2@git.example.com/copy.git"),
        ("OPS", "--upload-pack=touch"),
    ] {
        let add = format!("--space={space}");
        let repo = format!("--repo={repo}");
        let args = ["wiki", "add", "ops", &add, &repo, "--tool", "confluence"];
        let said = refused(&s.h, &s.dir, &s.wiki, &args);
        assert!(!said.contains("hunter2"), "{said}");
    }
    assert_unchanged(&config, &snapshot(&s.h.config()));

    // A space the wiki itself calls personal, whatever its key looks like.
    let space = json!({ "key": "MAVEN", "type": "personal", "_links": { "base": "https://wiki.example.com" } });
    write(&s.wiki.0, "space.json", &space.to_string());
    let said = s.refused();
    assert!(said.contains("personal space"), "{said}");
    assert_eq!(git(&s.repo, &["for-each-ref"]), "");
}

/// A bug this fixes: a space has no folder in the settings, so comparing folders took a second
/// `add` with another space for the same one, and the next update copied the old one.
#[test]
fn a_name_that_is_a_space_already_takes_no_other_space_repository_or_tool() {
    let s = setup();
    let other = ["tool", "add", "git", "--use", "Read our other wiki"];
    s.run(&[&other[..], &["--outside"]].concat());
    let config = snapshot(&s.h.config());
    let repo = path_arg(&s.repo);
    let add = |space: &str, repo: &str, tool: &str| {
        let args = ["wiki", "add", "maven", "--space", space, "--repo", repo];
        [&args[..], &["--tool", tool]].concat().join("\n")
    };
    for changed in [
        add("OPS", &repo, "confluence"),
        add("MAVEN", "https://git.example.com/other.git", "confluence"),
        add("MAVEN", &repo, "git"),
    ] {
        let args: Vec<&str> = changed.lines().collect();
        let said = refused(&s.h, &s.dir, &s.wiki, &args);
        assert!(said.contains("already a copy of space MAVEN"), "{said}");
        assert!(said.contains("roj wiki remove maven"), "{said}");
    }
    let same = add_space(&s.h, &s.dir, &s.wiki, &s.repo);
    assert_eq!(same["already"], true, "no other wiki");
    assert_unchanged(&config, &snapshot(&s.h.config()));
}
