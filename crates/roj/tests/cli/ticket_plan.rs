//! Intent: a request that names a ticket or the sprint gets a plan that reads it first, before the
//! skill that works from it, once the person set up what reads tickets; with no `[tickets]`
//! nothing changes (ADR-0056; the request, "I want the details [...] that I can possibly pass as
//! input" to the next skill).
//! Layer: end to end, because each claim is about what the real program prints.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use super::ticket::{TICKETS, home, roj};
use super::wiki;
use serde_json::{Value, json};
use std::path::Path;

const NEED: &str = "build FLINK-24847";

fn route(h: &Home, dir: &Path, need: &str) -> Value {
    ok_json(roj(h, dir).args(["route", need]))
}

fn said(h: &Home, dir: &Path, format: &str, args: &[&str]) -> String {
    let out = roj(h, dir)
        .env("ROJ_FORMAT", format)
        .args(args)
        .output()
        .unwrap();
    String::from_utf8([out.stdout, out.stderr].concat()).unwrap()
}

/// Source: the approved plan: `/roj` puts the read first in the plan, with the skills after it.
#[test]
fn a_key_or_the_sprint_puts_the_read_first() {
    let (h, dir) = home(TICKETS);
    register(&h, &real_pack(&h));
    let routed = route(&h, &dir, NEED);
    assert_eq!(
        routed["ticket"],
        json!({"n": 1, "job": "ticket", "tool": "jira", "keys": ["FLINK-24847"],
            "sprint": false, "asks_first": true, "ready": true, "not_ready": null})
    );
    assert_eq!(routed["playbook"]["steps"][0]["n"], 2, "{routed}");
    for need in ["what is assigned to me this sprint", "Plan my next SPRINT."] {
        let ticket = route(&h, &dir, need)["ticket"].clone();
        assert_eq!(
            (&ticket["sprint"], &ticket["keys"]),
            (&json!(true), &json!([])),
            "{need}"
        );
    }
    let plain = route(&h, &dir, "add an export button");
    assert_eq!(plain.get("ticket"), None, "{plain}");
    let text = said(&h, &dir, "agent", &["route", NEED]);
    let line = "\nticket: step 1  tool jira  reads FLINK-24847  asks first\n";
    assert!(text.contains(line), "{text}");
    assert!(text.contains("read ticket.md beside the skill"), "{text}");
    assert!(!h.dir.path().join("asked").exists(), "route reads nothing");
}

/// Source: the goal of the change, "we have sb skill and I will retrieve the Jira ticket as input
/// for sb skill", and the lookup's rule that a search comes before anything new is tried.
#[test]
fn the_read_comes_before_a_named_skill_and_before_the_search() {
    let settings = format!("{TICKETS}\n[lookup]\ntool = \"jira\"\n");
    let (h, dir) = home(&settings);
    register(&h, &real_pack(&h));
    let named = route(&h, &dir, "run systematic-debugging on FLINK-24847");
    assert_eq!(named["named"][0], "pack/systematic-debugging");
    assert_eq!(named["ticket"]["keys"][0], "FLINK-24847");
    let problem = route(
        &h,
        &dir,
        "FLINK-24847 fails with an overflow error, fix the bug",
    );
    assert_eq!(
        (&problem["ticket"]["n"], &problem["known_fix"]["n"]),
        (&json!(1), &json!(2))
    );
    assert_eq!(problem["playbook"]["steps"][0]["n"], 3, "{problem}");
}

/// Source: ADR-0056 and TUL-7, the read comes first in the plan, also when the person's own wiki has
/// a page: whether the page fits is judged by what the ticket says.
#[test]
fn the_read_comes_before_the_pages_of_your_own_wiki() {
    let (h, dir) = home(TICKETS);
    let folder = wiki::wiki_folder(&h, "maven");
    wiki::add(&h, &dir, "notes", &folder);
    let need = "FLINK-24847 fails with OutOfMemoryError Java heap space";
    let both = route(&h, &dir, need);
    assert_eq!(both["ticket"]["n"], 1);
    assert_eq!(both["wiki"]["hits"][0]["title"], "OutOfMemoryError");
    let last = |need: &str| {
        let text = said(&h, &dir, "agent", &["route", need]);
        text.lines().last().unwrap().to_string()
    };
    let ticket = last(need);
    assert!(ticket.starts_with("next: read ticket.md"), "{ticket}");
    let pages = last("it fails with OutOfMemoryError Java heap space");
    assert!(pages.starts_with("next: read wiki.md"), "{pages}");
}

/// Source: ADR-0056, without the setting nothing changes; each profile has its own, so a work Jira
/// is not read for a personal project.
#[test]
fn only_a_profile_with_the_setting_reads_tickets() {
    let (h, dir) = home("");
    assert_eq!(route(&h, &dir, NEED).get("ticket"), None);
    append_machine_config(&h, "\n[profiles.work.tickets]\ntool = \"jira\"\n");
    assert_eq!(route(&h, &dir, NEED)["ticket"]["tool"], "jira");
    let personal = ok_json(
        roj(&h, &dir)
            .env("ROJ_PROFILE", "personal")
            .args(["route", NEED]),
    );
    assert_eq!(personal.get("ticket"), None);
    append_machine_config(&h, "\n[tickets]\ntool = \"home-jira\"\n");
    let personal = ok_json(
        roj(&h, &dir)
            .env("ROJ_PROFILE", "personal")
            .args(["route", NEED]),
    );
    assert_eq!(personal["ticket"]["tool"], "home-jira");
    assert_eq!(route(&h, &dir, NEED)["ticket"]["tool"], "jira");
}

/// Source: ADR-0056: doctor and the plan name a setting that cannot read, with the way out, and a
/// project's own setting that is not followed.
#[test]
fn doctor_and_route_name_a_setting_that_cannot_read() {
    let missing = "tool jira is not installed; way out: scoop install jira-cli";
    let unknown = "tool tracker is not registered; way out: roj tool add tracker --use \"reads Jira tickets\" --outside";
    for (settings, on_path, wanted) in [
        (TICKETS, false, Some(missing)),
        ("\n[tickets]\ntool = \"tracker\"\n", true, Some(unknown)),
        (TICKETS, true, None),
    ] {
        let (h, dir) = home(settings);
        let empty = h.dir.path().join("bin");
        let run = |args: &[&str]| {
            let mut cmd = roj(&h, &dir);
            if !on_path {
                cmd.env("PATH", path_with_git(&empty));
            }
            let out = cmd.env("ROJ_FORMAT", "agent").args(args).output().unwrap();
            String::from_utf8(out.stdout).unwrap()
        };
        let (doctor, route) = (run(&["doctor"]), run(&["route", NEED]));
        let Some(wanted) = wanted else {
            assert!(!doctor.contains("[tickets]"), "{doctor}");
            assert!(!route.contains("cannot read"), "{route}");
            continue;
        };
        assert!(doctor.contains(&format!("[tickets] {wanted}")), "{doctor}");
        assert!(
            !doctor.contains("tool jira missing"),
            "named twice: {doctor}"
        );
        assert!(route.contains(&format!("cannot read: {wanted}")), "{route}");
    }
    let (h, dir) = home("");
    write(
        &dir,
        "roj.toml",
        "version = 1\n[tickets]\ntool = \"jira\"\n",
    );
    let doctor = said(&h, &dir, "agent", &["doctor"]);
    let wanted = "is ignored: only the computer's own roj.toml says what reads tickets";
    assert!(doctor.contains(wanted), "{doctor}");
    assert_eq!(route(&h, &dir, NEED).get("ticket"), None);
}

/// Source: ADR-0056: a value Roj cannot read is refused by name, so a slip does not read as "no
/// acceptance criteria".
#[test]
fn a_bad_value_is_refused_by_name() {
    for (settings, wanted) in [
        (
            "\n[tickets]\ncriteria = \"customfield_1\"\n",
            "tool names the registered tool",
        ),
        (
            "\n[tickets]\ntool = \"jira\"\ncriteria = 10035\n",
            "criteria",
        ),
    ] {
        let (h, dir) = home(settings);
        let (_, err) = fails(roj(&h, &dir).args(["route", NEED]));
        let message = err["error"]["message"].as_str().unwrap();
        assert!(message.contains(wanted), "{message}");
        assert_eq!(err["error"]["kind"], "parse", "{err}");
    }
    let (h, dir) = home("\n[tickets]\ntool = \"jira\"\nfield = \"customfield_1\"\n");
    let doctor = said(&h, &dir, "agent", &["doctor"]);
    assert!(
        doctor.contains("unknown key tickets.field, kept"),
        "{doctor}"
    );
}
