//! Intent: a command held at a known point, so that a test knows what runs meanwhile and neither
//! polls nor sleeps (ADR-0037, the test hooks). Issue #79: a command that is not held fails its
//! test and never hangs it.
//! Layer: shared by the end-to-end tests of commands that run at once. What it holds are real
//! processes: the program itself, the `git` it fetches with, or a check it runs.
// This file is a private module of the test binary, so `pub` here reaches no one else.
#![allow(unreachable_pub)]
// Fixture helpers are not #[test] functions; a broken fixture should stop the test with a panic.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use super::support::*;
use std::path::{Path, PathBuf};
use std::process::Output;
use std::sync::mpsc;
use std::time::Duration;

pub use system::Pipe;

/// Longer than the two minutes a command waits for the registry lock, so that its own error
/// shows first. A command still running then is ended, and the test fails instead of
/// holding up the whole gate.
pub const LIMIT: Duration = Duration::from_secs(150);

pub const NOT_HELD: &str = "the held command did not wait to be let go";
pub const ENDED_EARLY: &str = "the held command ended before it reached its hold point";
pub const NO_LINE: &str = "a command signalled without a line, which macOS can lose";

/// The named pipes a test and the commands it runs signal through: a held command says it
/// `started` to wait and goes on at its `release`, and another says it is `waiting` for the
/// registry lock.
pub struct Gate {
    pub started: Pipe,
    pub release: Pipe,
    pub waiting: Pipe,
    dir: PathBuf,
    once: PathBuf,
    waits: bool,
}

impl Gate {
    pub fn new(h: &Home) -> Gate {
        let dir = system::folder(h).join("gate");
        let pipe = |name: &str| Pipe::at(dir.join(name));
        Gate {
            started: pipe("started"),
            release: pipe("release"),
            waiting: pipe("waiting"),
            once: h.dir.path().join("held-once"),
            waits: true,
            dir,
        }
    }

    /// A gate whose stand-in program says it is held and goes on at once.
    pub fn that_does_not_hold(h: &Home) -> Gate {
        Gate {
            waits: false,
            ..Gate::new(h)
        }
    }

    /// Has `command` hold itself where the hooks of its debug build are told to.
    pub fn holds_itself(&self, command: &mut assert_cmd::Command) {
        command.env("ROJ_TEST_PAUSE_DIR", &self.dir);
    }

    /// Has the first stand-in program that `command` starts hold it.
    pub fn holds_what_it_starts(&self, command: &mut assert_cmd::Command) {
        command
            .env("ROJ_TEST_GATE", &self.dir)
            .env("ROJ_TEST_GATE_ONCE", &self.once);
        if !self.waits {
            command.env("ROJ_TEST_GATE_OPEN", "1");
        }
    }

    /// Runs `command`, does `meanwhile` once it is held, as a person or another program would,
    /// then lets it go on.
    pub fn hold(self, mut command: assert_cmd::Command, meanwhile: impl FnOnce()) -> Output {
        enum Event {
            Started(String),
            Ended(Output),
        }
        command.timeout(LIMIT);
        let (tx, rx) = mpsc::channel();
        let (started, pipe) = (tx.clone(), self.started);
        // Left blocked, and ended with the test process, when the command is never held.
        std::thread::spawn(move || started.send(Event::Started(pipe.line())));
        std::thread::spawn(move || tx.send(Event::Ended(command.output().unwrap())));
        match rx.recv().unwrap() {
            Event::Started(line) => assert!(!line.is_empty(), "{NO_LINE}"),
            Event::Ended(out) => panic!("{ENDED_EARLY}: {out:?}"),
        }
        meanwhile();
        let release = self.release.let_go();
        let Event::Ended(out) = rx.recv().unwrap() else {
            unreachable!("the command signals once");
        };
        assert!(release.was_read(), "{NOT_HELD}: {out:?}");
        out
    }
}

/// The folder holding the stand-in program of `held_program.rs`, under the name of the `git` it
/// stands in for.
pub fn stand_in_dir() -> &'static Path {
    static DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| built("held", "git", &["tests/cli/held_program.rs"], |_, _| {}))
}

pub fn stand_in() -> PathBuf {
    stand_in_dir().join(format!("git{}", std::env::consts::EXE_SUFFIX))
}

#[cfg(unix)]
mod system {
    use super::Home;
    use std::io::{BufRead, Write};
    use std::path::{Path, PathBuf};

    /// Where the named pipes of a scratch home are.
    pub fn folder(h: &Home) -> PathBuf {
        h.dir.path().to_path_buf()
    }

    /// A named pipe a test makes for the commands it runs. Opening either end blocks until the
    /// other end is opened too.
    pub struct Pipe(PathBuf);

    impl Pipe {
        pub fn at(path: PathBuf) -> Pipe {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            super::make_fifo(&path);
            Pipe(path)
        }

        pub fn path(&self) -> &Path {
            &self.0
        }

        /// Waits for the line a command sends to signal a test. Empty means the command only
        /// opened and closed the pipe, which is no signal: macOS can lose the end of such a
        /// pipe, and its reader then waits forever.
        pub fn line(self) -> String {
            let mut line = String::new();
            std::io::BufReader::new(std::fs::File::open(self.0).unwrap())
                .read_line(&mut line)
                .unwrap();
            line
        }

        /// Lets go the command held on this pipe. On a thread, because opening the pipe waits
        /// for a reader, and a command that is not held never comes to read it.
        pub fn let_go(self) -> LetGo {
            let writer = std::thread::spawn({
                let pipe = self.0.clone();
                move || std::fs::write(pipe, "go\n")
            });
            LetGo {
                pipe: self.0,
                writer,
            }
        }
    }

    /// The release of a command that a test holds.
    pub struct LetGo {
        pipe: PathBuf,
        writer: std::thread::JoinHandle<std::io::Result<()>>,
    }

    impl LetGo {
        /// Whether the held command read its release. Ask only once that command has ended.
        pub fn was_read(self) -> bool {
            // Opening both ends never waits, and it gives a writer nobody read from its reader.
            // Then the first line left in the pipe says whether the command read its own.
            let mut left = std::fs::File::options()
                .read(true)
                .write(true)
                .open(&self.pipe)
                .unwrap();
            self.writer.join().unwrap().unwrap();
            left.write_all(b"end\n").unwrap();
            let mut line = String::new();
            std::io::BufReader::new(left).read_line(&mut line).unwrap();
            line == "end\n"
        }
    }
}

#[cfg(windows)]
mod system {
    use super::Home;
    use std::path::{Path, PathBuf};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    use tokio::net::windows::named_pipe::{NamedPipeServer, ServerOptions};
    use tokio::runtime::{Builder, Runtime};

    /// Where the named pipes of a scratch home are. Windows keeps every pipe in one place that has
    /// no folders: the rest of the path, backslashes too, is the pipe's name.
    pub fn folder(h: &Home) -> PathBuf {
        Path::new(r"\\.\pipe").join(h.dir.path().file_name().unwrap())
    }

    /// A named pipe a test makes for the commands it runs. It is there only while the test holds
    /// its end, takes one command, and keeps no bytes, so a command that writes to it waits
    /// until the test reads.
    pub struct Pipe {
        path: PathBuf,
        end: NamedPipeServer,
        runtime: Runtime,
    }

    impl Pipe {
        pub fn at(path: PathBuf) -> Pipe {
            let runtime = Builder::new_current_thread().enable_io().build().unwrap();
            let end = {
                let _inside = runtime.enter();
                ServerOptions::new()
                    .first_pipe_instance(true)
                    .max_instances(1)
                    .in_buffer_size(0)
                    .out_buffer_size(0)
                    .create(&path)
                    .unwrap()
            };
            Pipe { path, end, runtime }
        }

        pub fn path(&self) -> &Path {
            &self.path
        }

        /// Waits for the line a command sends to signal a test. Empty means the command ended or
        /// closed the pipe without one.
        pub fn line(self) -> String {
            self.runtime.block_on(async {
                self.end.connect().await.unwrap();
                let mut line = String::new();
                let _ = BufReader::new(self.end).read_line(&mut line).await;
                line
            })
        }

        /// Lets go the command held on this pipe. On a thread, because it waits for the command to
        /// open the pipe, and one that is not held never does.
        pub fn let_go(self) -> LetGo {
            let Pipe {
                path,
                mut end,
                runtime,
            } = self;
            let writer = std::thread::spawn(move || {
                let written = runtime.block_on(async {
                    end.connect().await?;
                    end.write_all(b"go\n").await
                });
                // Handed back, because the pipe goes with them.
                (written, end, runtime)
            });
            LetGo { path, writer }
        }
    }

    /// The release of a command that a test holds.
    pub struct LetGo {
        path: PathBuf,
        writer: std::thread::JoinHandle<(std::io::Result<()>, NamedPipeServer, Runtime)>,
    }

    impl LetGo {
        /// Whether the held command came to read its release. Ask only once that command has
        /// ended.
        pub fn was_read(self) -> bool {
            const PIPE_BUSY: i32 = 231;
            // The pipe takes one command, so it lets the test in only when none came.
            let Err(refused) = std::fs::File::open(&self.path) else {
                return false;
            };
            assert_eq!(refused.raw_os_error(), Some(PIPE_BUSY), "{refused}");
            self.writer.join().unwrap().0.unwrap();
            true
        }
    }
}
