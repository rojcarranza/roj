//! Intent: the request's "separate work bitbucket so it's private": `roj wiki update` writes only
//! to a repository that is its own and asks for a sign-in, never loses a commit, and another
//! computer gets the copy back from it (ADR-0049; the approved plan's part 3, whose checks each
//! test names).
//! Layer: end to end, as in `wiki_copy.rs`, because each claim is about what a real Git
//! repository, on disk or behind a server, holds after the real program ran.
use super::*;
use crate::git_server::GitServer;

fn commit_in(repo: &Path, base: &Path, branch: &str, file: &str, text: &str) {
    let clone = base.join("someone");
    git(base, &["clone", "-q", &path_arg(repo), "someone"]);
    git(&clone, &["checkout", "-q", "-B", branch]);
    write(&clone, file, text);
    git(&clone, &["add", "-A"]);
    git(&clone, &["commit", "-q", "-m", "their own work"]);
    git(&clone, &["push", "-q", "origin", branch]);
    std::fs::remove_dir_all(clone).unwrap();
}

/// Checks: "Roj writes only to a repository that is empty or carries its marker".
#[test]
fn a_repository_that_is_not_this_copy_is_left_as_it_is() {
    let marker = "made_by = \"roj wiki update\"\nformat = 1\nspace = \"OTHER\"\nsite = \"https://wiki.example.com\"\nupdated = \"2026-12-01T00:00:00Z\"\npages = 0\n";
    for (branch, file, text) in [
        ("main", "README.md", "# My notes\n"),
        ("notes", "README.md", "# My notes\n"),
        ("main", "roj-wiki.toml", "space = \"MAVEN\"\n"),
        ("main", "roj-wiki.toml", marker),
    ] {
        let s = setup();
        commit_in(&s.repo, s.base.path(), branch, file, text);
        let before = git(&s.repo, &["for-each-ref"]);
        let said = s.refused();
        assert!(
            said.contains("so it is left as it is"),
            "{branch} {file}: {said}"
        );
        assert_eq!(git(&s.repo, &["for-each-ref"]), before, "{branch} {file}");
        assert!(
            s.doctor()
                .contains("its last update failed: the repository holds")
        );
        // It was refused before one page's text was asked for.
        assert_eq!(s.wiki.asked(), Vec::<String>::new());
    }
}

/// Checks: "replaced with a lease": a commit that arrives while this computer reads the wiki is
/// never lost, whoever made it.
#[test]
fn a_commit_that_arrives_meanwhile_stays() {
    let s = setup();
    s.update();
    let ours = git(&s.repo, &["rev-parse", "main"]);
    let base = s.base.path();
    git(base, &["init", "-q", "--bare", "elsewhere.git"]);
    let elsewhere = base.join("elsewhere.git");
    commit_in(&elsewhere, base, "main", "README.md", "their work\n");
    let theirs = git(&elsewhere, &["rev-parse", "main"]);
    let push = format!(
        "git\n-C\n{}\npush\n-q\n--force\n{}\nmain:main",
        path_arg(&elsewhere),
        path_arg(&s.repo)
    );
    write(&s.wiki.0, "meanwhile", &push);
    s.wiki.say(MEMORY, "<p>New.</p>");
    let said = s.refused();
    assert!(said.contains("updated the repository meanwhile"), "{said}");
    assert_eq!(git(&s.repo, &["rev-parse", "main"]), theirs);
    let here = std::fs::read_to_string(s.h.data().join("wiki-copies/work/maven/current"));
    assert_eq!(here.unwrap(), ours);
}

/// Checks: "a second or reset computer gets the copy back from the repository", also while the
/// wiki does not answer.
#[test]
fn another_computer_gets_the_copy_from_the_repository() {
    let s = setup();
    s.update();
    s.wiki.asked();
    let (h2, dir2) = home(&s.wiki, &s.repo);
    let done = update(&h2, &dir2, &s.wiki);
    assert_eq!([&done["added"], &done["copy"]["read"]], [0, 0], "{done}");
    let page = |hit: &Value| hit["hits"][0]["page_id"].clone();
    let need = ["wiki", "search", NEED];
    assert_eq!(page(&run(&h2, &dir2, &s.wiki, &need)), MEMORY);

    s.wiki.asked();
    write(&s.wiki.0, "fault", "0 signed-out");
    let (h3, dir3) = home(&s.wiki, &s.repo);
    refused(&h3, &dir3, &s.wiki, &["wiki", "update"]);
    assert_eq!(page(&run(&h3, &dir3, &s.wiki, &need)), MEMORY);
}

/// A server that answers every request the same way, until the test ends.
fn server(answer: &'static str) -> String {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    format!("http://{address}/team/copy.git")
}

/// Checks: "never to one that answers without a sign-in".
#[test]
fn a_repository_anyone_can_read_is_refused() {
    let base = tempfile::tempdir().unwrap();
    let wiki = Wiki::new(base.path());
    let public = server(
        "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
    );
    let private = server(
        "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"git\"\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
    );
    let broken = server(
        "HTTP/1.1 500 Internal Server Error\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
    );
    // As a server does when Roj asks the wrong address of a repository that anyone can read.
    let elsewhere =
        server("HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
    for (address, public_said, refused_said) in [
        (elsewhere, false, true),
        (public, true, false),
        (private, false, false),
        (broken, false, true),
    ] {
        let (h, dir) = home(&wiki, Path::new(&address));
        let said = refused(&h, &dir, &wiki, &["wiki", "update"]);
        assert_eq!(
            said.contains("answers without a sign-in, so"),
            public_said,
            "{said}"
        );
        assert_eq!(said.contains("cannot tell whether"), refused_said, "{said}");
        assert_eq!(wiki.asked(), Vec::<String>::new());
    }
}

/// The user's request: a "separate work bitbucket so it's private". A server that asks for a
/// sign-in is the only place an update can go besides a folder.
#[test]
fn a_private_repository_on_a_server_takes_each_update_until_anyone_can_read_it() {
    let base = tempfile::tempdir().unwrap();
    let wiki = Wiki::new(base.path());
    let repo = base.path().join("copy.git");
    git(base.path(), &["init", "-q", "--bare", "copy.git"]);
    let server = GitServer::start(base.path());
    let settings = server.sign_in(base.path());
    let (h, dir) = home(&wiki, Path::new(&server.address("copy.git")));
    let update = || {
        let mut cmd = roj(&h, &dir, &wiki);
        cmd.env("GIT_CONFIG_GLOBAL", &settings)
            .args(["wiki", "update", "maven"]);
        cmd
    };
    let commits = || git(&repo, &["rev-list", "--count", "--all"]);

    assert_eq!(ok_json(&mut update())["wikis"][0]["added"], 5);
    assert_eq!((published(&repo).len(), commits()), (8, "1".into()));
    wiki.say(MEMORY, "<p>Quokka words.</p>");
    let second = ok_json(&mut update());
    assert_eq!(second["wikis"][0]["changed"], 1, "{second}");
    assert!(text_of(&published(&repo)).contains("Quokka words."));
    assert_eq!(commits(), "1");

    let before = git(&repo, &["for-each-ref"]);
    server.let_anyone_read();
    wiki.say(MEMORY, "<p>Numbat words.</p>");
    let said = fails(&mut update()).1.to_string();
    assert!(said.contains("answers without a sign-in, so"), "{said}");
    assert_eq!(git(&repo, &["for-each-ref"]), before);
}
