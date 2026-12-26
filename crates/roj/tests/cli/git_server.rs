//! Intent: the Git web server the test of a private repository copies to: the installed Git's own
//! `http-backend` behind a password, as a host serves a private repository (the user's request,
//! "have separate work bitbucket so it's private").
//! Layer: not a test; `wiki_copy.rs` starts it.
#![allow(clippy::unwrap_used)]

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::support::NO_GIT_SETTINGS;

/// `someone:river` as a browser and Git send it.
const SIGN_IN: &str = "Basic c29tZW9uZTpyaXZlcg==";

pub(crate) struct GitServer {
    host: String,
    open: Arc<AtomicBool>,
}

impl GitServer {
    /// Serves every repository in `folder` until the test ends, to those who sign in.
    pub(crate) fn start(folder: &Path) -> GitServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let host = listener.local_addr().unwrap().to_string();
        let open = Arc::new(AtomicBool::new(false));
        let (folder, anyone) = (folder.to_path_buf(), open.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                answer(stream.unwrap(), &folder, anyone.load(Ordering::SeqCst));
            }
        });
        GitServer { host, open }
    }

    pub(crate) fn address(&self, repo: &str) -> String {
        format!("http://{}/{repo}", self.host)
    }

    /// Git settings that hold the sign-in, as a person's own do. The empty helper comes first:
    /// Git hands an accepted sign-in to every helper it knows, and a computer's own may be its
    /// keychain.
    pub(crate) fn sign_in(&self, folder: &Path) -> PathBuf {
        let kept = folder.join("sign-ins");
        std::fs::write(&kept, format!("http://someone:river@{}\n", self.host)).unwrap();
        let settings = folder.join("git-settings");
        let kept = kept.to_string_lossy().replace('\\', "/");
        let text = format!("[credential]\n\thelper =\n\thelper = \"store --file='{kept}'\"\n");
        std::fs::write(&settings, text).unwrap();
        settings
    }

    pub(crate) fn let_anyone_read(&self) {
        self.open.store(true, Ordering::SeqCst);
    }
}

/// Answers the one request of a connection.
fn answer(stream: TcpStream, folder: &Path, open: bool) {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let asked: Vec<String> = line.split_whitespace().map(str::to_string).collect();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let Some((name, value)) = line.split_once(':') else {
            break;
        };
        headers.push((name.to_ascii_lowercase(), value.trim().to_string()));
    }
    let header = |name: &str| {
        let found = headers.iter().find(|(n, _)| n == name);
        found.map_or("", |(_, v)| v.as_str())
    };
    let mut body = vec![0; header("content-length").parse().unwrap_or(0)];
    reader.read_exact(&mut body).unwrap();
    let mut stream = reader.into_inner();
    let signed_in = header("authorization") == SIGN_IN;
    if !signed_in && !open {
        let refused = "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"git\"\r\nConnection: close\r\nContent-Length: 0\r\n\r\n";
        stream.write_all(refused.as_bytes()).unwrap();
        return;
    }
    let (path, query) = asked[1].split_once('?').unwrap_or((&asked[1], ""));
    let mut backend = Command::new("git");
    backend
        .arg("http-backend")
        .envs(NO_GIT_SETTINGS)
        .env("GIT_PROJECT_ROOT", folder)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        .env("REQUEST_METHOD", &asked[0])
        .env("PATH_INFO", path)
        .env("QUERY_STRING", query)
        .env("CONTENT_TYPE", header("content-type"))
        .env("CONTENT_LENGTH", body.len().to_string())
        .env("HTTP_CONTENT_ENCODING", header("content-encoding"))
        .env("HTTP_GIT_PROTOCOL", header("git-protocol"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    if signed_in {
        // Without a name the backend takes no push.
        backend.env("REMOTE_USER", "someone");
    }
    let mut backend = backend.spawn().unwrap();
    backend.stdin.take().unwrap().write_all(&body).unwrap();
    let out = backend.wait_with_output().unwrap().stdout;
    // The backend gives the status as a header of its own, and none when all is well.
    let status = out.strip_prefix(b"Status: ").map_or("200 OK".into(), |s| {
        String::from_utf8_lossy(s.split(|b| *b == b'\r').next().unwrap()).into_owned()
    });
    let start = format!("HTTP/1.1 {status}\r\nConnection: close\r\n");
    stream.write_all(start.as_bytes()).unwrap();
    stream.write_all(&out).unwrap();
}
