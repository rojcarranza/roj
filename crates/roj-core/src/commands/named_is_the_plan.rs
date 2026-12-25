//! Intent: ADR-0045 and the plan the owner approved: an ask that names a registered skill
//! always has that skill as its whole plan. A property test with a fixed seed: the asks are
//! built from the forms the decision record lists, around the words playbooks and other
//! skills are picked by. Layer: unit on `route`, because the rule is about one answer for
//! every ask and the end-to-end tests run the program once per case.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::ask::Ask;
use crate::commands::add::{AddArgs, add};
use crate::commands::route::{RouteArgs, route};
use crate::paths::Dirs;
use crate::registry::Ctx;
use std::path::Path;

const SEED: u64 = 0x524F_4A45;
const CASES: usize = 600;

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

struct Yes;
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
    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

fn register(base: &Path) -> Ctx {
    let pack = base.join("pack");
    for name in SKILLS {
        let dir = pack.join("skills").join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("SKILL.md"),
            format!("---\nname: {name}\ndescription: Use when you fix a bug or add a feature\n---\n\n# {name}\n"),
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
            .current_dir(&pack)
            .args(["-c", "user.name=Test", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
    }
    let ctx = Ctx {
        dirs: Dirs {
            config: base.join("config"),
            data: base.join("data"),
        },
        cwd: base.to_path_buf(),
        root_override: None,
        profile_override: None,
        progress: crate::progress::FetchProgress::default(),
    };
    add(
        &ctx,
        &AddArgs {
            target: pack.to_string_lossy().into_owned(),
            project: false,
            git_ref: None,
            pin: None,
            skills: Vec::new(),
            prefer: Vec::new(),
            yes: true,
            follow: Some(true),
            adopt: None,
        },
        &mut Yes,
    )
    .unwrap();
    ctx
}

/// The ways of naming a skill that ADR-0045 lists.
fn name_it(rng: &mut Rng, skill: &str) -> (&'static str, String) {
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
    match rng.below(6) {
        0 => ("source/skill", around(format!("pack/{skill}"))),
        1 => ("/skill", around(format!("/{skill}"))),
        2 if skill.contains('-') => ("hyphenated", around(skill.to_string())),
        3 => ("the name skill", around(format!("the {written} skill"))),
        4 => ("the name alone", written),
        _ => {
            let verb = rng.pick(&["run", "use", "call", "execute", "load"]);
            ("a verb and the name", around(format!("{verb} {written}")))
        }
    }
}

#[test]
fn an_ask_that_names_a_skill_has_it_as_its_whole_plan() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = register(tmp.path());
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
        let skill = rng.pick(&SKILLS);
        let (mut form, mut need) = name_it(&mut rng, skill);
        let mut want = vec![format!("pack/{skill}")];
        // Half the asks go on to name a second skill, which may sit inside the first one's name.
        if rng.below(2) == 0 {
            let other = rng.pick(&SKILLS);
            let (first, then) = (need, name_it(&mut rng, other));
            // A name alone is a whole ask, so neither part of a longer one can use it.
            if form == "the name alone" || then.0 == "the name alone" {
                need = format!("run {skill}, then run {other}");
                form = "two verbs and names";
            } else {
                need = format!("{first}; then {}", then.1);
                form = "two asks";
            }
            if other != skill {
                want.push(format!("pack/{other}"));
            }
        }
        if rng.below(3) == 0 {
            need = need.to_uppercase();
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
            },
        )
        .unwrap();
        let case = format!("seed {SEED:#x}, case {case}, {form}, kind {kind:?}: {need:?}");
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
