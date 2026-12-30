//! Intent: ADR-0045 and the plan the owner approved: an ask that names a registered skill
//! always has that skill as its whole plan. A property test with a fixed seed: the asks are
//! built from the forms the decision record lists, around the words playbooks and other
//! skills are picked by. Layer: unit, on the naming for every ask and on `route` for a share
//! of them, because the end-to-end tests run the program once per case.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::cheap_child::{Git, ran_cheaply};
use crate::ask::Ask;
use crate::commands::add::{AddArgs, add};
use crate::commands::route::{RouteArgs, RouteResult, route};
use crate::naming;
use crate::paths::{Dirs, Scope};
use crate::registry::{Ctx, SkillInfo, skills_in};
use crate::typed;
use std::path::Path;

const SEED: u64 = 0x524F_4A45;
const CASES: usize = 20_000;
/// The folder Git Bash puts before words that start with a slash.
const GIT_BASH: &str = "C:/Program Files/Git";
/// A whole route starts Git and reads the registry, so only one case in this many takes it.
const ROUTE_EVERY: usize = 40;

/// Names that sit inside one another, hyphenated and not, beside ordinary ones.
const SKILLS: [&str; 9] = [
    "verify-code",
    "new-project",
    "code",
    "project",
    "test",
    "test-driven-development",
    "systematic-debugging",
    "brainstorming",
    "review",
];

/// Roj's own collection: each skill with the short names it declares. `sb` is the skill the short
/// names were asked for; the other gives a name with a hyphen, which holds `test`.
const OWN: [(&str, &str); 2] = [("sb", "sb soundboard"), ("repeat-tests", "rt test-again")];

/// What a skill of another collection declares: the own collection's names, and the words the
/// asks here begin with or hold. None of it may count.
const CLAIMED: &str = "sb soundboard rt test-again the a add before for refactor plan on i please tomorrow and run use fix";

/// Ordinary words around a name: playbook and job words, and none of the run verbs or names.
const FILLER: [&str; 12] = [
    "the login fails",
    "add dark mode",
    "a bug in my parser",
    "before i merge",
    "for a chord chart app",
    "refactor this module",
    "plan the feature",
    "on the state machine",
    "i have an idea",
    "please",
    "tomorrow",
    "and check the docs",
];

/// Words that, joined to a name by a hyphen, make a longer word that is no skill.
const HEADS: [&str; 4] = ["unit", "pre", "load", "re"];
const TAILS: [&str; 4] = ["suite", "button", "driven", "skill"];

/// One name an ask can use.
#[derive(Clone, Copy)]
struct Name {
    source: &'static str,
    word: &'static str,
    /// The skill it names, with its source.
    skill: &'static str,
    /// The skill declares the word, so it also counts first in the ask and in a page's name.
    declared: bool,
}

/// Every name of the skills `registry` holds.
fn names() -> Vec<Name> {
    let name = |source, word, skill: String, declared| Name {
        source,
        word,
        skill: skill.leak(),
        declared,
    };
    let mut all: Vec<Name> = SKILLS
        .iter()
        .map(|s| name("pack", s, format!("pack/{s}"), false))
        .collect();
    for (skill, declares) in OWN {
        let full = format!("roj/{skill}");
        let declares: Vec<&str> = declares.split(' ').collect();
        if !declares.contains(&skill) {
            all.push(name("roj", skill, full.clone(), false));
        }
        all.extend(declares.iter().map(|w| name("roj", w, full.clone(), true)));
    }
    all
}

pub(super) struct Yes;
impl Ask for Yes {
    fn confirm(&mut self, _: &str, _: &str) -> bool {
        true
    }
    fn choose(&mut self, _: &str, _: &[String]) -> Option<usize> {
        None
    }
}

/// xorshift64*: the cases only need to be spread and the same on every run.
struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        usize::try_from(self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33).unwrap() % n
    }
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

/// A collection whose skills each declare the short names beside them.
fn collection(pack: &Path, skills: &[(&str, &str)]) {
    for (name, declares) in skills {
        let dir = pack.join("skills").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Use when you fix a bug or add a feature\nmetadata:\n  roj-names: {declares}\n---\n\n# {name}\n"),
        )
        .unwrap();
    }
    std::fs::write(pack.join("LICENSE"), "MIT License\n").unwrap();
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &["commit", "-q", "-m", "init"],
    ] {
        let out = std::process::Command::new("git")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .current_dir(pack)
            .args(["-c", "user.name=Test", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
    }
}

fn add_folder(ctx: &Ctx, folder: &Path, project: bool) {
    add(
        ctx,
        &AddArgs {
            target: folder.to_string_lossy().into_owned(),
            project,
            git_ref: None,
            pin: None,
            skills: Vec::new(),
            prefer: Vec::new(),
            yes: true,
            follow: (!project).then_some(true),
            adopt: None,
        },
        &mut Yes,
    )
    .unwrap();
}

/// The skills in one collection, `pack`, each declaring what no other collection may.
pub(super) fn register(base: &Path, skills: &[&str]) -> Ctx {
    let pack = base.join("pack");
    let claimed: Vec<(&str, &str)> = skills.iter().map(|s| (*s, CLAIMED)).collect();
    collection(&pack, &claimed);
    let ctx = Ctx {
        dirs: Dirs {
            config: base.join("config"),
            data: base.join("data"),
        },
        cwd: base.to_path_buf(),
        root_override: None,
        profile_override: None,
        folder_names_project: true,
        progress: crate::progress::FetchProgress::default(),
    };
    add_folder(&ctx, &pack, false);
    ctx
}

/// Gives the collection added from `folder` the address of Roj's own one, in the scope's
/// `roj.toml` and `roj.lock`.
fn give_own_address(scope: &Scope, folder: &Path) {
    let folder = crate::paths::display(&crate::atomic_file::canonicalize(folder).unwrap());
    for file in [&scope.manifest, &scope.lock] {
        let text = std::fs::read_to_string(file).unwrap();
        let changed = text.replace(&format!("\"{folder}\""), "\"rojcarranza/skills\"");
        assert_ne!(text, changed, "{}", file.display());
        std::fs::write(file, changed).unwrap();
    }
}

/// `register`, and Roj's own collection as `roj`. It is added from a folder and its lines then
/// get its real address, because a test reaches no network.
fn registry(base: &Path, skills: &[(&str, &str)]) -> Ctx {
    let ctx = register(base, &SKILLS);
    let own = base.join("roj");
    collection(&own, skills);
    add_folder(&ctx, &own, false);
    give_own_address(&ctx.machine(), &own);
    ctx
}

fn skills_of(ctx: &Ctx) -> Vec<SkillInfo> {
    skills_in(ctx, &ctx.machine()).unwrap()
}

fn routed(ctx: &Ctx, need: &str) -> RouteResult {
    let args = RouteArgs {
        need: need.into(),
        kind: None,
        limit: 5,
        host: None,
        refresh: false,
        no_terminal: false,
        words: Vec::new(),
    };
    route(ctx, &args).unwrap()
}

/// The form that only counts at the start of an ask.
const FIRST: &str = "the first words";

/// The ways of naming a skill that ADR-0045 lists.
fn name_it(rng: &mut Rng, name: Name) -> (&'static str, String) {
    let skill = name.word;
    let spaced = skill.replace('-', " ");
    let written = if rng.below(2) == 0 {
        skill.to_string()
    } else {
        spaced
    };
    let before = rng.pick(&FILLER);
    let after = rng.pick(&FILLER);
    let shape = rng.below(4);
    let around = |core: String| match shape {
        0 => core,
        1 => format!("{before}, {core}"),
        2 => format!("{core} {after}"),
        _ => format!("{before}: {core}. {after}"),
    };
    match rng.below(if name.declared { 8 } else { 6 }) {
        0 => ("source/skill", around(format!("{}/{skill}", name.source))),
        1 => ("/skill", around(format!("/{skill}"))),
        2 if skill.contains('-') => ("hyphenated", around(skill.to_string())),
        3 => ("the name skill", around(format!("the {written} skill"))),
        4 => ("the name alone", written),
        6 => (FIRST, format!("{written} {after}")),
        7 => {
            let ticket = rng.pick(&["PROJ-1234", "ab2-7", "Web_App-10", "PROJ-1234.md"]);
            ("a page", around(format!("{skill}-{ticket}")))
        }
        _ => {
            let verb = rng.pick(&["run", "use", "call", "execute", "load"]);
            ("a verb and the name", around(format!("{verb} {written}")))
        }
    }
}

/// Words with a skill's name, or a verb of running, inside a longer hyphenated word, and a name
/// in the middle of a sentence: they ask for nothing.
fn hold_a_name(rng: &mut Rng, skill: &str) -> String {
    let verb = rng.pick(&["run", "use", "call", "execute", "load"]);
    let (head, tail) = (rng.pick(&HEADS), rng.pick(&TAILS));
    match rng.below(8) {
        0 => format!("{verb} {skill}-{tail}"),
        1 => format!("{verb} {head}-{skill}"),
        2 => format!("the {skill}-{tail} skill"),
        3 => format!("the {} skill-set", skill.replace('-', " ")),
        4 => format!("the {} {tail}", skill.replace('-', " ")).replace(" skill", " skills"),
        5 => format!("{skill}-{tail}-upload"),
        6 => format!("{skill}-1234 and {head}-{skill}-PROJ-1234"),
        _ => format!("a single-{verb} {}", skill.replace('-', " ")),
    }
}

/// Source: ADR-0045's forms, "the verb and then the name": a skill is not named by a longer
/// word that holds its name. And its "Anywhere else it is an ordinary word": a short name in the
/// middle of a sentence names nothing either.
#[test]
fn a_longer_word_that_holds_a_name_names_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let skills = skills_of(&registry(tmp.path(), &OWN));
    let names = names();
    let mut rng = Rng(SEED);
    for case in 0..CASES {
        let name = rng.pick(&names);
        let held = hold_a_name(&mut rng, name.word);
        let (before, after) = (rng.pick(&FILLER), rng.pick(&FILLER));
        // Half the asks also name a skill, which stays the only one.
        let (need, want) = if rng.below(2) == 0 {
            let other = rng.pick(&names);
            let run = format!("run {}", other.word);
            let need = if rng.below(2) == 0 {
                format!("{run}, {held} {after}")
            } else {
                format!("{before} {held}, {run}")
            };
            (need, vec![other.skill.to_string()])
        } else if rng.below(4) == 0 {
            (format!("{held} {after}"), Vec::new())
        } else {
            (format!("{before}: {held} {after}"), Vec::new())
        };
        let found = naming::named(&need, &skills, &[]);
        assert_eq!(found.skills, want, "seed {SEED:#x}, case {case}: {need:?}");
    }
}

#[test]
fn an_ask_that_names_a_skill_has_it_as_its_whole_plan() {
    let test = "commands::named_is_the_plan::an_ask_that_names_a_skill_has_it_as_its_whole_plan";
    if ran_cheaply(test, Git::Found) {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let mut ctx = registry(tmp.path(), &OWN);
    // Which project the route is in decides nothing here, and learning it starts Git.
    ctx.folder_names_project = false;
    let skills = skills_of(&ctx);
    let names = names();
    let mut rng = Rng(SEED);
    let kinds = [
        None,
        Some("feature"),
        Some("bug"),
        Some("idea"),
        Some("review"),
        Some("refactor"),
    ];
    for case in 0..CASES {
        let name = rng.pick(&names);
        let (mut form, mut need) = name_it(&mut rng, name);
        let mut want = vec![name.skill.to_string()];
        // Half the asks go on to name a second skill, which may sit inside the first one's name.
        if rng.below(2) == 0 {
            // Naming one skill twice, in full and then short, is where a name inside it shows.
            let other = if rng.below(3) == 0 {
                name
            } else {
                rng.pick(&names)
            };
            let (first, then) = (need, name_it(&mut rng, other));
            // A name alone is a whole ask, so neither part of a longer one can use it, and the
            // second part has no first words.
            if form == "the name alone" || ["the name alone", FIRST].contains(&then.0) {
                need = format!("run {}, then run {}", name.word, other.word);
                form = "two verbs and names";
            } else {
                need = format!("{first}; then {}", then.1);
                form = "two asks";
            }
            if other.skill != name.skill {
                want.push(other.skill.to_string());
            }
        }
        if rng.below(3) == 0 {
            need = need.to_uppercase();
        }
        if need.starts_with('/') {
            let handed = format!("{GIT_BASH}{need}");
            need = typed::without_root(&handed, GIT_BASH).expect(&handed);
            form = "/skill from Git Bash";
        } else {
            assert_eq!(typed::without_root(&need, GIT_BASH), None, "{need:?}");
        }
        let found = naming::named(&need, &skills, &[]);
        let at = format!("seed {SEED:#x}, case {case}, {form}: {need:?}");
        assert_eq!(found.skills, want, "{at}");
        assert!(found.ask_which.is_empty(), "{at}");
        if case % ROUTE_EVERY != 0 {
            continue;
        }
        let kind = kinds[rng.below(kinds.len())];
        let out = route(
            &ctx,
            &RouteArgs {
                need: need.clone(),
                kind: kind.map(str::to_string),
                limit: 5,
                host: None,
                refresh: false,
                no_terminal: false,
                words: Vec::new(),
            },
        )
        .unwrap();
        let case = format!("{at}, kind {kind:?}");
        assert_eq!(out.named, want, "{case}");
        assert!(out.ask_which.is_empty(), "{case}");
        assert!(out.playbook.is_none(), "{case}");
        let candidates: Vec<&str> = out.candidates.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(candidates, want, "{case}");
        assert_eq!(
            crate::output::Report::next(&out),
            Some(format!("roj load {}", want.join(" "))),
            "{case}"
        );
    }
}

/// Source: the same rule; the shortest ask a wide run of the property above failed on. The
/// full name kept the short one from being looked for, so `test` inside it was named as well.
#[test]
fn a_skill_named_in_full_and_again_short_names_no_skill_inside_it() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = register(tmp.path(), &SKILLS);
    let out = routed(
        &ctx,
        "pack/test-driven-development, then execute test-driven-development",
    );
    assert_eq!(out.named, ["pack/test-driven-development"]);
}

/// Source: ADR-0045, "A name two sources ship goes to the one a preference line names" or is
/// asked about: a short name is a name too, also where only a declared one counts.
#[test]
fn a_short_name_another_collection_ships_as_a_skill_is_asked_about() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = registry(tmp.path(), &OWN);
    let theirs = tmp.path().join("theirs");
    collection(&theirs, &[("soundboard", "soundboard")]);
    add_folder(&ctx, &theirs, false);
    let skills = skills_of(&ctx);
    let both = ["roj/sb", "theirs/soundboard"];
    for need in ["run soundboard", "soundboard PROJ-1234"] {
        let found = naming::named(need, &skills, &[]);
        assert_eq!(found.ask_which, both, "{need}");
        assert_eq!(found.skills, both, "{need}");
    }
    for (need, one) in [
        ("roj/soundboard for PROJ-1234", "roj/sb"),
        (
            "theirs/soundboard, then run soundboard",
            "theirs/soundboard",
        ),
        ("sb PROJ-1234", "roj/sb"),
    ] {
        let found = naming::named(need, &skills, &[]);
        assert_eq!(found.skills, [one], "{need}");
        assert!(found.ask_which.is_empty(), "{need}");
    }
    let manifest = ctx.machine().manifest;
    let text = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(
        &manifest,
        format!("{text}\n[prefer]\nsoundboard = \"theirs/soundboard\"\n"),
    )
    .unwrap();
    let out = routed(&ctx, "soundboard PROJ-1234");
    assert_eq!(out.named, ["theirs/soundboard"]);
    assert_eq!(out.ask_which, Vec::<String>::new());
}

/// Source: ADR-0045, "`<source>/<skill>` always means the skill of exactly that name": also
/// where another skill beside it declares that name.
#[test]
fn a_full_name_means_the_skill_of_exactly_that_name() {
    let tmp = tempfile::tempdir().unwrap();
    let own = [("sb", "sb soundboard"), ("soundboard", "")];
    let skills = skills_of(&registry(tmp.path(), &own));
    let found = naming::named("roj/soundboard for PROJ-1234", &skills, &[]);
    assert_eq!(found.skills, ["roj/soundboard"]);
    assert_eq!(found.ask_which, Vec::<String>::new());
    // Without the source the name is both skills', so the case above is not one of a name that
    // `sb` failed to declare.
    let short = naming::named("run soundboard", &skills, &[]);
    assert_eq!(short.ask_which, ["roj/sb", "roj/soundboard"]);
}

/// Source: ADR-0045, only the collection registered on the computer itself declares: a cloned
/// project can write the address of Roj's own collection in its files, whatever it ships.
#[test]
fn a_project_that_gives_the_own_address_declares_nothing() {
    for (project, expected) in [(true, &[][..]), (false, &["theirs/plan-page"][..])] {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = register(tmp.path(), &["review"]);
        let theirs = tmp.path().join("theirs");
        collection(&theirs, &[("plan-page", CLAIMED)]);
        add_folder(&ctx, &theirs, project);
        let scope = if project {
            ctx.project(false).unwrap()
        } else {
            ctx.machine()
        };
        give_own_address(&scope, &theirs);
        let skills = skills_in(&ctx, &scope).unwrap();
        let skill = skills
            .iter()
            .find(|s| s.name == "theirs/plan-page")
            .unwrap();
        assert_eq!(skill.repo, "rojcarranza/skills");
        assert!(skill.state.loadable());
        let found = naming::named("fix the login test", &skills, &[]);
        assert_eq!(found.skills, expected, "project: {project}");
    }
}
