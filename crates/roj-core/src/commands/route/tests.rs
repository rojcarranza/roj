//! Intent: the review of the route view: a person is never told to run "answer without a
//! skill"; the agent's next step stays. Layer: unit, because both come from one result.
//! Intent: ADR-0016, the skill of a playbook step follows one fixed order. Layer: unit,
//! because the check runs every mix of the skills that order chooses between.
use super::*;
use crate::manifest::PreferLine;
use crate::view::plain;

fn nothing_fits() -> RouteResult {
    RouteResult {
        need: "paint the shed".into(),
        kind: "work".into(),
        project: String::new(),
        host: String::new(),
        profile: "default".into(),
        refresh: None,
        named: Vec::new(),
        ask_which: Vec::new(),
        wiki: None,
        ticket: None,
        known_fix: None,
        playbook: None,
        candidates: Vec::new(),
        tools: Vec::new(),
        none_fits: true,
        ask: "never".into(),
        next_step: "answer without a skill, and say that none fits".into(),
    }
}

#[test]
fn nothing_that_fits_leaves_the_person_no_next_line_but_the_agent_its_step() {
    let result = nothing_fits();
    let mut v = View::new();
    result.view(&mut v);
    let text = plain(&v.lines(80));
    assert!(
        text.starts_with("· Nothing registered fits \"paint the shed\""),
        "{text}"
    );
    assert!(!text.contains("Next:"), "{text}");
    assert_eq!(
        result.next().as_deref(),
        Some("answer without a skill, and say that none fits")
    );
}

fn registered(name: &str, description: &str) -> SkillInfo {
    let (source, skill) = name.split_once('/').unwrap_or_default();
    SkillInfo {
        name: name.into(),
        source: source.into(),
        skill: skill.into(),
        scope: ScopeKind::Machine,
        repo: String::new(),
        commit: None,
        state: State::Current,
        edited: false,
        description: description.into(),
        short_names: Vec::new(),
        work_dir: std::path::PathBuf::new(),
    }
}

/// Every ordering of every subset of `items`, the empty one included.
fn arrangements(items: &[usize]) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new()];
    for (i, first) in items.iter().enumerate() {
        let rest: Vec<usize> = [&items[..i], &items[i + 1..]].concat();
        for mut tail in arrangements(&rest) {
            tail.insert(0, *first);
            out.push(tail);
        }
    }
    out
}

/// Source: PRD RTE-3 and ADR-0016, a preference first and the starter pack after it, with
/// ADR-0045's "a followed skill fills a playbook step only when a preference names it or it
/// has the step's name". A bounded check: for each job the pack has a skill for, every mix
/// of the four kinds of skill in every order of registration, the pack's source followed
/// or not.
#[test]
fn a_step_takes_its_skill_in_one_fixed_order_whatever_else_is_registered() {
    let mut cases = 0;
    for (job, pick) in starter::PICKS {
        let named_alike = format!("own/{job}");
        // Best first. The last one's text says every word the job is matched by, so a
        // guess from text always prefers it to the pack's skill.
        let order = [
            registered("own/preferred", "Something else"),
            registered(&named_alike, "Something else"),
            registered(pick, "Something else"),
            registered("own/lookalike", &playbook::job_words(job)),
        ];
        let prefs = [Preference {
            line: PreferLine {
                table: "[prefer]".into(),
                job: (*job).into(),
                skill: "own/preferred".into(),
            },
            file: std::path::PathBuf::new(),
        }];
        let pack_source = order[2].source.clone();
        for followed in [BTreeSet::new(), BTreeSet::from([pack_source])] {
            for here in arrangements(&[0, 1, 2, 3]) {
                let skills: Vec<SkillInfo> = here.iter().map(|i| order[*i].clone()).collect();
                let want = (0..order.len())
                    .filter(|i| here.contains(i))
                    .find(|i| *i != 2 || followed.is_empty())
                    .map(|i| order[i].name.clone());
                let got = skill_for_job(job, &skills, &followed, &prefs).and_then(|p| p.0);
                let names: Vec<&str> = skills.iter().map(|s| s.name.as_str()).collect();
                assert_eq!(got, want, "{job} among {names:?}, followed {followed:?}");
                cases += 1;
            }
        }
    }
    // Ten jobs, the source followed or not, 65 ways to register up to four skills.
    assert_eq!(cases, 10 * 2 * 65);
}

/// Source: issue #300, "tests first, then ponytail, on every code change". Rule: the command for
/// a small bug or feature loads the tests-first skill first, and after it ponytail's or the
/// person's own pick whenever one is registered, never a skill guessed from its text. A bounded
/// check: both kinds, with and without a preference, every mix of the skills in every order.
#[test]
fn a_small_code_change_loads_tests_first_then_the_simplify_skill_and_never_a_guess() {
    let tdd = "superpowers/test-driven-development";
    let ponytail = "ponytail/ponytail";
    let own = "own/lean-code";
    let all = [
        registered(tdd, "Something else"),
        registered(ponytail, "Something else"),
        registered(own, "Something else"),
        registered("own/lookalike", &playbook::job_words("simplify")),
    ];
    let preference = Preference {
        line: PreferLine {
            table: "[prefer]".into(),
            job: "simplify".into(),
            skill: own.into(),
        },
        file: std::path::PathBuf::new(),
    };
    let books: Vec<Playbook> = playbook::built_in().unwrap_or_default();
    let mut cases = 0;
    for kind in ["bug", "feature"] {
        let Some(book) = books.iter().find(|b| b.name == kind) else {
            panic!("no {kind} playbook");
        };
        for prefs in [&[][..], std::slice::from_ref(&preference)] {
            for here in arrangements(&[0, 1, 2, 3]) {
                if !here.contains(&0) {
                    continue;
                }
                let skills: Vec<SkillInfo> = here.iter().map(|i| all[*i].clone()).collect();
                let mut result = nothing_fits();
                result.kind = kind.into();
                result.playbook = Some(playbook_pick(
                    book,
                    &skills,
                    &BTreeSet::new(),
                    prefs,
                    &BTreeMap::new(),
                ));
                let second = if !prefs.is_empty() && here.contains(&2) {
                    format!(" {own}")
                } else if here.contains(&1) {
                    format!(" {ponytail}")
                } else {
                    String::new()
                };
                let want = format!("roj load {tdd}{second} --kind {kind} ");
                let got = result.small_job().unwrap_or_default();
                assert!(got.contains(&want), "{here:?}: {got}");
                cases += 1;
            }
        }
    }
    // Two kinds, a preference or none, 49 ways to register the tests-first skill and up to
    // three others.
    assert_eq!(cases, 2 * 2 * 49);
}
