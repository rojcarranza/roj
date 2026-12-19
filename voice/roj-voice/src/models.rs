//! The speech models, fetched on first run and checked against pinned SHA-256 sums.
//! `curl` and `tar` ship with macOS, so no network or archive library is linked.
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Model {
    pub dir_name: &'static str,
    pub release_path: &'static str,
    pub sha256: &'static str,
    /// `true` for a `.tar.bz2` that unpacks to `dir_name`, `false` for one plain file.
    pub archive: bool,
}

const RELEASES: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";

pub const WAKE: Model = Model {
    dir_name: "sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20",
    release_path: "kws-models/sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20.tar.bz2",
    sha256: "68447f4fbc67e70eee3a93961f36e81e98f47aef73ce7e7ca00885c6cd3616a6",
    archive: true,
};
pub const VAD: Model = Model {
    dir_name: "silero_vad.onnx",
    release_path: "asr-models/silero_vad.onnx",
    sha256: "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
    archive: false,
};
pub const STT: Model = Model {
    dir_name: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8",
    release_path: "asr-models/sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8.tar.bz2",
    sha256: "6fc4426b54aa549a0019b8a75b8dea59164e71790a37ac56a045ad57f915f714",
    archive: true,
};

pub fn url_of(model: &Model) -> String {
    format!("{RELEASES}/{}", model.release_path)
}

pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut f = std::fs::File::open(path)?;
    std::io::copy(&mut f, &mut hasher)?;
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Where the model lives once present, fetching it first when it is not.
pub fn ensure(models_dir: &Path, model: &Model) -> Result<PathBuf, String> {
    ensure_from(models_dir, model, &url_of(model))
}

fn ensure_from(models_dir: &Path, model: &Model, url: &str) -> Result<PathBuf, String> {
    let target = models_dir.join(model.dir_name);
    if target.exists() {
        return Ok(target);
    }
    std::fs::create_dir_all(models_dir).map_err(|e| e.to_string())?;
    let download = models_dir.join(format!("{}.part", model.dir_name));
    eprintln!("roj-voice: fetching {} (first run only)", model.dir_name);
    let status = Command::new("curl")
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--output",
        ])
        .arg(&download)
        .arg(url)
        .status()
        .map_err(|e| format!("curl: {e}"))?;
    if !status.success() {
        return Err(format!("could not fetch {url}"));
    }
    let got = sha256_file(&download).map_err(|e| e.to_string())?;
    if got != model.sha256 {
        let _ = std::fs::remove_file(&download);
        return Err(format!(
            "{} failed its checksum (wanted {}, got {got}); nothing was installed",
            model.dir_name, model.sha256
        ));
    }
    if model.archive {
        // Unpack beside the target and rename it into place, so an interrupted unpack leaves
        // nothing that a later run would mistake for a finished model.
        let staging = models_dir.join(format!("{}.unpacking", model.dir_name));
        let _ = std::fs::remove_dir_all(&staging);
        std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
        let status = Command::new("tar")
            .arg("xjf")
            .arg(&download)
            .arg("-C")
            .arg(&staging)
            .status()
            .map_err(|e| format!("tar: {e}"))?;
        let _ = std::fs::remove_file(&download);
        let unpacked = staging.join(model.dir_name);
        if !status.success() || !unpacked.exists() {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(format!("could not unpack {}", model.dir_name));
        }
        std::fs::rename(&unpacked, &target).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_dir_all(&staging);
    } else {
        std::fs::rename(&download, &target).map_err(|e| e.to_string())?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Intent: models are fetched on first run and checksummed (PRD VOI-2, docs/voice.md).
    #[test]
    fn sha256_matches_the_known_digest_of_abc() {
        let dir = std::env::temp_dir().join(format!("roj-voice-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("abc");
        std::fs::write(&f, "abc").unwrap();
        assert_eq!(
            sha256_file(&f).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn every_pinned_sum_is_a_sha256_and_every_url_names_a_release_file() {
        for m in [&WAKE, &VAD, &STT] {
            assert_eq!(m.sha256.len(), 64, "{}", m.dir_name);
            assert!(m.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(
                url_of(m).starts_with("https://github.com/k2-fsa/sherpa-onnx/releases/download/")
            );
            assert!(url_of(m).contains(m.dir_name));
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("roj-voice-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A one-folder archive served from disk, with the model description that matches it.
    fn archive_in(dir: &Path, sum: Option<&str>) -> (Model, String) {
        let src = dir.join("src/tiny-model");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("tokens.txt"), "a\nb\n").unwrap();
        let tar = dir.join("tiny-model.tar.bz2");
        let ok = Command::new("tar")
            .arg("cjf")
            .arg(&tar)
            .arg("-C")
            .arg(dir.join("src"))
            .arg("tiny-model")
            .status()
            .unwrap()
            .success();
        assert!(ok);
        let sum: &'static str = Box::leak(
            sum.map_or_else(|| sha256_file(&tar).unwrap(), str::to_string)
                .into_boxed_str(),
        );
        let model = Model {
            dir_name: "tiny-model",
            release_path: "unused",
            sha256: sum,
            archive: true,
        };
        (model, format!("file://{}", tar.display()))
    }

    // Intent: a model that fails its checksum installs nothing (PRD VOI-2, docs/voice.md).
    #[test]
    fn a_wrong_checksum_installs_nothing() {
        let dir = scratch("sum");
        let (model, url) = archive_in(&dir, Some(&"0".repeat(64)));
        let models = dir.join("models");
        assert!(
            ensure_from(&models, &model, &url)
                .unwrap_err()
                .contains("checksum")
        );
        assert!(!models.join("tiny-model").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    // Intent: an interrupted first run must not leave a half-unpacked model that later runs use (an interrupted unpack).
    #[test]
    fn a_leftover_unpacking_folder_never_counts_as_the_model() {
        let dir = scratch("stage");
        let (model, url) = archive_in(&dir, None);
        let models = dir.join("models");
        std::fs::create_dir_all(models.join("tiny-model.unpacking/tiny-model")).unwrap();
        assert!(!models.join("tiny-model").exists());
        let got = ensure_from(&models, &model, &url).unwrap();
        assert_eq!(
            std::fs::read_to_string(got.join("tokens.txt")).unwrap(),
            "a\nb\n"
        );
        assert!(!models.join("tiny-model.unpacking").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
