//! Intent: the review of the route view: a person is never told to run "answer without a
//! skill"; the agent's next step stays. Layer: unit, because both come from one result.
//! Intent: issue #299, the kind an agent names decides the playbook, and with none named a request
//! to deal with comments someone left on a change gets the playbook for it, and one to give a review
//! does not. Layer: unit, because the wordings are many and the answer is one name.
use super::*;
use crate::job_skills::tests::{arrangements, job_skills, prefer, registered};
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
        missing: Vec::new(),
        missing_collections: Vec::new(),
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
    let books: Vec<Playbook> = playbook::built_in().unwrap_or_default();
    let mut cases = 0;
    for kind in ["bug", "feature"] {
        let Some(book) = books.iter().find(|b| b.name == kind) else {
            panic!("no {kind} playbook");
        };
        for preferred in [false, true] {
            for here in arrangements(&[0, 1, 2, 3]) {
                if !here.contains(&0) {
                    continue;
                }
                let skills: Vec<SkillInfo> = here.iter().map(|i| all[*i].clone()).collect();
                let mut result = nothing_fits();
                result.kind = kind.into();
                let prefs = preferred.then(|| prefer("simplify", own));
                let from = job_skills(skills, &[], prefs.into_iter().collect());
                result.playbook = Some(playbook_pick(book, &from, &BTreeMap::new(), ""));
                let second = if preferred && here.contains(&2) {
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

/// Source: issue #299 with PRD PLN-9, "where no skill for `simplify` is registered, a small change
/// loads no guess in its place": beside the skill that judges review comments, a guess from text is
/// loaded for neither of the two that follow it.
#[test]
fn a_few_review_comments_load_no_guess_beside_the_skill_that_judges_them() {
    let books = playbook::built_in().unwrap();
    let book = books.iter().find(|b| b.name == "feedback").unwrap();
    let skills = vec![
        registered("superpowers/receiving-code-review", "Something else"),
        registered("own/like-tdd", &playbook::job_words("tdd")),
        registered("own/like-simplify", &playbook::job_words("simplify")),
    ];
    let mut result = nothing_fits();
    result.kind = "feedback".into();
    let pick = playbook_pick(
        book,
        &job_skills(skills, &[], Vec::new()),
        &BTreeMap::new(),
        "",
    );
    let guessed: Vec<&str> = pick
        .steps
        .iter()
        .filter(|s| s.why.as_deref() == Some("text match"))
        .filter_map(|s| s.skill.as_deref())
        .collect();
    assert_eq!(guessed, ["own/like-tdd", "own/like-simplify"]);
    result.playbook = Some(pick);
    let got = result.small_job().unwrap_or_default();
    assert!(
        got.contains("roj load superpowers/receiving-code-review --kind feedback "),
        "{got}"
    );
}

/// Source: issue #299, "the kind that an agent names decides the playbook, whatever the words say":
/// the agent reads what a request means, and Roj only its words. A bounded check: every kind with
/// every wording of the fixture.
#[test]
fn the_kind_an_agent_names_decides_the_playbook_whatever_the_words_say() {
    let books = playbook::built_in().unwrap();
    let mut cases = 0;
    for need in WORDINGS.lines().filter(|l| !l.starts_with('[')) {
        for (kind, want) in [
            ("idea", Some("idea")),
            ("feature", Some("feature")),
            ("bug", Some("bug")),
            ("refactor", Some("refactor")),
            ("review", Some("review")),
            ("feedback", Some("feedback")),
            ("research", None),
            ("docs", None),
            ("other", None),
            ("act", None),
        ] {
            let got = pick_playbook(&books, Some(kind), need).map(|b| b.name.as_str());
            assert_eq!(got, want, "--kind {kind} {need}");
            cases += 1;
        }
    }
    assert!(cases >= 2_000, "{cases}");
}

const WORDINGS: &str = include_str!("../../../../../fixtures/feedback/wordings.txt");

/// The wordings under `[name]` for which `feedback` being the playbook, with no kind named, is not
/// what `want` says.
fn wrongly_routed(name: &str, want: bool) -> Vec<&'static str> {
    let books = playbook::built_in().unwrap();
    let wordings: Vec<&str> = WORDINGS
        .lines()
        .skip_while(|l| *l != format!("[{name}]"))
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .collect();
    assert!(wordings.len() >= 40, "{name}: {}", wordings.len());
    wordings
        .into_iter()
        .filter(|need| {
            pick_playbook(&books, None, need).is_some_and(|b| b.name == "feedback") != want
        })
        .collect()
}

#[test]
fn comments_someone_left_are_known_by_their_words() {
    assert_eq!(wrongly_routed("received", true), [""; 0]);
}

#[test]
fn a_request_to_review_is_never_taken_for_comments_received() {
    assert_eq!(wrongly_routed("give", false), [""; 0]);
}

#[test]
fn work_that_only_speaks_of_comments_and_reviews_is_not_taken() {
    assert_eq!(wrongly_routed("other", false), [""; 0]);
}

/// Source: issue #303, the checks step "names the project's checks and says that it has no skill":
/// an agent reads the names off the printed line into its plan. No check has nothing to read.
#[test]
fn a_checks_step_takes_no_skill_and_its_names_read_back_as_the_projects_checks() {
    let books = playbook::built_in().unwrap();
    let review = books.iter().find(|b| b.name == "review").unwrap();
    let skills = job_skills(
        vec![registered("own/checks", "Run the checks")],
        &[],
        Vec::new(),
    );
    for names in [&["test"][..], &["format", "lint", "test"], &[]] {
        let known: Vec<(String, String)> = names
            .iter()
            .map(|n| ((*n).to_string(), "git --version".to_string()))
            .collect();
        let printed = checks_step(&known);
        let mut pick = playbook_pick(review, &skills, &BTreeMap::new(), &printed);
        let step = pick.steps.remove(0);
        assert_eq!((step.job.as_str(), step.skill), ("checks", None));
        let line = step.why.unwrap();
        let read = line
            .strip_prefix("checks: ")
            .and_then(|l| l.split_once(" ("))
            .map(|(listed, _)| listed.split(", ").collect::<Vec<_>>());
        assert_eq!(read.unwrap_or_default(), names, "{line}");
    }
}

/// Source: issue #301, "`next:` says it before it sends the agent to a stand-in", for the two
/// skills that a small bug or feature loads since issue #300.
#[test]
fn next_says_it_for_each_of_the_two_skills_a_small_job_loads() {
    let from = job_skills(
        vec![
            registered("own/lookalike", &playbook::job_words("tdd")),
            registered("ponytail/ponytail", "Something else"),
        ],
        &[],
        vec![prefer("simplify", "matt/lean-code")],
    );
    let books = playbook::built_in().unwrap_or_default();
    for kind in ["bug", "feature"] {
        let book = books.iter().find(|b| b.name == kind);
        let mut result = nothing_fits();
        result.kind = kind.into();
        result.missing = from.missing_in(book);
        result.playbook = book.map(|b| playbook_pick(b, &from, &BTreeMap::new(), ""));
        let next = result.next().unwrap_or_default();
        let want = "own/lookalike stands in for superpowers/test-driven-development, which is not registered (to get it: roj add superpowers/test-driven-development); ponytail/ponytail stands in for matt/lean-code, which is not registered (to get it: roj add matt/lean-code); then small job";
        assert!(next.contains(want), "{kind}: {next}");
    }
}
