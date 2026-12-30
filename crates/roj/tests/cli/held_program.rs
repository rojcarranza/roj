//! Intent: the program by which the tests in `held.rs` hold a command in the middle of its work:
//! it says it started, waits for its release, and then is the real git when it stands in for it.
//! Layer: not a test; `held::stand_in_dir` compiles it, because Windows starts no shell script by
//! the name `git`, and because a script needs other programs: without `cat` one held nothing, and
//! its test waited forever (issue #79).
use std::io::{BufRead, Write};

fn main() {
    let folder = std::env::var_os("ROJ_TEST_GATE").map(std::path::PathBuf::from);
    let once = std::env::var_os("ROJ_TEST_GATE_ONCE");
    if let (Some(folder), Some(once)) = (folder, once) {
        // Only the first call makes the file, so a command is held once.
        if std::fs::File::create_new(once).is_ok() {
            hold(&folder);
        }
    }
    if let Some(git) = std::env::var_os("ROJ_TEST_REAL_GIT") {
        let ended = std::process::Command::new(git)
            .args(std::env::args_os().skip(1))
            .status()
            .unwrap();
        std::process::exit(ended.code().unwrap_or(1));
    }
}

fn hold(folder: &std::path::Path) {
    // Opened as they are: Windows refuses to empty a pipe, as `std::fs::write` asks it to.
    let mut started = std::fs::File::options()
        .write(true)
        .open(folder.join("started"))
        .unwrap();
    started.write_all(b"held\n").unwrap();
    drop(started);
    if std::env::var_os("ROJ_TEST_GATE_OPEN").is_none() {
        let release = std::fs::File::open(folder.join("release")).unwrap();
        std::io::BufReader::new(release)
            .read_line(&mut String::new())
            .unwrap();
    }
}
