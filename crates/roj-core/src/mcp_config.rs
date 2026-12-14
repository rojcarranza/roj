//! The `roj` entry of an MCP host's JSON config, such as Claude Desktop's
//! `claude_desktop_config.json`. Roj adds or updates only its own entry and keeps every other
//! entry and key as the person wrote it.

use crate::atomic_file;
use crate::error::{Error, Kind, Result};
use crate::paths::display;
use serde_json::{Map, Value, json};
use std::path::Path;

const SERVER: &str = "roj";

/// The config text with Roj's entry, or why the file cannot take one.
pub(crate) fn with_entry(file: &Path, old: Option<&str>, roj: &Path) -> Result<String> {
    let mut root = match old.filter(|t| !t.trim().is_empty()) {
        None => Value::Object(Map::new()),
        Some(text) => serde_json::from_str::<Value>(text).map_err(|e| {
            Error::new(Kind::Parse, format!("{}: {e}", display(file)))
                .next("fix or move the file, then run roj setup again")
        })?,
    };
    let top = root
        .as_object_mut()
        .ok_or_else(|| not_an_object(file, "the file"))?;
    let servers = top
        .entry("mcpServers")
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
        .ok_or_else(|| not_an_object(file, "mcpServers"))?;
    let entry = json!({ "command": display(roj), "args": ["mcp"] });
    match servers.get(SERVER) {
        // An entry named roj is replaced only when it already runs `roj mcp`, such as one for a program
        // that has since moved; any other is the person's and stops setup.
        Some(have) if have != &entry && !is_roj_mcp(have) => {
            return Err(Error::new(
                Kind::Refused,
                format!(
                    "{} already has an mcpServers entry named roj that does not run `roj mcp`",
                    display(file)
                ),
            )
            .next("rename or remove that entry, then run roj setup again"));
        }
        _ => {
            servers.insert(SERVER.to_string(), entry);
        }
    }
    let mut text = serde_json::to_string_pretty(&root)
        .map_err(|e| Error::new(Kind::Internal, format!("cannot write the MCP config: {e}")))?;
    text.push('\n');
    Ok(text)
}

fn is_roj_mcp(entry: &Value) -> bool {
    entry.get("args") == Some(&json!(["mcp"]))
        && entry
            .get("command")
            .and_then(Value::as_str)
            .is_some_and(|c| Path::new(c).file_stem().is_some_and(|s| s == "roj"))
}

fn not_an_object(file: &Path, what: &str) -> Error {
    Error::new(
        Kind::Refused,
        format!("{}: {what} is not a JSON object", display(file)),
    )
    .next("fix or move the file, then run roj setup again")
}

pub(crate) fn read(file: &Path) -> Result<Option<String>> {
    atomic_file::read_to_string_if_exists(file)
}

#[cfg(test)]
mod tests {
    //! Intent: setup adds Roj's own entry to a host's config and leaves the person's other
    //! entries and key order as they were (brief: "a host is ... the MCP mode"; a config file
    //! is the person's).
    //! Layer: unit, because the edit is a pure function of the file's text.
    use super::*;

    const OLD: &str = r#"{
  "theme": "dark",
  "mcpServers": {
    "zeta": { "command": "z" },
    "alpha": { "command": "a", "args": ["--x"] }
  }
}"#;

    #[test]
    fn adds_the_entry_and_keeps_the_rest_in_order() {
        let out = with_entry(Path::new("c.json"), Some(OLD), Path::new("/bin/roj")).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(
            v["mcpServers"]["roj"],
            json!({"command": "/bin/roj", "args": ["mcp"]})
        );
        assert_eq!(v["mcpServers"]["alpha"]["args"], json!(["--x"]));
        let keys: Vec<&String> = v["mcpServers"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["zeta", "alpha", "roj"]);
        assert_eq!(v.as_object().unwrap().keys().next().unwrap(), "theme");
    }

    #[test]
    fn running_twice_changes_nothing() {
        let once = with_entry(Path::new("c.json"), Some(OLD), Path::new("/bin/roj")).unwrap();
        let twice = with_entry(Path::new("c.json"), Some(&once), Path::new("/bin/roj")).unwrap();
        assert_eq!(once, twice);
    }

    #[test]
    fn a_moved_roj_is_updated_but_another_program_named_roj_is_not() {
        let old = r#"{"mcpServers":{"roj":{"command":"/old/roj","args":["mcp"]}}}"#;
        let out = with_entry(Path::new("c.json"), Some(old), Path::new("/new/roj")).unwrap();
        assert!(out.contains("/new/roj") && !out.contains("/old/roj"));
        let other = r#"{"mcpServers":{"roj":{"command":"node","args":["x.js"]}}}"#;
        let err = with_entry(Path::new("c.json"), Some(other), Path::new("/new/roj")).unwrap_err();
        assert_eq!(err.kind, Kind::Refused);
    }

    #[test]
    fn a_file_that_is_not_json_is_refused() {
        let err =
            with_entry(Path::new("c.json"), Some("{nope"), Path::new("/bin/roj")).unwrap_err();
        assert_eq!(err.kind, Kind::Parse);
    }
}
