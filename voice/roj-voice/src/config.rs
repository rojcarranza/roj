//! The listener's settings file and the places it keeps things.
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// Phones for the wake phrases the zh-en spotter was measured on (docs/voice.md).
/// Any other phrase needs its own `phones`.
const KNOWN_PHRASES: [(&str, &str); 2] = [
    ("first mate", "F ER1 S T M EY1 T"),
    ("hey first mate", "HH EY1 F ER1 S T M EY1 T"),
];

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Wake {
    pub phrase: String,
    pub phones: Option<String>,
    pub threshold: f32,
    pub boost: f32,
}

impl Default for Wake {
    fn default() -> Self {
        Wake {
            phrase: "First Mate".into(),
            phones: None,
            threshold: 0.3,
            boost: 1.0,
        }
    }
}

impl Wake {
    /// The keyword line the spotter reads, or an error naming what is missing.
    pub fn keyword_line(&self) -> Result<String, String> {
        let phones = match &self.phones {
            Some(p) => p.clone(),
            None => {
                let key = self.phrase.trim().to_lowercase();
                KNOWN_PHRASES
                    .iter()
                    .find(|(name, _)| *name == key)
                    .map(|(_, p)| (*p).to_string())
                    .ok_or_else(|| {
                        format!(
                            "the wake phrase \"{}\" has no known sounds; set wake.phones in the config",
                            self.phrase
                        )
                    })?
            }
        };
        Ok(format!(
            "{} :{} #{} @{}",
            phones,
            self.boost,
            self.threshold,
            self.phrase.replace(' ', "_")
        ))
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub wake: Wake,
    /// Where Claude Code works; the home folder when unset.
    pub work_dir: Option<PathBuf>,
    /// A macOS voice name for `say -v`; the system voice when unset.
    pub voice: Option<String>,
    pub silence_secs: f32,
    pub max_request_secs: f32,
    pub chime: bool,
    /// The Claude Code program to start.
    pub claude: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            wake: Wake::default(),
            work_dir: None,
            voice: None,
            silence_secs: 0.8,
            max_request_secs: 30.0,
            chime: true,
            claude: "claude".into(),
        }
    }
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        toml::from_str(text).map_err(|e| e.to_string())
    }

    /// A missing file means the defaults; a broken one is an error, never silently ignored.
    pub fn load(path: &Path) -> Result<Config, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Config::parse(&text).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    pub fn work_dir(&self, home: &Path) -> PathBuf {
        self.work_dir.clone().unwrap_or_else(|| home.to_path_buf())
    }
}

/// Folders the listener uses, all under the user's home.
pub struct Paths {
    pub home: PathBuf,
}

impl Paths {
    pub fn from_env() -> Result<Paths, String> {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        Ok(Paths { home: home.into() })
    }
    pub fn config_file(&self) -> PathBuf {
        self.home.join(".config/roj-voice/config.toml")
    }
    pub fn data_dir(&self) -> PathBuf {
        self.home.join("Library/Application Support/roj-voice")
    }
    pub fn models_dir(&self) -> PathBuf {
        self.data_dir().join("models")
    }
    pub fn wake_log(&self) -> PathBuf {
        self.data_dir().join("wake.log")
    }
    pub fn pid_file(&self) -> PathBuf {
        self.data_dir().join("roj-voice.pid")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Intent: the wake word is First Mate, at threshold 0.3 and boost 1.0 (PRD VOI-3, docs/voice.md Settings).
    #[test]
    fn default_wake_line_is_first_mate_with_its_phones() {
        let line = Wake::default().keyword_line().unwrap();
        assert_eq!(line, "F ER1 S T M EY1 T :1 #0.3 @First_Mate");
    }

    // Intent: the phrase "can be changed in the listener's config" (PRD VOI-3, docs/voice.md Settings).
    #[test]
    fn hey_first_mate_is_known_and_an_unknown_phrase_needs_phones() {
        let hey = Wake {
            phrase: "Hey First Mate".into(),
            ..Wake::default()
        };
        assert!(
            hey.keyword_line()
                .unwrap()
                .starts_with("HH EY1 F ER1 S T M EY1 T :1 #0.3")
        );
        let other = Wake {
            phrase: "Okay Roj".into(),
            ..Wake::default()
        };
        assert!(other.keyword_line().unwrap_err().contains("wake.phones"));
        let given = Wake {
            phones: Some("OW2 K EY1 R AA1 JH".into()),
            ..other
        };
        assert!(
            given
                .keyword_line()
                .unwrap()
                .starts_with("OW2 K EY1 R AA1 JH :1")
        );
    }

    // Intent: the working folder is configurable and defaults to home; a typo is an error.
    #[test]
    fn work_dir_defaults_to_home_and_unknown_keys_are_refused() {
        let home = Path::new("/Users/someone");
        assert_eq!(Config::default().work_dir(home), home);
        let c = Config::parse("work_dir = \"/work/x\"\n[wake]\nthreshold = 0.4\n").unwrap();
        assert_eq!(c.work_dir(home), Path::new("/work/x"));
        assert!((c.wake.threshold - 0.4).abs() < f32::EPSILON);
        assert!(Config::parse("wake_word = \"x\"").is_err());
    }
}
