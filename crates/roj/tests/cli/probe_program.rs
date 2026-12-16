//! Intent: a real program for the `roj run` tests to start. It echoes its arguments, writes
//! raw bytes to both streams and exits with the code it is given, so a test can compare what
//! Roj passes on with what a direct start gives (brief: "output and exit code unchanged").
//! Layer: not a test; `support::probe_dir` compiles it, because a shell script would differ
//! between Git Bash, WSL and the Mac and the claim is about starting a program.
// A command-line program for tests: it is allowed to print.
#![allow(clippy::print_stdout, clippy::print_stderr)]
use std::io::{Read, Write};

fn main() {
    let mut args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let code = args
        .first()
        .and_then(|a| a.to_str())
        .and_then(|a| a.parse::<i32>().ok());
    if code.is_some() {
        args.remove(0);
    }
    let mut out = std::io::stdout().lock();
    for a in &args {
        writeln!(out, "arg:{}", a.to_string_lossy()).unwrap();
    }
    out.write_all(b"\xff\x00raw\r\n").unwrap();
    if let Some(n) = std::env::var("PROBE_BIG").ok().and_then(|n| n.parse::<usize>().ok()) {
        for i in 0..n {
            writeln!(out, "line {i}").unwrap();
        }
    }
    if std::env::var_os("PROBE_STDIN").is_some() {
        let mut all = Vec::new();
        std::io::stdin().read_to_end(&mut all).unwrap();
        writeln!(out, "stdin:{}", all.len()).unwrap();
    }
    out.flush().unwrap();
    std::io::stderr().write_all(b"err:\xfe\n").unwrap();
    if let Some(mark) = std::env::var_os("PROBE_MARK") {
        std::fs::write(mark, b"ran").unwrap();
    }
    std::process::exit(code.unwrap_or(0));
}
