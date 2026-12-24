//! The speech models, fetched on first run and checked against pinned SHA-256 sums.
//! `curl` and `tar` ship with macOS, so no network or archive library is linked.
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Model {
    pub dir_name: &'static str,
    pub source: Source,
}

pub enum Source {
    /// A sherpa-onnx release file: a `.tar.bz2` that unpacks to `dir_name` when `archive`, one
    /// plain file otherwise.
    Release {
        path: &'static str,
        sha256: &'static str,
        archive: bool,
    },
    /// Files of a Hugging Face repository at one commit, fetched into the folder `dir_name`, each
    /// as (name, SHA-256).
    Commit {
        repo: &'static str,
        commit: &'static str,
        files: &'static [(&'static str, &'static str)],
    },
}

const RELEASES: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download";

pub const WAKE: Model = Model {
    dir_name: "sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20",
    source: Source::Release {
        path: "kws-models/sherpa-onnx-kws-zipformer-zh-en-3M-2025-12-20.tar.bz2",
        sha256: "68447f4fbc67e70eee3a93961f36e81e98f47aef73ce7e7ca00885c6cd3616a6",
        archive: true,
    },
};
pub const VAD: Model = Model {
    dir_name: "silero_vad.onnx",
    source: Source::Release {
        path: "asr-models/silero_vad.onnx",
        sha256: "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6",
        archive: false,
    },
};
/// sherpa-onnx replaces a release file under the same name when it exports a model again, as it
/// did with this one on 2026-12-24, which fails the pinned sum on every first run. A Hugging Face
/// commit never changes; this one holds the files the release file had when the listener was
/// pinned and measured (ADR-0043).
pub const STT: Model = Model {
    dir_name: "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8",
    source: Source::Commit {
        repo: "csukuangfj/sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8",
        commit: "84b478d541cdbf0c296a7ab5f1e20a6f8f998114",
        files: &[
            (
                "encoder.int8.onnx",
                "92a10bd9c23936ea0566c29f963bc57c2a5df4261b6a8921c39abea66557ca8b",
            ),
            (
                "decoder.int8.onnx",
                "4d097bae3bac5c96018d5293ba39f1b657296102b142affda40378f38b020f41",
            ),
            (
                "joiner.int8.onnx",
                "77a29f3e5ac7d37074e0af465391b80f314015d5b97f0f90c6c7767f1d56f428",
            ),
            (
                "tokens.txt",
                "ec182b70dd42113aff6c5372c75cac58c952443eb22322f57bbd7f53977d497d",
            ),
        ],
    },
};

/// The release file's address, or for a commit the folder its file names are appended to.
pub fn url_of(model: &Model) -> String {
    match model.source {
        Source::Release { path, .. } => format!("{RELEASES}/{path}"),
        Source::Commit { repo, commit, .. } => {
            format!("https://huggingface.co/{repo}/resolve/{commit}")
        }
    }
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

/// Download `url` to `dest` and keep it only when its sum is `sha256`; `name` is what an error
/// calls it.
fn fetch(url: &str, dest: &Path, sha256: &str, name: &str) -> Result<(), String> {
    let status = Command::new("curl")
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--output",
        ])
        .arg(dest)
        .arg(url)
        .status()
        .map_err(|e| format!("curl: {e}"))?;
    if !status.success() {
        return Err(format!("could not fetch {url}"));
    }
    let got = sha256_file(dest).map_err(|e| e.to_string())?;
    if got != sha256 {
        let _ = std::fs::remove_file(dest);
        return Err(format!(
            "{name} failed its checksum (wanted {sha256}, got {got}); nothing was installed"
        ));
    }
    Ok(())
}

fn ensure_from(models_dir: &Path, model: &Model, url: &str) -> Result<PathBuf, String> {
    let target = models_dir.join(model.dir_name);
    if target.exists() {
        return Ok(target);
    }
    std::fs::create_dir_all(models_dir).map_err(|e| e.to_string())?;
    eprintln!("roj-voice: fetching {} (first run only)", model.dir_name);
    match model.source {
        Source::Release {
            sha256, archive, ..
        } => {
            let download = models_dir.join(format!("{}.part", model.dir_name));
            fetch(url, &download, sha256, model.dir_name)?;
            if archive {
                // Unpack beside the target and rename it into place, so an interrupted unpack
                // leaves nothing that a later run would mistake for a finished model.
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
        }
        Source::Commit { files, .. } => {
            // Fetch into a staging folder and rename it into place once every file passes, for
            // the same reason as an unpack.
            let staging = models_dir.join(format!("{}.fetching", model.dir_name));
            let _ = std::fs::remove_dir_all(&staging);
            std::fs::create_dir_all(&staging).map_err(|e| e.to_string())?;
            for (file, sha256) in files {
                let name = format!("{}/{file}", model.dir_name);
                if let Err(e) = fetch(&format!("{url}/{file}"), &staging.join(file), sha256, &name)
                {
                    let _ = std::fs::remove_dir_all(&staging);
                    return Err(e);
                }
            }
            std::fs::rename(&staging, &target).map_err(|e| e.to_string())?;
        }
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Intent: models are fetched on first run and checksummed (docs/voice.md, Install).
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

    fn is_hex(text: &str, len: usize) -> bool {
        text.len() == len && text.chars().all(|c| c.is_ascii_hexdigit())
    }

    // Intent: each model is pinned to one download, so a first run installs only the files the
    // sums name (docs/voice.md, Install); a branch name such as main would follow a re-upload (roj #97).
    #[test]
    fn every_pinned_sum_is_a_sha256_and_every_url_names_one_fixed_download() {
        for m in [&WAKE, &VAD, &STT] {
            match m.source {
                Source::Release { sha256, .. } => {
                    assert!(is_hex(sha256, 64), "{}", m.dir_name);
                    assert!(
                        url_of(m).starts_with(
                            "https://github.com/k2-fsa/sherpa-onnx/releases/download/"
                        )
                    );
                    assert!(url_of(m).contains(m.dir_name));
                }
                Source::Commit { commit, files, .. } => {
                    assert!(is_hex(commit, 40), "{}", m.dir_name);
                    assert!(url_of(m).starts_with("https://huggingface.co/"));
                    assert!(url_of(m).ends_with(&format!("/resolve/{commit}")));
                    assert!(!files.is_empty());
                    for (file, sha256) in files {
                        assert!(is_hex(sha256, 64), "{}/{file}", m.dir_name);
                    }
                }
            }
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
            source: Source::Release {
                path: "unused",
                sha256: sum,
                archive: true,
            },
        };
        (model, format!("file://{}", tar.display()))
    }

    /// The first lines of the Parakeet model's own tokens.txt.
    const TOKENS: &str = "<unk> 0\n\u{2581}t 1\n\u{2581}th 2\n";

    /// A commit's files served from a folder on disk, with the model description that matches
    /// them unless `wrong` names a file whose pinned sum is wrong.
    fn commit_in(dir: &Path, wrong: Option<&str>) -> (Model, String) {
        let src = dir.join("commit");
        std::fs::create_dir_all(&src).unwrap();
        let mut files = Vec::new();
        for (file, text) in [("tokens.txt", TOKENS), ("README.md", "# Introduction\n")] {
            std::fs::write(src.join(file), text).unwrap();
            let sum = if wrong == Some(file) {
                "0".repeat(64)
            } else {
                sha256_file(&src.join(file)).unwrap()
            };
            files.push((file, &*Box::leak(sum.into_boxed_str())));
        }
        let model = Model {
            dir_name: "tiny-model",
            source: Source::Commit {
                repo: "unused",
                commit: "unused",
                files: Box::leak(files.into_boxed_slice()),
            },
        };
        (model, format!("file://{}", src.display()))
    }

    // Intent: a model that fails its checksum installs nothing (docs/voice.md, Install), also
    // when it is fetched file by file and an earlier file passed.
    #[test]
    fn one_wrong_file_installs_none_of_a_commit_model() {
        let dir = scratch("commit-sum");
        let (model, url) = commit_in(&dir, Some("README.md"));
        let models = dir.join("models");
        let err = ensure_from(&models, &model, &url).unwrap_err();
        assert!(
            err.contains("tiny-model/README.md failed its checksum"),
            "{err}"
        );
        assert!(!models.join("tiny-model").exists());
        assert!(!models.join("tiny-model.fetching").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    // Intent: an interrupted first run must not leave a half-fetched model that later runs use.
    #[test]
    fn a_leftover_fetching_folder_never_counts_as_the_model() {
        let dir = scratch("commit-stage");
        let (model, url) = commit_in(&dir, None);
        let models = dir.join("models");
        let leftover = models.join("tiny-model.fetching");
        std::fs::create_dir_all(&leftover).unwrap();
        std::fs::write(leftover.join("tokens.txt"), "<unk> 0\n").unwrap();
        std::fs::write(leftover.join("encoder.int8.onnx"), "cut off").unwrap();
        let got = ensure_from(&models, &model, &url).unwrap();
        let mut names: Vec<_> = std::fs::read_dir(&got)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["README.md", "tokens.txt"]);
        assert_eq!(
            std::fs::read_to_string(got.join("tokens.txt")).unwrap(),
            TOKENS
        );
        assert!(!leftover.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    // Intent: a model that fails its checksum installs nothing (docs/voice.md, Install).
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

    // Intent: a first run fetches every model and each passes its pinned sum (roj #97: the
    // Parakeet release file was replaced upstream under the same name and failed every first run).
    #[test]
    #[ignore = "fetches about 700 MB from the models' hosts; run with --run-ignored only"]
    fn every_pinned_model_is_what_its_host_serves() {
        let dir = scratch("probe");
        let models = dir.join("models");
        for m in [&WAKE, &VAD, &STT] {
            let got = ensure(&models, m).unwrap_or_else(|e| panic!("{e}"));
            assert!(got.exists(), "{}", m.dir_name);
        }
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
