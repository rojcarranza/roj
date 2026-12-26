//! Intent: the wiki tool the lookup tests start: it gives the answers `confluence-cli` 2.31.7
//! gave on a public wiki (`fixtures/lookup/README.md`), and refuses a command line that tool was
//! not recorded with, so a test cannot pass on a flag the real one does not have.
//! Layer: not a test; `support::wiki_dir` compiles it and lays it out as npm does.
// A command-line program for tests: it is allowed to print.
#![allow(clippy::print_stdout, clippy::print_stderr)]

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
