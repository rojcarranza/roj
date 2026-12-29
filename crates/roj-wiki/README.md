# roj-wiki

Search your own Markdown documentation offline, and open only the section that answers.

An AI agent that reads whole pages pays for every token of them.
This library cuts a folder of Markdown files into sections, ranks the sections against a problem, and opens one section at a time.
It calls no model, uses no network and prints nothing.
It is the search inside [Roj](https://github.com/rojcarranza/roj), a command-line companion for AI coding agents, and needs no other part of it.

## Use it

```sh
cargo add roj-wiki
```

```rust
use roj_wiki::{Index, read, refresh, search};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A folder with one page, standing in for your documentation.
    let folder = std::env::temp_dir().join(format!("roj-wiki-example-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    std::fs::write(
        folder.join("login.md"),
        "# Login\n\nA 401 after a password reset means the cache is stale.\n",
    )?;

    // An index you kept from an earlier run, or an empty text the first time.
    let mut index = Index::from_text("", &folder.to_string_lossy());

    // Reads only the files that changed since.
    let changes = refresh(&mut index, &folder, false)?;
    if changes.worth_keeping {
        let text = index.to_text()?; // keep this where you like
        assert!(text.contains("login.md"));
    }

    // The problem, and up to a few short lines of other words for it.
    let need = "users get a 401 after a reset";
    let lines = vec!["stale login cache".to_string()];
    let wikis = [index];
    for found in search(&wikis, need, &lines, 5) {
        let text = std::fs::read_to_string(folder.join(&found.page.id))?;
        println!("{}: {}", found.page.title, found.hit(&text, need, &lines).line);
        let opened = read(&text, Some(found.section)).ok_or("the section is gone")?;
        assert_eq!(opened.title.as_deref(), Some("Login"));
        println!("{}", opened.text);
    }

    std::fs::remove_dir_all(&folder)?;
    Ok(())
}
```

## What it does

- **Cutting.** A page is cut at its `#` headings. A section over 1,600 characters is cut again where a paragraph ends, never inside a code block. The sections put back together are the page's text, byte for byte.
- **Ranking.** Words are split at punctuation and at capitals inside a name, and the whole name counts too. A word in the title counts three times, in a heading twice. The problem and each extra line rank the pages on their own (BM25), and a page's places are added up as 1 / (10 + place).
- **Search lines.** A page can have a line of the words people type when they need it. Your own AI writes it: `opening` gives the start of a page to show it, `Index::put_line` checks and keeps what it wrote (limits, no link, the page's current version), and `Index::lines_text` and `put_lines` save and load the lines. They rank the pages as one more source. A page without one is still found by its text.
- **Opening.** A page opened by name comes whole up to about 6,000 tokens; opened at a section, up to about 1,000. A longer one gives one section, at most about 2,000 tokens, and the headings of the others.
- **Keeping.** The index is text that you keep where you like. It holds each page's words, not its text, and is filled again from the files when it is damaged or from another version.

A page may say more about itself in front matter: `title`, `link` and `changed`.
The rest of the front matter is neither searched nor counted.

Files are only read, never written.
Links in the folder are not followed, and folders that start with a dot, `node_modules`, files over 2 MB and files that are not UTF-8 are left out.
Word endings are matched for English.
Headings underlined with `===` or `---` are not cut at.

## Licence

MIT
