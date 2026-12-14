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
/// and passes its own name, but the run belongs to Infinitary, so the flag gives way.
pub(crate) fn resolve_host(flag: Option<&str>) -> String {
    if in_crew_task() {
        HOST.into()
    } else {
        flag.unwrap_or("unknown").into()
    }
}

/// `infinitary-axi` on the path, as a shell would find it.
pub(crate) fn program() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|d| d.join(PROGRAM))
        .find(|p| p.is_file())
}

/// The thin skill `infinitary-axi setup` writes, in the two folders it and the personal
/// skills switch read. A `--dir` of the person's own is not searched.
pub(crate) fn thin_skill(home: &Path) -> Option<PathBuf> {
    [".claude/skills", ".agents/skills"]
        .iter()
        .map(|d| home.join(d).join(PROGRAM).join("SKILL.md"))
        .find(|p| p.is_file())
}
