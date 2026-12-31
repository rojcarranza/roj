//! Intent: issue #307, "loading a pack skill gives the agent all it needs to follow it": a skill
//! whose text calls another one brings that one, or the command that does.
//! The expected text is typed from what the fixtures' authors wrote.
//! Layer: integration, because each claim is about what `roj-core` makes of a collection that Git
//! brought.

use crate::support::{NO_GIT_SETTINGS, commit};
use roj_core::{
    AddArgs, Ask, Ctx, Format, LoadArgs, LoadResult, Output, RemoveArgs, Report, TryArgs, add,
    load, remove, try_skill,
};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

/// Fixture: `grill-me`, `grill-with-docs`, the first step of `retro` and the lines of `wayfinder`
/// on tickets that call a skill, each as it is at the starter pack's commit, and a first line of
/// the skills they call (MIT, Copyright (c) 2026 Matt Pocock).
const MATT: [(&str, &str); 7] = [
    ("domain-modeling/SKILL.md", "\n# Domain Modeling\n"),
    (
        "grill-me/SKILL.md",
        "\nCall the Skill tool with \"grilling\".\n",
    ),
    (
        "grill-with-docs/SKILL.md",
        "\nCall the Skill tool twice, for \"grilling\" and \"domain-modeling\".\n",
    ),
    (
        "grilling/SKILL.md",
        "\nInterview the user relentlessly until you reach a shared understanding.\n",
    ),
    (
        "retro/SKILL.md",
        "\n## Steps\n\n1. Call the Skill tool with `writing-for-agents` for the style guide to steering files.\n",
    ),
    (
        "wayfinder/SKILL.md",
        "
- **Prototype** (HITL): Call the Skill tool with \"prototype\". Links the prototype as an asset. Use when \"how should it look\" or \"how should it behave\" is the key question.
- **Grilling** (HITL): Conversation. The default case. Always call the Skill tool twice, for \"grilling\" and \"domain-modeling\".

1. **Name the destination.** Call the Skill tool twice, for \"grilling\" and \"domain-modeling\", to pin down what this map is finding its way to.
",
    ),
    ("writing-for-agents/SKILL.md", "\n# Writing for agents\n"),
];

/// Marks the child, which runs the test itself, and names its home.
const CHILD: &str = "INT_CALLED_SKILLS_HOME";

struct Yes;

impl Ask for Yes {
    fn confirm(&mut self, _: &str, _: &str) -> bool {
        true
    }

    fn choose(&mut self, _: &str, _: &[String]) -> Option<usize> {
        None
    }
}

/// Runs `body` in a scratch home that has the collection registered as `pack`. `test` is the path
/// of the calling test. `roj-core` learns its home from the environment, which a test cannot
/// change for itself without unsafe code, so the test starts itself again in a child process.
fn in_home(test: &str, body: impl FnOnce(&Path)) {
    if let Some(home) = std::env::var_os(CHILD) {
        let home = Path::new(&home);
        let pack = home.join("pack");
        std::fs::create_dir(&pack).unwrap();
        commit(&pack, &MATT);
        register(&pack.to_string_lossy().replace('\\', "/"));
        return body(home);
    }
    let home = tempfile::tempdir().unwrap();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([test, "--exact", "--nocapture"])
        .current_dir(home.path())
        .env(CHILD, home.path())
        .env("ROJ_HOME", home.path().join("roj-home"))
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .envs(NO_GIT_SETTINGS)
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("INFINITARY_AXI_KEY")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    print!("{said}");
    eprint!("{}", String::from_utf8_lossy(&out.stderr));
    // A path that names no test would otherwise pass with nothing run.
    assert!(
        out.status.success() && said.contains("test result: ok. 1 passed"),
        "{test} failed in its child process"
    );
}

/// Made anew for each command, as the program does.
fn ctx() -> Ctx {
    Ctx::new(None, None).unwrap()
}

fn register(target: &str) {
    let args = AddArgs {
        target: target.into(),
        project: false,
        git_ref: None,
        pin: None,
        skills: Vec::new(),
        prefer: Vec::new(),
        yes: true,
        follow: None,
        adopt: None,
    };
    add(&ctx(), &args, &mut Yes).unwrap();
}

fn loaded(names: &[&str]) -> LoadResult {
    let args = LoadArgs {
        names: names.iter().map(ToString::to_string).collect(),
        scope: None,
        run: None,
        need: None,
        kind: None,
        host: None,
        playbook: None,
        mode: None,
    };
    load(&ctx(), &args).unwrap()
}

fn printed(result: &impl Report, format: Format) -> String {
    Output::of(result).unwrap().render(format)
}

/// Source: the issue, for the collection's other skill that only calls others. A skill asked for
/// by name beside the one that calls it comes once.
#[test]
fn every_skill_such_a_text_calls_comes_once() {
    in_home("load::every_skill_such_a_text_calls_comes_once", |_| {
        let names = |asked: &[&str]| {
            let rows = loaded(asked).loaded.into_iter();
            rows.map(|r| format!("{} {}", r.name, r.called_by.as_deref().unwrap_or("-")))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(&["pack/grill-with-docs"]),
            [
                "pack/grill-with-docs -",
                "pack/grilling pack/grill-with-docs",
                "pack/domain-modeling pack/grill-with-docs",
            ]
        );
        assert_eq!(
            names(&["pack/grilling", "pack/grill-with-docs"]),
            [
                "pack/grilling -",
                "pack/grill-with-docs -",
                "pack/domain-modeling pack/grill-with-docs",
            ]
        );
    });
}

/// Source: the issue, on a computer set up before the pack had the second skill: the agent hears
/// which skill is missing and the command that adds it, before it makes one up. The same where
/// the skill is registered and its files are gone.
#[test]
fn a_called_skill_that_is_not_registered_is_named_with_the_command_that_adds_it() {
    in_home(
        "load::a_called_skill_that_is_not_registered_is_named_with_the_command_that_adds_it",
        |home| {
            let args = RemoveArgs {
                targets: vec!["pack/grilling".into()],
                force: false,
                scope: None,
            };
            remove(&ctx(), &args).unwrap();
            let without = loaded(&["pack/grill-me"]);
            let agent = printed(&without, Format::Agent);
            assert!(
                agent.contains(
                    "warning: pack/grill-me calls pack/grilling, which is not registered; way out: roj add pack/grilling\n"
                ),
                "{agent}"
            );
            let text = printed(&without, Format::Text);
            for part in [
                "pack/grill-me calls pack/grilling, which is not registered",
                "way out: roj add pack/grilling",
            ] {
                assert!(text.contains(part), "{part:?} in\n{text}");
            }
            let json: Value = serde_json::from_str(&printed(&without, Format::Json)).unwrap();
            assert_eq!(
                json["loaded"][0]["calls_without"],
                json!([{
                    "name": "pack/grilling", "is": "not registered", "way_out": "roj add pack/grilling",
                }])
            );

            register("pack/grilling");
            let agent = printed(&loaded(&["pack/grill-me"]), Format::Agent);
            assert!(agent.contains("Interview the user relentlessly"), "{agent}");

            let copy = home.join("roj-home/data/store/work/machine/pack/grilling");
            std::fs::remove_dir_all(copy).unwrap();
            let agent = printed(&loaded(&["pack/grill-me"]), Format::Agent);
            assert!(
                agent.contains(
                    "warning: pack/grill-me calls pack/grilling, which is missing; way out: roj doctor --fix "
                ),
                "{agent}"
            );
        },
    );
}

/// Source: the same defect in `retro`: a real session loaded it, had no skill of that name in its
/// Skill tool and left the first step out without a word. ADR-0052 keeps a load to the skill that
/// was chosen, so a longer text brings the way to load the others and not their texts.
#[test]
fn a_longer_text_comes_with_the_way_to_load_the_skills_it_calls() {
    in_home(
        "load::a_longer_text_comes_with_the_way_to_load_the_skills_it_calls",
        |_| {
            let next = |asked: &[&str]| {
                let result = loaded(asked);
                let out = printed(&result, Format::Agent);
                assert_eq!(out.matches("loaded: ").count(), asked.len(), "{out}");
                assert!(!out.contains("warning: "), "{out}");
                let (_, next) = out.trim_end().rsplit_once("; ").unwrap();
                next.replace(&result.run, "<run>")
            };
            assert_eq!(
                next(&["pack/retro"]),
                "where it calls the Skill tool, run roj load pack/writing-for-agents --run <run>"
            );
            // Each once, and not `prototype`, which this collection does not have.
            assert_eq!(
                next(&["pack/wayfinder"]),
                "where it calls the Skill tool, run roj load pack/domain-modeling pack/grilling --run <run>"
            );
            assert_eq!(
                next(&["pack/wayfinder", "pack/grilling"]),
                "where it calls the Skill tool, run roj load pack/domain-modeling --run <run>"
            );
        },
    );
}

/// Source: the same defect where nothing is registered: `roj try` fetches one skill, and for
/// `grill-me` that was the one line alone.
#[test]
fn a_tried_skill_comes_with_the_way_to_try_the_ones_it_calls() {
    in_home(
        "load::a_tried_skill_comes_with_the_way_to_try_the_ones_it_calls",
        |_| {
            let next = |name: &str| {
                let args = TryArgs {
                    target: name.into(),
                    git_ref: None,
                };
                let out = printed(&try_skill(&ctx(), &args).unwrap(), Format::Agent);
                out.lines().last().unwrap().to_string()
            };
            assert_eq!(
                next("pack/grill-me"),
                "next: read the files at path; where it calls the Skill tool, run roj try pack/grilling; roj add pack/grill-me keeps it"
            );
            assert_eq!(
                next("pack/wayfinder"),
                "next: read the files at path; where it calls the Skill tool, run roj try pack/domain-modeling and roj try pack/grilling; roj add pack/wayfinder keeps it"
            );
        },
    );
}
