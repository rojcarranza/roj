//! Intent: issue #307, "no skill of the pack calls one that the pack leaves out, by a reading of
//! the texts at the pack's commits": `scripts/starter-names.sh` is that reading, so a name it
//! misses is a skill that the pack can leave out unseen.
//! Layer: integration, on Linux, which has the `jq` that the script needs. The real program
//! registers the collections, which Git fetches from this folder in place of GitHub.
#![allow(clippy::disallowed_methods)]

use crate::support::{NO_GIT_SETTINGS, commit, git};
use serde_json::json;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

const SCRIPT: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../scripts/starter-names.sh"
);

/// Fixture: lines that name a skill at the starter pack's commits: a page beside the `SKILL.md` of
/// `subagent-driven-development` (MIT, Copyright (c) 2025 Jesse Vincent), and `ponytail-task-to-pr`
/// (MIT, Copyright (c) 2026 `DietrichGebert`), which names `ponytail-review` and not `ponytail`.
const SUPERPOWERS: [(&str, &str); 4] = [
    (
        "subagent-driven-development/SKILL.md",
        "\n# Subagent-Driven Development\n",
    ),
    (
        "subagent-driven-development/references/final-review.md",
        "superpowers:requesting-code-review's\n[code-reviewer.md](../../requesting-code-review/code-reviewer.md).\n\nUse superpowers:finishing-a-development-branch.\n",
    ),
    (
        "requesting-code-review/SKILL.md",
        "\n# Requesting Code Review\n",
    ),
    (
        "finishing-a-development-branch/SKILL.md",
        "\n# Finishing a Development Branch\n",
    ),
];
const PONYTAIL: [(&str, &str); 3] = [
    (
        "ponytail-task-to-pr/SKILL.md",
        "\nThen review with a fresh ponytail-review agent that posts inline comments.\n",
    ),
    ("ponytail-review/SKILL.md", "\n# Quality review\n"),
    ("ponytail/SKILL.md", "\n# Lazy mode\n"),
];

/// Stands in for `cargo run -p roj --`: the real program, but for the pack, whose commits only
/// GitHub has.
const CARGO: &str = "\
#!/usr/bin/env bash
while [ \"$1\" != -- ]; do shift; done
shift
[ \"$1\" != starter ] || exec cat \"$PACK\"
exec \"$ROJ\" \"$@\"
";

/// Source: the issue's reading. A name counts in any file of the skill, only as a whole name, and
/// only as the text was at the pack's commit.
#[test]
fn the_reading_names_each_skill_that_a_pack_skill_s_files_name() {
    let dir = tempfile::tempdir().unwrap();
    let at = |rel: &str| dir.path().join(rel);
    let mut commits = Vec::new();
    for (repository, pages) in [
        ("obra/superpowers", &SUPERPOWERS[..]),
        ("DietrichGebert/ponytail", &PONYTAIL[..]),
    ] {
        let folder = at(&format!("github/{repository}.git"));
        std::fs::create_dir_all(&folder).unwrap();
        commits.push(commit(&folder, pages));
        // As GitHub does; by default Git gives no commit but the newest of a branch.
        git(
            &folder,
            &["config", "uploadpack.allowAnySHA1InWant", "true"],
        );
    }
    let later = "\nHand the branch over to ponytail.\n";
    let folder = at("github/DietrichGebert/ponytail.git");
    commit(&folder, &[("ponytail-task-to-pr/SKILL.md", later)]);

    let pack = json!({"rows": [
        {"source": "superpowers", "commit": commits[0], "skills": ["subagent-driven-development", "requesting-code-review"]},
        {"source": "ponytail", "commit": commits[1], "skills": ["ponytail-task-to-pr"]},
        {"source": "roj", "commit": "newest", "skills": ["*"]},
    ]});
    std::fs::write(at("pack.json"), pack.to_string()).unwrap();
    std::fs::create_dir(at("bin")).unwrap();
    std::fs::write(at("bin/cargo"), CARGO).unwrap();
    std::fs::set_permissions(at("bin/cargo"), PermissionsExt::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap();
    let path = std::env::join_paths([at("bin")].into_iter().chain(std::env::split_paths(&path)));

    // Bash runs it and not its own `sh`, since dod counts the lines of a script only when Bash does.
    let out = Command::new("bash")
        .arg(SCRIPT)
        .env("PATH", path.unwrap())
        .env("PACK", at("pack.json"))
        .env("ROJ", env!("CARGO_BIN_EXE_roj"))
        .env("HOME", dir.path())
        .env("TMPDIR", dir.path())
        .envs(NO_GIT_SETTINGS)
        .env("GIT_CONFIG_COUNT", "1")
        .env(
            "GIT_CONFIG_KEY_0",
            format!("url.file://{}/.insteadOf", at("github").display()),
        )
        .env("GIT_CONFIG_VALUE_0", "https://github.com/")
        .env_remove("XDG_CONFIG_HOME")
        .env_remove("INFINITARY_AXI_KEY")
        .output()
        .unwrap();
    let failed = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{failed}");
    let read = String::from_utf8(out.stdout).unwrap();
    let [superpowers, ponytail] = &commits[..] else {
        panic!("two collections: {commits:?}")
    };
    assert_eq!(
        read,
        format!(
            "\
superpowers {superpowers} subagent-driven-development: finishing-a-development-branch requesting-code-review
superpowers {superpowers} requesting-code-review:
ponytail {ponytail} ponytail-task-to-pr: ponytail-review
"
        ),
        "{failed}"
    );
}
