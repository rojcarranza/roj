//! Intent: a request that names a ticket or the sprint gets a plan that reads it first, before the
//! skill that works from it, once the person set up what reads tickets; with no `[tickets]`
//! nothing changes (ADR-0056; the request, "I want the details [...] that I can possibly pass as
//! input" to the next skill).
//! Layer: integration, because each claim is about what `roj-core` answers from a home's files.

use crate::support::{Home, TICKETS, ctx_of, error, in_home, json, said};
use roj_core::{
    DoctorArgs, Format, Result, RouteArgs, RouteResult, WikiAddArgs, WikiFrom, doctor, route,
    wiki_add,
};
use serde_json::{Value, json};

const NEED: &str = "build FLINK-24847";
const MAVEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/wiki/maven");

fn asked_to_route(profile: &str, need: &str) -> Result<RouteResult> {
    let args = RouteArgs {
        need: need.into(),
        kind: None,
        limit: 5,
        host: None,
        refresh: false,
        no_terminal: false,
        words: Vec::new(),
    };
    route(&ctx_of(profile), &args)
}

fn routed_to(profile: &str, need: &str) -> RouteResult {
    asked_to_route(profile, need).unwrap()
}

fn routed(need: &str) -> Value {
    json(&routed_to("work", need))
}

fn doctor_says(h: &Home) -> String {
    said(
        &doctor(&h.ctx(), &DoctorArgs { fix: false }).unwrap(),
        Format::Agent,
    )
}

/// Two skills with the descriptions of well-known ones, so a plain text match has real words.
fn skills(h: &Home) {
    for (name, description) in [
        (
            "systematic-debugging",
            "Use when encountering any bug, test failure, or unexpected behavior, before proposing fixes",
        ),
        (
            "test-driven-development",
            "Use when implementing any feature or bugfix, before writing implementation code",
        ),
    ] {
        let text = format!("---\nname: {name}\ndescription: {description}\n---\n\n# {name}\n");
        h.put(&format!("pack/skills/{name}/SKILL.md"), &text);
    }
    h.register("pack");
}

/// Source: the approved plan: `/roj` puts the read first in the plan, with the skills after it.
#[test]
fn a_key_or_the_sprint_puts_the_read_first() {
    in_home(
        "plan::a_key_or_the_sprint_puts_the_read_first",
        TICKETS,
        |h| {
            skills(h);
            let first = routed(NEED);
            assert_eq!(
                first["ticket"],
                json!({"n": 1, "job": "ticket", "tool": "jira", "keys": ["FLINK-24847"],
            "sprint": false, "asks_first": true, "ready": true, "not_ready": null})
            );
            assert_eq!(first["playbook"]["steps"][0]["n"], 2, "{first}");
            for need in ["what is assigned to me this sprint", "Plan my next SPRINT."] {
                let ticket = routed(need)["ticket"].clone();
                assert_eq!(
                    (&ticket["sprint"], &ticket["keys"]),
                    (&json!(true), &json!([])),
                    "{need}"
                );
            }
            let plain = routed("add an export button");
            assert_eq!(plain.get("ticket"), None, "{plain}");
            let text = said(&routed_to("work", NEED), Format::Agent);
            let line = "\nticket: step 1  tool jira  reads FLINK-24847  asks first\n";
            assert!(text.contains(line), "{text}");
            assert!(text.contains("read ticket.md beside the skill"), "{text}");
            assert!(h.asked().is_empty(), "route reads nothing");
        },
    );
}

/// Source: the goal of the change, "we have sb skill and I will retrieve the Jira ticket as input
/// for sb skill", and the lookup's rule that a search comes before anything new is tried.
#[test]
fn the_read_comes_before_a_named_skill_and_before_the_search() {
    in_home(
        "plan::the_read_comes_before_a_named_skill_and_before_the_search",
        &format!("{TICKETS}\n[lookup]\ntool = \"jira\"\n"),
        |h| {
            skills(h);
            let named = routed("run systematic-debugging on FLINK-24847");
            assert_eq!(named["named"][0], "pack/systematic-debugging");
            assert_eq!(named["ticket"]["keys"][0], "FLINK-24847");
            let problem = routed("FLINK-24847 fails with an overflow error, fix the bug");
            assert_eq!(
                (&problem["ticket"]["n"], &problem["known_fix"]["n"]),
                (&json!(1), &json!(2))
            );
            assert_eq!(problem["playbook"]["steps"][0]["n"], 3, "{problem}");
        },
    );
}

/// Source: ADR-0056 and TUL-7, the read comes first in the plan, also when the person's own wiki has
/// a page: whether the page fits is judged by what the ticket says.
#[test]
fn the_read_comes_before_the_pages_of_your_own_wiki() {
    in_home(
        "plan::the_read_comes_before_the_pages_of_your_own_wiki",
        TICKETS,
        |h| {
            let args = WikiAddArgs {
                name: "notes".into(),
                from: WikiFrom::Folder(MAVEN.into()),
            };
            wiki_add(&h.ctx(), &args).unwrap();
            let need = "FLINK-24847 fails with OutOfMemoryError Java heap space";
            let both = routed(need);
            assert_eq!(both["ticket"]["n"], 1);
            assert_eq!(both["wiki"]["hits"][0]["title"], "OutOfMemoryError");
            let last = |need: &str| {
                let text = said(&routed_to("work", need), Format::Agent);
                text.lines().last().unwrap().to_string()
            };
            let ticket = last(need);
            assert!(ticket.starts_with("next: read ticket.md"), "{ticket}");
            let pages = last("it fails with OutOfMemoryError Java heap space");
            assert!(pages.starts_with("next: read wiki.md"), "{pages}");
        },
    );
}

/// Source: ADR-0056, without the setting nothing changes; each profile has its own, so a work Jira
/// is not read for a personal project.
#[test]
fn only_a_profile_with_the_setting_reads_tickets() {
    in_home(
        "plan::only_a_profile_with_the_setting_reads_tickets",
        "",
        |h| {
            assert_eq!(routed(NEED).get("ticket"), None);
            h.add_settings("\n[profiles.work.tickets]\ntool = \"jira\"\n");
            assert_eq!(routed(NEED)["ticket"]["tool"], "jira");
            let personal = json(&routed_to("personal", NEED));
            assert_eq!(personal.get("ticket"), None);
            h.add_settings("\n[tickets]\ntool = \"home-jira\"\n");
            let personal = json(&routed_to("personal", NEED));
            assert_eq!(personal["ticket"]["tool"], "home-jira");
            assert_eq!(routed(NEED)["ticket"]["tool"], "jira");
        },
    );
}

/// Source: ADR-0056: doctor and the plan name a setting that cannot read, with the way out, and a
/// project's own setting that is not followed.
#[test]
fn doctor_and_route_name_a_setting_that_cannot_read() {
    in_home(
        "plan::doctor_and_route_name_a_setting_that_cannot_read",
        "",
        |h| {
            h.put("app/roj.toml", "version = 1\n[tickets]\ntool = \"jira\"\n");
            let doctor = doctor_says(h);
            let wanted = "is ignored: only the computer's own roj.toml says what reads tickets";
            assert!(doctor.contains(wanted), "{doctor}");
            assert_eq!(routed(NEED).get("ticket"), None);
            h.put("app/roj.toml", "version = 1\n");

            let settings = "roj-home/config/roj.toml";
            h.add_tool("absent-jira");
            let first = std::fs::read_to_string(h.dir.join(settings)).unwrap();
            for (tool, wanted) in [
                ("jira", None),
                (
                    "tracker",
                    Some(
                        "tool tracker is not registered; way out: roj tool add tracker --use \"reads Jira tickets\" --outside",
                    ),
                ),
                (
                    "absent-jira",
                    Some("tool absent-jira is not installed; way out: scoop install absent-jira"),
                ),
            ] {
                h.put(
                    settings,
                    &format!("{first}\n[tickets]\ntool = \"{tool}\"\n"),
                );
                let (doctor, route) = (
                    doctor_says(h),
                    said(&routed_to("work", NEED), Format::Agent),
                );
                let Some(wanted) = wanted else {
                    assert!(!doctor.contains("[tickets]"), "{doctor}");
                    assert!(!route.contains("cannot read"), "{route}");
                    continue;
                };
                assert!(doctor.contains(&format!("[tickets] {wanted}")), "{doctor}");
                assert!(
                    tool != "absent-jira" || !doctor.contains("tool absent-jira missing"),
                    "named twice: {doctor}"
                );
                assert!(route.contains(&format!("cannot read: {wanted}")), "{route}");
            }
        },
    );
}

/// Source: ADR-0056: a value Roj cannot read is refused by name, so a slip does not read as "no
/// acceptance criteria".
#[test]
fn a_bad_value_is_refused_by_name() {
    in_home("plan::a_bad_value_is_refused_by_name", "", |h| {
        let file = "roj-home/config/roj.toml";
        let first = std::fs::read_to_string(h.dir.join(file)).unwrap();
        for (settings, wanted) in [
            (
                "criteria = \"customfield_1\"\n",
                "tool names the registered tool",
            ),
            ("tool = \"jira\"\ncriteria = 10035\n", "criteria"),
        ] {
            h.put(file, &format!("{first}\n[tickets]\n{settings}"));
            let error = error(asked_to_route("work", NEED));
            let message = error["message"].as_str().unwrap();
            assert!(message.contains(wanted), "{message}");
            assert_eq!(error["kind"], "parse", "{error}");
        }
        h.put(
            file,
            &(first + "\n[tickets]\ntool = \"jira\"\nfield = \"customfield_1\"\n"),
        );
        let doctor = doctor_says(h);
        assert!(
            doctor.contains("unknown key tickets.field, kept"),
            "{doctor}"
        );
    });
}
