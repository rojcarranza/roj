//! What Roj knows about Infinitary (ADR-0019): whether this shell is a crew task's, whether
//! the person's own `infinitary-axi` is installed, and where its thin skill lives. Roj reads
//! these and writes none of them.

use std::path::{Path, PathBuf};

/// A task's shell carries this key and the person's own never does. `infinitary-axi` itself
/// refuses a shell that has it, so it is the one reliable sign of a crew task.
pub(crate) const CREW_KEY: &str = "INFINITARY_AXI_KEY";

/// The host a journal line names for work done by a crewmate.
pub(crate) const HOST: &str = "infinitary";

pub(crate) const PROGRAM: &str = "infinitary-axi";

pub(crate) fn in_crew_task() -> bool {
    std::env::var_os(CREW_KEY).is_some_and(|v| !v.is_empty())
}

/// The host to write in the journal. A crew task's agent can be Claude Code or any other
/// and passes its own name, but the run belongs to Infinitary, so the flag gives way. It gives
/// way to the app whose shell this is too, because an agent can name the wrong one.
pub(crate) fn resolve_host(flag: Option<&str>) -> String {
    if in_crew_task() {
        HOST.into()
    } else {
        crate::host::app_of_shell()
            .or(flag)
            .unwrap_or("unknown")
            .into()
    }
}

/// Where Roj looks for Infinitary's data and the local door's folder: `INFINITARY_DATA`, else
/// the app's own folder for the system. The command has one more fallback, from
/// `INFINITARY_INBOX`, which Roj does not read.
fn data_dir(home: &Path) -> PathBuf {
    if let Some(d) = std::env::var_os("INFINITARY_DATA").filter(|v| !v.is_empty()) {
        return PathBuf::from(d);
    }
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/infinitary");
    }
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map_or_else(|| home.join(".config"), PathBuf::from)
        .join("infinitary")
}

/// A computer has an open door while Infinitary's app runs there as the first mate's: the app
/// writes the local door's `address` then and removes the folder when it quits. Only the file's presence is read, never the key beside it: the command
/// works through that door and nowhere else, whatever else is installed.
pub(crate) fn door_address(home: &Path) -> PathBuf {
    data_dir(home).join("local-door/address")
}

/// The folders the app keeps the command in, which are on no path. `ROJ_INFINITARY_BIN_DIRS`
/// replaces them so a test does not depend on what is installed on the computer.
fn app_folders(home: &Path) -> Vec<PathBuf> {
    if let Some(dirs) = std::env::var_os("ROJ_INFINITARY_BIN_DIRS") {
        return std::env::split_paths(&dirs).collect();
    }
    if cfg!(target_os = "macos") {
        let inside = "Infinitary.app/Contents/Resources/axi-bin";
        return vec![
            Path::new("/Applications").join(inside),
            home.join("Applications").join(inside),
        ];
    }
    vec![PathBuf::from("/opt/infinitary/resources/axi-bin")]
}

/// `infinitary-axi` on the path, else in the app's own folders.
pub(crate) fn program(home: &Path) -> Option<PathBuf> {
    crate::tool::find_program(PROGRAM).or_else(|| {
        app_folders(home)
            .into_iter()
            .map(|d| d.join(PROGRAM))
            .find(|p| crate::tool::is_runnable(p))
    })
}

/// The thin skill `infinitary-axi setup` writes: `~/.claude/skills` unless the person gave
/// `--dir`, which is not searched. Infinitary never lists it to a crewmate.
pub(crate) fn thin_skill(home: &Path) -> Option<PathBuf> {
    Some(home.join(".claude/skills").join(PROGRAM).join("SKILL.md")).filter(|p| p.is_file())
}
