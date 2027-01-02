//! Intent: Roj's file is named in the one list of `OpenCode`'s config that `OpenCode` uses, and every
//! comment, key and entry of the person stays as they wrote it (rule R8, "setting up loses nothing
//! you wrote in your own files"; ADR-0060).
//! Layer: unit, because each edit is a function of the config files in one folder.
use super::*;

const ENTRY: &str = "~/.config/opencode/roj.md";

/// The configs of a folder whose own file the list names as `ENTRY`, with no other folder.
fn configs(folder: &Path) -> Configs {
    Configs {
        folder: folder.to_path_buf(),
        own: ENTRY.into(),
        others: Vec::new(),
    }
}

fn folder(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        std::fs::write(dir.path().join(name), text).unwrap();
    }
    dir
}

/// Makes the edit `listed` names, and gives the config's name and new text.
fn add(dir: &Path) -> Option<(String, String)> {
    let (file, text) = listed(&configs(dir)).unwrap()?;
    std::fs::write(&file, &text).unwrap();
    Some((file.file_name()?.to_str()?.to_string(), text))
}

#[test]
fn comments_and_the_persons_own_list_stay_and_come_back_as_they_were() {
    for mine in [
        "{\n  // why I use this model\n  \"model\": \"a/b\", // mine\n  \"instructions\": [\n    \"~/rules.md\", // my rules\n  ],\n}\n",
        "{\n  \"instructions\": [\"~/rules.md\"]\n}\n",
        "{\n  \"$schema\": \"https://opencode.ai/config.json\"\n}",
        "{\r\n  /* mine */\r\n  \"theme\": \"dark\"\r\n}\r\n",
    ] {
        let dir = folder(&[("opencode.jsonc", mine)]);
        let (_, with) = add(dir.path()).unwrap();
        for line in mine
            .lines()
            .filter(|l| l.contains("mine") || l.contains("my rules"))
        {
            assert!(with.contains(line.trim()), "{line:?} is gone from {with}");
        }
        assert_eq!(with.matches(ENTRY).count(), 1, "{with}");
        assert!(add(dir.path()).is_none(), "asking twice changes nothing");

        let back = unlisted(&configs(dir.path())).unwrap();
        assert_eq!(back.len(), 1);
        assert_eq!(back[0].1, mine, "it comes out without a trace");
    }
}

#[test]
fn a_config_on_one_line_comes_back_with_the_same_content() {
    let mine = "{\"theme\": \"dark\"}";
    let dir = folder(&[("opencode.json", mine)]);
    add(dir.path()).unwrap();
    let back = &unlisted(&configs(dir.path())).unwrap()[0].1;
    let value = |text: &str| serde_json::from_str::<serde_json::Value>(text).unwrap();
    assert_eq!(value(back), value(mine));
}

/// A list in a later config replaces one in an earlier config, as `OpenCode` 1.19.6 was seen to do,
/// so an entry in the wrong file would hide the person's own rules or not be read.
#[test]
fn the_list_in_use_gets_the_entry_whichever_config_holds_it() {
    let (list, none) = ("{\"instructions\": [\"mine.md\"]}", "{\"theme\": \"dark\"}");
    for (files, expected) in [
        (vec![], "opencode.jsonc"),
        (vec![("opencode.json", none)], "opencode.json"),
        (
            vec![("opencode.json", list), ("opencode.jsonc", none)],
            "opencode.json",
        ),
        (
            vec![("opencode.json", list), ("opencode.jsonc", list)],
            "opencode.jsonc",
        ),
        (
            vec![("config.json", list), ("opencode.json", none)],
            "config.json",
        ),
        (
            vec![("config.json", none), ("opencode.jsonc", "\n")],
            "opencode.jsonc",
        ),
    ] {
        let dir = folder(&files);
        assert_eq!(add(dir.path()).unwrap().0, expected, "{files:?}");
    }
}

#[test]
fn a_config_opencode_could_not_read_either_is_named_and_left_alone() {
    for (text, kind) in [
        ("{nope", Kind::Parse),
        ("[]", Kind::Refused),
        ("{\"instructions\": \"mine.md\"}", Kind::Refused),
    ] {
        let dir = folder(&[("opencode.json", text)]);
        let refused = listed(&configs(dir.path())).unwrap_err();
        assert_eq!(refused.kind, kind);
        assert!(refused.message.contains("opencode.json"), "{refused:?}");
    }
    let dir = folder(&[("opencode.json", "{nope")]);
    assert!(
        unlisted(&configs(dir.path())).unwrap().is_empty(),
        "a config that does not name Roj's file is none of its business"
    );
}

/// Source: the real `OpenCode` 1.19.6, run with each of these: it left `~/.claude/CLAUDE.md` out,
/// read it, or for any other value did not start.
#[test]
fn claudes_file_is_left_out_for_each_value_opencode_takes_for_on() {
    let out = |name: &str, value: &str| leaves_claude_out(|n| (n == name).then(|| value.into()));
    for name in [
        "OPENCODE_DISABLE_CLAUDE_CODE",
        "OPENCODE_DISABLE_CLAUDE_CODE_PROMPT",
    ] {
        for value in ["1", "true", "yes", "on", "y"] {
            assert!(out(name, value), "{name}={value}");
        }
        for value in ["0", "false", "no", "off", "n", "", "TRUE", "2"] {
            assert!(!out(name, value), "{name}={value}");
        }
    }
    assert!(!out("OPENCODE_DISABLE_CLAUDE_CODE_SKILLS", "1"));
    assert!(!leaves_claude_out(|_| None));
}

/// Source: ADR-0061: the line is read once, from the folder `OpenCode` reads, also by a config that
/// was copied there with the name of the file it came from.
#[test]
fn a_config_copied_from_the_other_folder_names_the_file_of_its_own() {
    let home = Path::new(if cfg!(windows) { "C:/u" } else { "/u" });
    let usual = [home.join(".config/opencode")];
    let outside = home.with_file_name("x");
    let names = Configs::new(&outside, &usual, home);
    assert_eq!(names.own, display(&outside.join(FILE)));
    assert_eq!(names.others, [ENTRY]);

    let mine = "{\n  \"instructions\": [\n    \"~/mine.md\" // mine\n  ]\n}\n";
    let dir = folder(&[("opencode.jsonc", mine)]);
    let (_, copied) = add(dir.path()).unwrap();
    let here = Configs {
        folder: dir.path().to_path_buf(),
        ..Configs::new(&home.join("moved/opencode"), &usual, home)
    };
    let (file, text) = listed(&here).unwrap().unwrap();
    assert!(copied.contains(ENTRY) && !text.contains(ENTRY), "{text}");
    assert_eq!(text.matches("~/moved/opencode/roj.md").count(), 1, "{text}");
    assert!(
        text.contains("\"~/mine.md\"") && text.contains("// mine"),
        "{text}"
    );
    std::fs::write(&file, text).unwrap();
    assert!(
        listed(&here).unwrap().is_none(),
        "asking twice changes nothing"
    );
    assert_eq!(unlisted(&here).unwrap()[0].1, mine);

    std::fs::write(&file, copied).unwrap();
    assert_eq!(
        unlisted(&here).unwrap()[0].1,
        mine,
        "the copied name leaves too"
    );
}
