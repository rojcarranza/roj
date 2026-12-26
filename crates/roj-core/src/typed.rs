//! The words a person typed, given back when their shell changed them on the way to Roj.

use crate::paths::display;

/// Git Bash's own runtime, in the folder it shows as `/usr/bin`.
const RUNTIME: &str = "msys-2.0.dll";

/// `words` as they were typed. Git Bash takes words that start with a slash for a path, so
/// a Windows program asked for `/new-project` is handed `C:/Program Files/Git/new-project`.
pub fn as_typed(words: &str) -> String {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .filter(|dir| dir.join(RUNTIME).is_file())
        .filter_map(|bin| bin.parent()?.parent().map(display))
        .find_map(|root| without_root(words, &root))
        .unwrap_or_else(|| words.to_string())
}

/// `words` without the folder `root` the shell put before their first slash. Only a quote or a
/// bracket can stand in front of it: the shell leaves words that start with a letter alone, so
/// a folder further on is one the person wrote.
pub(crate) fn without_root(words: &str, root: &str) -> Option<String> {
    let start = words.find(char::is_alphanumeric)?;
    let (before, rest) = words.split_at(start);
    // An address or a drive further on makes the shell take the words for a list of paths,
    // which it writes with a backslash for each slash and `;` for each colon.
    let listed = format!("{root}/").replace('/', "\\");
    let typed = if rest.starts_with(&listed) {
        rest.replace(&listed, "/")
            .replace('\\', "/")
            .replace(';', ":")
    } else {
        let after = rest.strip_prefix(root)?;
        after.starts_with('/').then(|| after.to_string())?
    };
    Some(format!("{before}{typed}"))
}

#[cfg(test)]
mod tests {
    //! Intent: ADR-0045, `/<skill>` names a skill in Git Bash too. The pairs are what Git for
    //! Windows 2.56.1 handed a Windows program on Windows 11 for the words typed.
    use super::without_root;

    const GIT: &str = "C:/Program Files/Git";

    #[test]
    fn words_git_bash_changed_come_back_as_typed() {
        for (handed, typed) in [
            ("C:/Program Files/Git/new-project", "/new-project"),
            (
                "C:/Program Files/Git/new-project for a chord chart app",
                "/new-project for a chord chart app",
            ),
            (
                "C:/Program Files/Git/new-project, then /verify-code",
                "/new-project, then /verify-code",
            ),
            (
                "\"C:/Program Files/Git/new-project\" for an app",
                "\"/new-project\" for an app",
            ),
            (
                "(C:/Program Files/Git/new-project) for an app",
                "(/new-project) for an app",
            ),
            (
                r"C:\Program Files\Git\new-project like https;\\example.com\app",
                "/new-project like https://example.com/app",
            ),
            (
                r"C:\Program Files\Git\new-project in C;C:\Program Files\Git\work\app",
                "/new-project in C:/work/app",
            ),
        ] {
            assert_eq!(without_root(handed, GIT).as_deref(), Some(typed));
        }
    }

    #[test]
    fn words_git_bash_left_alone_stay_as_they_are() {
        for words in [
            "/new-project: a chord chart app",
            "/new-project for what?",
            "run /new-project for an app",
            "skills/new-project for an app",
            "read C:/Program Files/Git/etc/gitconfig",
            "C:/Program Files/GitHub/app has a bug",
        ] {
            assert_eq!(without_root(words, GIT), None, "{words}");
        }
    }
}
