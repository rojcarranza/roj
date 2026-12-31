//! Intent: `roj mcp` serves route, load, done and run over standard input and output for a host
//! with no terminal, and a refusal there reads as the terminal's does (brief: "the mcp mode
//! serving route, load, done and run"; ADR-0023).
//! Layer: end to end, because a host talks to the real child process over its pipes.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

struct Client {
    child: Child,
    to: Option<ChildStdin>,
    from: BufReader<ChildStdout>,
    next: u64,
}

impl Client {
    fn start(h: &Home, dir: &std::path::Path, mark: Option<&std::path::Path>) -> Client {
        let base = roj_probe(h);
        let mut cmd = std::process::Command::new(base.get_program());
        for (key, value) in base.get_envs() {
            match value {
                Some(value) => cmd.env(key, value),
                None => cmd.env_remove(key),
            };
        }
        cmd.current_dir(dir).env("ROJ_PROFILE", "work");
        if let Some(mark) = mark {
            cmd.env("PROBE_MARK", mark);
        }
        let mut child = cmd
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let to = child.stdin.take();
        let from = BufReader::new(child.stdout.take().unwrap());
        let mut client = Client {
            child,
            to,
            from,
            next: 1,
        };
        let init = client.call(
            "initialize",
            &json!({"protocolVersion": "2025-06-18", "capabilities": {},
                   "clientInfo": {"name": "test", "version": "0"}}),
        );
        assert_eq!(init["result"]["serverInfo"]["name"], "roj");
        client.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        client
    }

    fn send(&mut self, message: &Value) {
        let to = self.to.as_mut().unwrap();
        writeln!(to, "{message}").unwrap();
        to.flush().unwrap();
    }

    fn call(&mut self, method: &str, params: &Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            assert!(
                self.from.read_line(&mut line).unwrap() > 0,
                "the server closed early"
            );
            let reply: Value = serde_json::from_str(&line).unwrap();
            if reply["id"] == json!(id) {
                return reply;
            }
        }
    }

    /// Whether the call failed, and the JSON text the program printed for it.
    fn tool(&mut self, name: &str, arguments: &Value) -> (bool, Value) {
        let (failed, result) = self.raw(name, arguments);
        let text = result["content"][0]["text"].as_str().unwrap();
        (failed, serde_json::from_str(text).unwrap())
    }

    fn raw(&mut self, name: &str, arguments: &Value) -> (bool, Value) {
        let reply = self.call("tools/call", &json!({"name": name, "arguments": arguments}));
        let result = reply["result"].clone();
        (result["isError"] == json!(true), result)
    }

    fn finish(mut self) -> std::process::ExitStatus {
        drop(self.to.take());
        self.child.wait().unwrap()
    }
}

/// Source: the brief, "the mcp mode serving route, load, done and run".
#[test]
fn the_server_lists_route_load_done_and_run() {
    let h = Home::new();
    let mut client = Client::start(&h, h.dir.path(), None);
    let listed = client.call("tools/list", &json!({}));
    let mut names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["done", "load", "route", "run"]);
    assert!(
        client.finish().success(),
        "closing standard input ends the server cleanly"
    );
}

/// Source: the brief, "passes output and exit code through" and "refuses a name that is not
/// registered ... and names the next step", through the MCP mode.
#[test]
fn run_starts_a_registered_tool_and_refuses_an_unregistered_name() {
    let h = Home::new();
    roj_probe(&h)
        .args(["tool", "add", "probe", "--use", "echo what it is given"])
        .assert()
        .success();
    let mut client = Client::start(&h, h.dir.path(), None);
    let (failed, ran) = client.raw("run", &json!({"tool": "probe", "args": ["3", "two words"]}));
    assert!(failed, "a non-zero exit is marked as a failure: {ran}");
    let seen = &ran["structuredContent"];
    assert_eq!(seen["exit_code"], 3, "{ran}");
    assert!(
        seen["stdout"]
            .as_str()
            .unwrap()
            .starts_with("arg:two words\n"),
        "{ran}"
    );

    let (failed, refused) = client.tool("run", &json!({"tool": "nothing-by-this-name"}));
    assert!(failed);
    assert!(
        refused["error"]["next"]
            .as_str()
            .is_some_and(|n| !n.is_empty()),
        "{refused}"
    );
    assert!(client.finish().success());
}

/// Source: the brief, "the mcp mode ... no terminal": an outside tool needs a yes the host
/// cannot record, so it is refused and nothing starts.
#[test]
fn run_refuses_a_tool_that_acts_outside_this_machine_and_starts_nothing() {
    let h = Home::new();
    let mark = h.dir.path().join("started");
    roj_probe(&h)
        .args(["tool", "add", "probe", "--use", "sign in", "--outside"])
        .assert()
        .success();
    let mut client = Client::start(&h, h.dir.path(), Some(&mark));
    let (failed, refused) = client.tool("run", &json!({"tool": "probe", "args": ["0"]}));
    assert!(failed);
    assert!(
        refused["error"]["message"]
            .as_str()
            .unwrap()
            .contains("a host with no terminal cannot record a yes"),
        "{refused}"
    );
    assert!(!mark.exists());
    assert!(client.finish().success());
}

/// Source: ADR-0046, "the search never starts without its own recorded yes, the MCP mode
/// included": the tool a lookup names is refused here even when nobody marked it as outside.
#[test]
fn run_refuses_the_tool_a_lookup_searches_with_and_starts_nothing() {
    let h = Home::new();
    let mark = h.dir.path().join("started");
    roj_probe(&h)
        .args(["tool", "add", "probe", "--use", "search the wiki"])
        .assert()
        .success();
    append_machine_config(&h, "\n[lookup]\ntool = \"probe\"\n");
    let mut client = Client::start(&h, h.dir.path(), Some(&mark));
    let (failed, refused) = client.tool("run", &json!({"tool": "probe", "args": ["0"]}));
    assert!(failed);
    assert_eq!(
        refused["error"]["message"],
        "probe acts outside this machine, and a host with no terminal cannot record a yes"
    );
    assert!(!mark.exists());
    assert!(client.finish().success());
}

/// Source: TUL-4, "a tool that acts outside the machine is refused there", and `RojLookup` rule 2:
/// a step the plan marks as acting outside is refused here too, even with both yeses recorded
/// from a terminal, when its tool's own entry says nothing.
#[test]
fn run_refuses_a_step_the_plan_marks_outside_and_starts_nothing() {
    let h = Home::new();
    let mark = h.dir.path().join("started");
    roj_probe(&h)
        .args(["tool", "add", "probe", "--use", "publish"])
        .assert()
        .success();
    let dir = project(&h, "app");
    let plan = r#"{"steps":[{"job":"publish","tool":"probe","outside":true}]}"#;
    let made = ledger_new(&h, &dir, "act", "publish it", plan);
    let id = made["id"].as_str().unwrap();
    for yes in [&[][..], &["--step", "1"]] {
        ok_json(
            roj_in(&h, &dir, "work")
                .args(["ledger", "approve", id, "--rev", "1"])
                .args(yes),
        );
    }
    let mut client = Client::start(&h, &dir, Some(&mark));
    let call = json!({"tool": "probe", "args": ["0"], "run": id, "step": 1});
    let (failed, answer) = client.raw("run", &call);
    assert!(
        !mark.exists(),
        "the tool started from a host with no terminal"
    );
    assert!(failed);
    let said = answer["content"][0]["text"].as_str().unwrap();
    assert!(
        said.contains("step 1 (publish) acts outside this machine, and a host with no terminal"),
        "{said}"
    );
    assert!(client.finish().success());
}

/// Source: ADR-0046, "a no, a missing tool or a wiki that does not answer skips the step": an
/// app with no terminal can never search, so it hears why and goes on to load the skill.
#[test]
fn route_says_the_search_cannot_run_here_and_still_loads_the_skill() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    roj_probe(&h)
        .args(["tool", "add", "probe", "--use", "search the wiki"])
        .assert()
        .success();
    append_machine_config(&h, "\n[lookup]\ntool = \"probe\"\n");
    let mut client = Client::start(&h, h.dir.path(), None);
    let need = json!({"need": "check the wiki, then run systematic-debugging", "kind": "bug"});
    let (failed, routed) = client.tool("route", &need);
    assert!(!failed, "{routed}");
    assert_eq!(routed["known_fix"]["ready"], false, "{routed}");
    assert_eq!(
        routed["known_fix"]["not_ready"],
        "an app with no terminal cannot record the yes a search needs"
    );
    assert_eq!(routed["next"], "roj load pack/systematic-debugging");
    assert!(!routed.to_string().contains("known-fix.md"), "{routed}");
    assert!(client.finish().success());
}

/// Source: rule R16 and ADR-0056: only `roj ticket` reads Jira, and this app can neither record
/// the yes it needs nor start the program itself, though nobody marked it as outside.
#[test]
fn a_ticket_cannot_be_read_here_and_the_plan_says_why() {
    let h = Home::new();
    let mark = h.dir.path().join("started");
    register(&h, &real_pack(&h));
    roj_probe(&h)
        .args(["tool", "add", "probe", "--use", "reads Jira tickets"])
        .assert()
        .success();
    append_machine_config(&h, "\n[tickets]\ntool = \"probe\"\n");
    let mut client = Client::start(&h, h.dir.path(), Some(&mark));
    let need = json!({"need": "run systematic-debugging on PROJ-12", "kind": "bug"});
    let (failed, routed) = client.tool("route", &need);
    assert!(!failed, "{routed}");
    assert_eq!(
        routed["ticket"]["not_ready"],
        "an app with no terminal cannot record the yes a read needs"
    );
    assert_eq!(routed["next"], "roj load pack/systematic-debugging");
    let (failed, refused) = client.tool("run", &json!({"tool": "probe", "args": ["0"]}));
    assert!(failed);
    assert_eq!(
        refused["error"]["message"],
        "probe acts outside this machine, and a host with no terminal cannot record a yes"
    );
    assert!(!mark.exists());
    assert!(client.finish().success());
}

/// Source: the brief, "route, load, done": the three calls go through one run.
#[test]
fn route_load_and_done_answer_as_the_commands_do() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app");
    let mut client = Client::start(&h, &dir, None);
    let (failed, routed) = client.tool(
        "route",
        &json!({"need": "find why a test fails and fix the bug"}),
    );
    assert!(!failed, "{routed}");
    assert_eq!(
        routed["candidates"][0]["name"], "pack/systematic-debugging",
        "{routed}"
    );
    let (failed, loaded) = client.tool("load", &json!({"names": ["pack/systematic-debugging"]}));
    assert!(!failed, "{loaded}");
    assert_eq!(
        loaded["loaded"][0]["name"], "pack/systematic-debugging",
        "{loaded}"
    );
    let text = loaded["loaded"][0]["text"].as_str().unwrap_or_default();
    assert!(text.starts_with("---"), "SKILL.md text missing: {loaded}");
    assert_eq!(loaded["loaded"][0]["text_cut"], false, "{loaded}");
    let id = loaded["run"].as_str().unwrap().to_string();
    let (failed, done) = client.tool("done", &json!({"run": id, "outcome": "done"}));
    assert!(!failed, "{done}");
    assert_eq!(done["run"], id.as_str());
    assert_eq!(done["outcome"], "done");
    assert!(client.finish().success());
}

/// Source: ADR-0045: a route through `roj mcp` keeps followed sources current, as `/roj` does
/// in a terminal.
#[test]
fn route_brings_a_followed_sources_new_skill() {
    let h = Home::new();
    let repo = collection(
        h.dir.path(),
        "skills",
        &[("verify-code", "Verify a change.")],
    );
    h.roj()
        .args(["add", &path_arg(&repo), "--follow", "--yes"])
        .assert()
        .success();
    write(
        &repo,
        "skills/write-release-notes/SKILL.md",
        &skill_md("write-release-notes", "Write the notes for a release."),
    );
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "change"]);

    let mut client = Client::start(&h, h.dir.path(), None);
    let (failed, routed) = client.tool("route", &json!({"need": "write-release-notes"}));
    assert!(!failed, "{routed}");
    assert_eq!(
        routed["named"],
        json!(["skills/write-release-notes"]),
        "{routed}"
    );
    assert!(client.finish().success());
}

/// Source: ADR-0045, a refresh holds back the signals that end Roj only while it fetches: a host
/// that ends the server after a route must not find it deaf.
#[cfg(unix)]
#[test]
fn a_server_that_refreshed_still_ends_when_told_to() {
    use std::os::unix::process::ExitStatusExt;
    let h = Home::new();
    let repo = collection(
        h.dir.path(),
        "skills",
        &[("verify-code", "Verify a change.")],
    );
    h.roj()
        .args(["add", &path_arg(&repo), "--follow", "--yes"])
        .assert()
        .success();
    let mut client = Client::start(&h, h.dir.path(), None);
    let (failed, routed) = client.tool("route", &json!({"need": "verify-code"}));
    assert!(!failed, "{routed}");
    let told = std::process::Command::new("kill")
        .args(["-TERM", &client.child.id().to_string()])
        .status()
        .unwrap();
    assert!(told.success(), "{told}");
    // A deaf server ends too, once its input closes, but not by the signal.
    let status = client.finish();
    assert_eq!(status.signal(), Some(15), "{status}");
}

/// The projects `roj history` lists, with the runs of each.
fn projects(h: &Home) -> Vec<(String, u64)> {
    let history = ok_json(roj_in(h, h.dir.path(), "work").arg("history"));
    history["profiles"][0]["projects"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["project"].as_str().unwrap().to_string(),
                p["runs"].as_u64().unwrap(),
            )
        })
        .collect()
}

/// Source: a bug seen with Claude Desktop 19.39161.7 on Windows 11: it starts the server in its
/// own install folder, whose name changes with each update, and chat runs were recorded under it.
#[test]
fn chat_runs_from_two_versions_of_the_app_share_one_project_not_named_after_its_folder() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    for version in ["app-19.39161.7", "app-19.40210.0"] {
        let dir = h.dir.path().join("AnthropicClaude").join(version);
        std::fs::create_dir_all(&dir).unwrap();
        let mut client = Client::start(&h, &dir, None);
        let (failed, loaded) =
            client.tool("load", &json!({"names": ["pack/systematic-debugging"]}));
        assert!(!failed, "{loaded}");
        assert!(client.finish().success());
    }
    assert_eq!(projects(&h), [("no-project".to_string(), 2)]);
}

/// Source: docs/tech-spec.md, the journal's `project`: a server started inside a project
/// records that project.
#[test]
fn a_server_started_inside_a_project_records_that_project() {
    let h = Home::new();
    register(&h, &real_pack(&h));
    let dir = project(&h, "app").join("src");
    std::fs::create_dir_all(&dir).unwrap();
    let mut client = Client::start(&h, &dir, None);
    let (failed, loaded) = client.tool("load", &json!({"names": ["pack/systematic-debugging"]}));
    assert!(!failed, "{loaded}");
    assert!(client.finish().success());
    assert_eq!(projects(&h), [("app".to_string(), 1)]);
}
