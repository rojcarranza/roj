//! Intent: the wiki tool the lookup tests start: it gives the answers `confluence-cli` 2.31.7
//! gave on a public wiki (`fixtures/lookup/README.md`), and refuses a command line that tool was
//! not recorded with, so a test cannot pass on a flag the real one does not have.
//!
//! For the tests that copy a space (`wiki_copy.rs`) it answers `api` from a folder of pages in
//! the shape Data Center gave them, joined into lists the way its own answers were.
//! Layer: not a test; `support::wiki_dir` compiles it and lays it out as npm does.
// A command-line program for tests: it is allowed to print.
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::Path;

const HIT: &str = include_str!("../../../../fixtures/lookup/wiki/search-hit.txt");
const MISS: &str = include_str!("../../../../fixtures/lookup/wiki/search-miss.txt");
const PAGE: &str = include_str!("../../../../fixtures/lookup/wiki/page.md");
const STORAGE: &str = include_str!("../../../../fixtures/lookup/wiki/page-storage.xml");
const INFO: &str = include_str!("../../../../fixtures/lookup/wiki/info.json");

fn main() {
    if let Some(mark) = std::env::var_os("CONFLUENCE_MARK") {
        std::fs::write(mark, "started").unwrap();
    }
    if std::env::var("CONFLUENCE_DOMAIN").as_deref() == Ok("wiki.invalid") {
        eprintln!("Error: getaddrinfo ENOTFOUND wiki.invalid");
        std::process::exit(1);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    if let (Some(pages), ["--json", "api", "-X", "GET", path, fields @ ..]) =
        (std::env::var_os("WIKI_PAGES"), &args[..])
    {
        return copy_answer(Path::new(&pages), path, fields);
    }
    let answer = match args[..] {
        ["search", cql, "--cql", "--limit", "5"] if cql.contains("Java heap space") => HIT,
        ["search", _, "--cql", "--limit", "5"] => MISS,
        ["read", "4588986", "--format", "markdown"] => PAGE,
        ["read", "4588986", "--format", "storage"] => STORAGE,
        ["--json", "info", "4588986"] => INFO,
        _ => {
            eprintln!("no recorded answer for {args:?}");
            std::process::exit(2);
        }
    };
    print!("{answer}");
}

/// Answers one request the way the tool printed Data Center's answers. The folder holds `list`
/// (the numbers of the pages it lists), `<number>.json` a page, which has no `body` when the wiki
/// cannot give its text, `hidden` (the numbers of the pages this person may not view), and
/// `space.json`; `part` caps a list as a server may, `fault` has a line for each request that goes
/// wrong, its number and what, `signed-out-from` the number of the first request after the sign-in
/// ended, `meanwhile` is a command somebody runs before the list is read, a word a line, with
/// `meanwhile-input`, and `log` keeps every request.
fn copy_answer(folder: &Path, path: &str, fields: &[&str]) {
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).ok();
    if std::env::var("CONFLUENCE_READ_ONLY").as_deref() != Ok("true") {
        eprintln!("asked without the read-only mode");
        std::process::exit(2);
    }
    let fields: Vec<(&str, &str)> = fields
        .chunks(2)
        .map(|f| match f {
            ["-f", field] => field.split_once('=').expect("name=value"),
            _ => panic!("no field: {f:?}"),
        })
        .collect();
    let field = |name: &str| fields.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
    let log = read("log").unwrap_or_default();
    std::fs::write(folder.join("log"), format!("{log}{path} {fields:?}\n")).unwrap();
    let signed_out = read("signed-out-from").and_then(|n| n.parse::<usize>().ok());
    if signed_out.is_some_and(|from| log.lines().count() >= from) {
        return answer_signed_out(path);
    }
    let fault = read("fault").unwrap_or_default();
    let fault = fault
        .lines()
        .filter_map(|line| line.split_once(' '))
        .find(|(at, _)| at.parse() == Ok(log.lines().count()))
        .map(|(_, what)| what.trim().to_string());
    match fault.as_deref() {
        Some("stall") => stall(),
        Some("broken") => return refused(500, "API_ERROR", BROKEN),
        Some("unavailable") => return refused(503, "API_ERROR", UNAVAILABLE),
        Some("unreachable") => return unreachable_wiki(),
        Some("signed-out") => return refused(401, "AUTH_FAILED", "null"),
        Some("not-allowed") => return refused(403, "AUTH_FAILED", NOT_ALLOWED),
        Some("not-valid") => return refused(403, "AUTH_FAILED", NOT_VALID),
        Some("forbidden") => return refused(403, "AUTH_FAILED", r#""<html>Forbidden</html>""#),
        Some("sign-in-page") => return print!("<!DOCTYPE html><title>Log in</title>"),
        _ => {}
    }
    if let (Some(command), "content") = (read("meanwhile"), path) {
        std::fs::remove_file(folder.join("meanwhile")).unwrap();
        let mut words = command.lines();
        let mut ran = std::process::Command::new(words.next().unwrap())
            .args(words)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let input = read("meanwhile-input").unwrap_or_default();
        std::io::Write::write_all(&mut ran.stdin.take().unwrap(), input.as_bytes()).unwrap();
        assert!(ran.wait().unwrap().success(), "{command}");
    }
    let hidden = read("hidden").unwrap_or_default();
    let hidden = |id: &str| hidden.lines().any(|h| h == id);
    let shown = |id: &str| read(&format!("{id}.json")).filter(|_| !hidden(id));
    let wants_text = field("expand").is_some_and(|e| e.contains("body.storage"));
    // A list or a search leaves such a page out and does not count it, as the wiki of issue 233 did.
    let given = |page: &String| !wants_text || page.contains(r#""body":"#);
    let answer = match path {
        "content" => {
            let ids = read("list").unwrap();
            let ids: Vec<&str> = ids.lines().collect();
            let number = |name| field(name).and_then(|v| v.parse::<usize>().ok()).unwrap();
            let cap = read("part")
                .and_then(|p| p.trim().parse().ok())
                .unwrap_or(50);
            let (start, limit) = (number("start"), number("limit").min(cap));
            let to = (start + limit).min(ids.len());
            let mut pages: Vec<String> = ids[start.min(to)..to]
                .iter()
                .filter_map(|id| read(&format!("{id}.json")))
                .filter(given)
                .collect();
            let size = pages.len();
            if fault.as_deref() == Some("cut") {
                pages.pop();
            }
            let next = if to < ids.len() {
                format!(r#""next":"/rest/api/content?spaceKey=MAVEN&limit={limit}&start={to}","#)
            } else {
                String::new()
            };
            Some(format!(
                r#"{{"results":[{}],"start":{start},"limit":{limit},"size":{size},"_links":{{{next}"base":"https://wiki.example.com"}}}}"#,
                pages.join(",")
            ))
        }
        "content/search" => {
            let cql = field("cql").unwrap();
            let ids = cql
                .strip_prefix("id in (")
                .and_then(|c| c.strip_suffix(')'))
                .unwrap();
            let pages: Vec<String> = ids.split(',').filter_map(shown).filter(given).collect();
            Some(format!(
                r#"{{"results":[{}],"size":{}}}"#,
                pages.join(","),
                pages.len()
            ))
        }
        "space/MAVEN" => read("space.json"),
        _ => {
            let id = path.strip_prefix("content/");
            if id.is_some_and(hidden) {
                return refused(403, "AUTH_FAILED", NOT_ALLOWED);
            }
            let page = id.and_then(shown);
            if page.as_ref().is_some_and(|page| !given(page)) {
                return refused(500, "API_ERROR", BROKEN);
            }
            page
        }
    };
    match answer {
        Some(answer) => print!("{answer}"),
        None => refused(404, "NOT_FOUND", "null"),
    }
}

/// Never answers, and says through `ROJ_TEST_TIME_IS_UP` that the time Roj gives a request has
/// passed. Roj then stops this program; should it not, the program ends by itself.
fn stall() -> ! {
    std::fs::write(std::env::var_os("ROJ_TEST_TIME_IS_UP").unwrap(), "").unwrap();
    std::thread::sleep(std::time::Duration::from_secs(300));
    std::process::exit(2);
}

/// Data Center to a caller without a sign-in, as a public one answered on 2026-12-29: 403 for a page
/// it may not view, an empty search, and 404 for a space it does not show. That a list of pages is
/// empty too is assumed.
fn answer_signed_out(path: &str) {
    match path {
        "content" | "content/search" => print!(r#"{{"results":[],"size":0}}"#),
        _ if path.starts_with("content/") => refused(403, "AUTH_FAILED", NOT_ALLOWED),
        _ => refused(404, "NOT_FOUND", "null"),
    }
}

/// What Data Center says with a 403 for a page this person may not view, as issue 217 recorded it.
const NOT_ALLOWED: &str =
    r#"{"statusCode":403,"data":{"authorized":false,"valid":true,"allowedInReadOnlyMode":true}}"#;
const NOT_VALID: &str =
    r#"{"statusCode":403,"data":{"authorized":false,"valid":false,"allowedInReadOnlyMode":true}}"#;

/// What Data Center says with a 500, for the text of page 13850 of a public wiki on 2026-12-29.
const BROKEN: &str = r#"{"statusCode":500,"message":"Please contact your admin passing attached Log's referral number: ca113feb-a9e5-4420-a367-872ba5edaf8a","reason":"Internal Server Error"}"#;

/// What confluence-cli 2.31.7 made of a server that answered 503 with a page of HTML.
const UNAVAILABLE: &str = r#""<html><body><h1>503</h1></body></html>""#;

/// What confluence-cli 2.31.7 said of a server that took no connection.
fn unreachable_wiki() {
    eprintln!(
        r#"{{"error":"connect ECONNREFUSED 127.0.0.1:443","code":"NETWORK","status":null,"details":null}}"#
    );
    std::process::exit(1);
}

/// The tool passes on the wiki's own words as `details`.
fn refused(status: u16, code: &str, details: &str) {
    eprintln!(
        r#"{{"error":"Request failed with status code {status}","code":"{code}","status":{status},"details":{details}}}"#
    );
    std::process::exit(1);
}
