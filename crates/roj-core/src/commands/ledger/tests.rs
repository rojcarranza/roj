//! Intent: issue #303, a plan names only what this project can run, and a refusal names the right
//! form. Layer: unit, because each refusal is worked out from the plan's step, the registered
//! skills and the project's checks alone.
#![allow(clippy::unwrap_used)]

use super::*;
use crate::paths::ScopeKind;
use crate::state::State;

fn registered(name: &str) -> SkillInfo {
    let (source, skill) = name.split_once('/').unwrap();
    SkillInfo {
        name: name.into(),
        source: source.into(),
        skill: skill.into(),
        scope: ScopeKind::Machine,
        repo: String::new(),
        commit: None,
        state: State::Current,
        edited: false,
        description: String::new(),
        short_names: Vec::new(),
        work_dir: PathBuf::new(),
    }
}

fn step(json: &str) -> StepIn {
    serde_json::from_str(json).unwrap()
}

fn checks(names: &[&str]) -> Vec<(String, String)> {
    let git = |name: &&str| ((*name).to_string(), "git --version".to_string());
    names.iter().map(git).collect()
}

/// Source: the issue, "`roj ledger new` refuses a step whose skill is not registered and names the
/// right form". The first step is one Copilot Chat wrote from what `roj route` printed; it failed
/// only at `roj load`, after the person's yes.
#[test]
fn a_plan_with_a_skill_nobody_registered_is_refused_and_told_the_right_form() {
    let skills = [registered("ponytail/ponytail-review")];
    let copied = r#"{"job":"checks","skill":"project own commands"}"#;
    let short = r#"{"job":"review","skill":"ponytail-review"}"#;
    let (both, none) = (checks(&["format", "test"]), checks(&[]));
    for (known, plan, message, next) in [
        (
            &both,
            copied,
            "step 1 (checks): skill project own commands is not registered",
            r#"a checks step has no skill, roj check runs it: {"job":"checks","checks":["format","test"]}"#,
        ),
        (
            &none,
            copied,
            "step 1 (checks): skill project own commands is not registered",
            r#"a checks step has no skill, run the project's own tests: {"job":"checks"}"#,
        ),
        (
            &both,
            short,
            "step 1 (review): skill ponytail-review is not registered",
            "registered: ponytail/ponytail-review",
        ),
    ] {
        let refused = takes_skill(&skills, known, (1, &step(plan))).unwrap_err();
        assert_eq!(refused.kind, Kind::NotRegistered);
        assert_eq!(refused.message, message);
        assert_eq!(refused.next.as_deref(), Some(next));
    }
    for plan in [
        r#"{"job":"checks","checks":["format","test"]}"#,
        r#"{"job":"review","skill":"ponytail/ponytail-review"}"#,
    ] {
        assert!(
            takes_skill(&skills, &both, (1, &step(plan))).is_ok(),
            "{plan}"
        );
    }
}

/// Source: the issue, "a check the project does not have gets the names it has"; `roj setup
/// --checks` writes `[checks]` only where there is none.
#[test]
fn an_unknown_check_is_told_the_checks_there_are_and_setup_only_where_there_are_none() {
    let asked = ["project-configured checks".to_string()];
    for (known, next) in [
        (checks(&["format", "test"]), "the checks are format, test"),
        (checks(&[]), "roj setup --checks"),
    ] {
        let refused = checks_act_outside(&[], &known, &asked).unwrap_err();
        assert_eq!(refused.kind, Kind::NotFound);
        assert_eq!(refused.next.as_deref(), Some(next));
    }
    let test = ["test".to_string()];
    assert!(!checks_act_outside(&[], &checks(&["format", "test"]), &test).unwrap());
}
