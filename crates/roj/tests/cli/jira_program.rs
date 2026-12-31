//! Intent: the program the ticket tests start in place of `jira`: it gives the answers `jira-cli`
//! 1.7.0 gave on two public Jiras (`fixtures/tickets/README.md`), and refuses every command line
//! but the two that only read, so a test cannot pass while Roj asks Jira for anything else.
//! Layer: not a test; `support::jira_dir` compiles it, and `int_ticket/support.rs` does.

use std::io::{Read, Write};

const DATA_CENTER: &str = include_str!("../../../../fixtures/tickets/data-center.json");
const CLOUD: &str = include_str!("../../../../fixtures/tickets/cloud.json");
const CLOUD_COMMENT: &str = include_str!("../../../../fixtures/tickets/cloud-comment.json");
const LIST: &str = include_str!("../../../../fixtures/tickets/list.json");

const MY_SPRINT: &str =
    "project is not EMPTY AND assignee = currentUser() AND sprint in openSprints()";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The test's own folder: every command line goes to a file in it, and another one names a fault.
    let told = std::path::PathBuf::from(std::env::var_os("JIRA_STAND_IN").unwrap());
    let mut log = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(told.join("asked"))
        .unwrap();
    writeln!(log, "{args:?}").unwrap();
    // A question on the terminal would hang a read, so nothing may be left to answer one.
    let mut typed = String::new();
    std::io::stdin().read_to_string(&mut typed).unwrap();
    assert!(typed.is_empty(), "Roj passed on its input");
    match std::fs::read_to_string(told.join("fault")).as_deref() {
        Ok("stall") => stall(),
        Ok("signed-out") => failed(SIGNED_OUT),
        Ok("forbidden") => failed(&SIGNED_OUT.replace("401 Unauthorized", "403 Forbidden")),
        Ok("not-public") => failed(NOT_PUBLIC),
        Ok("no-token") => failed(NO_TOKEN),
        Ok("unreachable") => failed(UNREACHABLE),
        Ok("empty") => failed(NOTHING_FOUND),
        Ok("another-program") => return println!("PROJ-1 is done"),
        // jira-cli's own limit on a list.
        Ok("hundred") => return print!("[{}]", vec![first_of_list(); 100].join(",")),
        _ => {}
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let answer = match args[..] {
        ["issue", "view", key, "--raw"] => match key {
            "FLINK-24847" => DATA_CENTER,
            "HHH-17404" => CLOUD,
            "HHH-21548" => CLOUD_COMMENT,
            _ => failed(NO_TICKET),
        },
        ["issue", "list", "--raw", "-q", MY_SPRINT] => LIST,
        _ => {
            eprintln!("not one of the two reads: {args:?}");
            std::process::exit(2);
        }
    };
    print!("{answer}");
}

/// The list's first ticket, from the `{` that opens it to the line that closes it.
fn first_of_list() -> &'static str {
    let from = LIST.find('{').unwrap();
    let to = LIST.find("\n },").unwrap() + "\n }".len();
    &LIST[from..to]
}

fn failed(said: &str) -> ! {
    eprintln!("{said}");
    std::process::exit(1);
}

/// Never answers, and says through `ROJ_TEST_TIME_IS_UP` that the time Roj gives a request has
/// passed. Roj then stops this program; should it not, the program ends by itself.
fn stall() -> ! {
    std::fs::write(std::env::var_os("ROJ_TEST_TIME_IS_UP").unwrap(), "").unwrap();
    std::thread::sleep(std::time::Duration::from_secs(300));
    std::process::exit(2);
}

const NO_TICKET: &str = "
Error:
  - Issue does not exist or you do not have permission to see it.

jira: Received unexpected response '404 Not Found'.
Please check the parameters you supplied and try again.";

/// The sprint, asked with a token that is no longer good, on a Jira 10.3 that is not public.
const NOT_PUBLIC: &str = "Error:
  - Field 'assignee' does not exist or this field cannot be viewed by anonymous users.
  - Field 'sprint' does not exist or this field cannot be viewed by anonymous users.

jira: Received unexpected response '400 Bad Request'.
Please check the parameters you supplied and try again.";

const SIGNED_OUT: &str = "
Error:
  - You do not have the permission to see the specified issue.
  - Login Required

jira: Received unexpected response '401 Unauthorized'.
Please check the parameters you supplied and try again.";

/// The start of what it prints before `jira init`, or with no token where it looks for one.
const NO_TOKEN: &str = "\u{1b}[0;33mThe tool needs a Jira API token to function.

For cloud server: you can generate the token using this link: https://id.atlassian.com/manage-profile/security/api-tokens";

const UNREACHABLE: &str = "Error: Get \"http://127.0.0.1:18431/jira/rest/api/2/issue/HUDI-1\": dial tcp 127.0.0.1:18431: connect: connection refused";

/// With the color jira-cli gives it even where no terminal reads it.
const NOTHING_FOUND: &str =
    "\u{1b}[0;31m\u{2717}\u{1b}[0m No result found for given query in project \"HUDI\"";
