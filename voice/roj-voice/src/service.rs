//! Running at login with launchd, and stopping.
use crate::config::Paths;
use std::path::PathBuf;
use std::process::Command;

/// Folder names such as "R&D" are legal in the program, log and PATH values, and a raw `&` or `<`
/// makes the plist unreadable to launchd.
fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub const LABEL: &str = "dev.roj.voice";

/// launchd gives a login item only /usr/bin:/bin:/usr/sbin:/sbin, which finds neither `claude` nor
/// `roj` where their installers put them, so the PATH of the shell that ran `install` is kept.
pub fn plist(program: &str, log: &str, path_env: &str) -> String {
    let (program, log, path_env) = (xml(program), xml(log), xml(path_env));
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LABEL}</string>
  <key>ProgramArguments</key><array><string>{program}</string><string>run</string><string>--headless</string></array>
  <key>EnvironmentVariables</key><dict><key>PATH</key><string>{path_env}</string></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><false/>
  <key>StandardErrorPath</key><string>{log}</string>
  <key>StandardOutPath</key><string>{log}</string>
</dict>
</plist>
"#
    )
}

fn plist_path(paths: &Paths) -> PathBuf {
    paths
        .home
        .join(format!("Library/LaunchAgents/{LABEL}.plist"))
}

fn domain() -> String {
    let uid = Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok());
    format!("gui/{}", uid.unwrap_or_default().trim())
}

pub fn install(paths: &Paths) -> Result<(), String> {
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    let log = paths.data_dir().join("roj-voice.log");
    std::fs::create_dir_all(paths.data_dir()).map_err(|e| e.to_string())?;
    let path = plist_path(paths);
    std::fs::create_dir_all(path.parent().ok_or("no folder")?).map_err(|e| e.to_string())?;
    std::fs::write(
        &path,
        plist(
            &program.display().to_string(),
            &log.display().to_string(),
            &std::env::var("PATH").unwrap_or_else(|_| "/usr/bin:/bin:/usr/sbin:/sbin".into()),
        ),
    )
    .map_err(|e| e.to_string())?;
    let _ = Command::new("launchctl")
        .args(["bootout", &format!("{}/{LABEL}", domain())])
        .status();
    let ok = Command::new("launchctl")
        .args(["bootstrap", &domain()])
        .arg(&path)
        .status()
        .map_err(|e| e.to_string())?
        .success();
    if ok {
        Ok(())
    } else {
        Err("launchctl could not load the login item".into())
    }
}

/// Stop the listener and take it out of the login items.
pub fn stop(paths: &Paths) -> Result<String, String> {
    let mut said = Vec::new();
    let path = plist_path(paths);
    if path.exists() {
        let _ = Command::new("launchctl")
            .args(["bootout", &format!("{}/{LABEL}", domain())])
            .status();
        std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        said.push("removed the login item");
    }
    if let Ok(pid) = std::fs::read_to_string(paths.pid_file()) {
        let pid = pid.trim();
        if is_ours(pid) {
            let _ = Command::new("kill").arg(pid).status();
            said.push("stopped the running listener");
        }
        let _ = std::fs::remove_file(paths.pid_file());
    }
    Ok(if said.is_empty() {
        "roj-voice was not running".into()
    } else {
        said.join(" and ")
    })
}

/// A stale pid file must never make `stop` signal an unrelated program.
pub fn is_ours(pid: &str) -> bool {
    if pid.is_empty() || !pid.chars().all(|c| c.is_ascii_digit()) {
        return false;
    }
    Command::new("ps")
        .args(["-p", pid, "-o", "comm="])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains("roj-voice"))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Intent: roj-voice starts at login, headless, and logs where the user can read it (docs/voice.md, login item).
    #[test]
    fn the_login_item_runs_the_program_headless_at_load() {
        let p = plist(
            "/Users/x/.local/bin/roj-voice",
            "/Users/x/roj-voice.log",
            "/Users/x/.local/bin:/usr/bin",
        );
        assert!(p.contains("<key>PATH</key><string>/Users/x/.local/bin:/usr/bin</string>"));
        assert!(p.contains("<key>RunAtLoad</key><true/>"));
        assert!(p.contains("<string>/Users/x/.local/bin/roj-voice</string><string>run</string><string>--headless</string>"));
        assert!(p.contains("<key>Label</key><string>dev.roj.voice</string>"));
    }

    // Intent: the login item is a plist launchd can read whatever the folder names are (docs/voice.md, Install).
    #[test]
    fn program_log_and_path_are_xml_escaped() {
        let p = plist("/Users/x/R&D/roj-voice", "/Users/x/<log>", "/a&b:/c<d");
        assert!(p.contains("<string>/Users/x/R&amp;D/roj-voice</string>"));
        assert!(p.contains("<string>/Users/x/&lt;log&gt;</string>"));
        assert!(p.contains("<string>/a&amp;b:/c&lt;d</string>"));
    }

    #[test]
    fn a_pid_that_is_not_a_listener_is_never_signalled() {
        assert!(!is_ours(""));
        assert!(!is_ours("1; rm -rf"));
        assert!(!is_ours("1")); // launchd, not roj-voice
    }
}
