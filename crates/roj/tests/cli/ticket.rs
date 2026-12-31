//! Intent: the shipped program takes a person's request from the plan to the ticket and the sprint
//! (ADR-0056; the request, "get information about the ticket" and "what the tasks are that are
//! assigned to me this sprint").
//! Layer: end to end, for the commands as they are typed and how they end. What is read, said and
//! kept is held by `int_ticket`.

use super::support::*;
use serde_json::json;

/// Source: the request, "the details or just the description of that ticket that I can possibly
/// pass as input", and "what the tasks are that are assigned to me this sprint".
#[test]
fn a_ticket_and_the_sprint_are_read_after_the_plans_yes() {
    let h = Home::new();
    let dir = project(&h, "app");
    let roj = |line: &str| {
        let mut cmd = roj_in(&h, &dir, "work");
        cmd.env("PATH", path_with_git(jira_dir()))
            .env("JIRA_STAND_IN", h.dir.path())
            .args(line.split(' '));
        cmd
    };
    ok_json(roj("tool add jira --outside --use").arg("reads Jira tickets"));
    append_machine_config(&h, "\n[tickets]\ntool = \"jira\"\n");
    let routed = ok_json(roj("route").arg("build FLINK-24847"));
    let ticket = &routed["ticket"];
    assert_eq!((&ticket["n"], &ticket["tool"]), (&json!(1), &json!("jira")));

    let plan = r#"{"steps":[{"job":"ticket","tool":"jira"},{"job":"build"}]}"#;
    let new = ledger_new(&h, &dir, "feature", "build FLINK-24847", plan);
    let id = new["id"].as_str().unwrap();
    let read = format!("ticket read FLINK-24847 --comments 2 --run {id}");
    let (code, refused) = fails(&mut roj(&read));
    assert_eq!((code, &refused["error"]["kind"]), (3, &json!("refused")));
    for line in [
        "approve ID --rev 1",
        "approve ID --rev 1 --step 1",
        "state ID --to running",
    ] {
        ok_json(&mut roj(&format!("ledger {}", line.replace("ID", id))));
    }
    ok_json(&mut roj(&format!("ledger step {id} 1 --state running")));

    let read = ok_json(&mut roj(&read));
    assert_eq!(read["title"], "Decide the overflows behaviour");
    assert_eq!(read["comments"]["shown"].as_array().unwrap().len(), 2);
    let sprint = ok_json(&mut roj(&format!("ticket sprint --run {id}")));
    assert_eq!(sprint["tickets"][0]["key"], "HUDI-9455");
    let (code, usage) = fails(&mut roj(&format!("ticket read --run {id} -- --web-1")));
    assert_eq!((code, &usage["error"]["kind"]), (2, &json!("usage")));
    let asked = std::fs::read_to_string(h.dir.path().join("asked")).unwrap();
    assert_eq!(asked.lines().count(), 2, "{asked}");
}
