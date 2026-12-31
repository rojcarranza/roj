//! Turns a page as Confluence stores it (XHTML with its own `ac:` and `ri:` elements) into
//! Markdown. Code and noformat blocks are kept letter for letter and start at the first column,
//! also inside a list, so a command can be copied as the page has it. Pictures, attachments and
//! people are left out, and e-mail addresses are masked.

use crate::markdown::{
    Block, cell, code, code_span, end_paragraph, flowing, grid, item, joined, one_line, quoted,
    web_link, wrapped,
};
use quick_xml::Reader;
use quick_xml::escape::resolve_html5_entity;
use quick_xml::events::{BytesStart, Event};
use regex_lite::Regex;
use std::sync::LazyLock;

/// Deeper elements join the one at this depth, so a page cannot use up the stack.
const DEEPEST: usize = 100;

const MASK: &str = "[e-mail address]";

/// Macros that list or show something else than the page's own text.
const LISTS: [&str; 24] = [
    "anchor",
    "attachments",
    "blog-posts",
    "change-history",
    "children",
    "content-report-table",
    "contentbylabel",
    "contributors",
    "contributors-summary",
    "favpages",
    "gallery",
    "index",
    "livesearch",
    "navmap",
    "network",
    "pagetree",
    "pagetreesearch",
    "profile",
    "profile-picture",
    "recently-updated",
    "toc",
    "toc-zone-contents",
    "userlister",
    "view-file",
];

enum Node {
    Text(String),
    Element(Element),
}

#[derive(Default)]
struct Element {
    name: String,
    attributes: Vec<(String, String)>,
    children: Vec<Node>,
}

/// The page as Markdown, or why it cannot be read.
pub(crate) fn markdown(storage: &str) -> Result<String, String> {
    let page = parse(storage)?;
    Ok(masked(&joined(&blocks(&page))))
}

/// The text with every e-mail address replaced. `git@` starts the address of a repository.
pub(crate) fn masked(text: &str) -> String {
    #[allow(clippy::expect_used, reason = "the pattern is a constant")]
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| {
        const PART: &str = r#"[^\s@<>()\[\]{}"'`,;:|/\\=.]"#;
        Regex::new(&format!(
            r"(?:{PART}|\.)+(?:@|%40)(?:{PART}+\.)+[A-Za-z]{{2,}}"
        ))
        .expect("a pattern")
    });
    if !text.contains('@') && !text.contains("%40") {
        return text.to_string();
    }
    ADDRESS
        .replace_all(text, |found: &regex_lite::Captures<'_>| {
            let address = &found[0];
            if address.starts_with("git@") {
                address.to_string()
            } else {
                MASK.to_string()
            }
        })
        .into_owned()
}

fn parse(storage: &str) -> Result<Vec<Node>, String> {
    let mut reader = Reader::from_str(storage);
    let config = reader.config_mut();
    config.check_end_names = false;
    config.allow_unmatched_ends = true;
    config.allow_dangling_amp = true;
    let mut open = vec![Element::default()];
    loop {
        let event = reader
            .read_event()
            .map_err(|_| "its text is not what Confluence stores".to_string())?;
        match event {
            Event::Start(tag) => {
                let element = element(&tag);
                if open.len() < DEEPEST {
                    open.push(element);
                } else {
                    add(&mut open, Node::Element(element));
                }
            }
            Event::Empty(tag) => add(&mut open, Node::Element(element(&tag))),
            Event::End(tag) => {
                let name = tag.name().as_ref().to_string();
                if let Some(at) = open.iter().rposition(|e| e.name == name)
                    && at > 0
                {
                    close_to(&mut open, at);
                }
            }
            Event::Text(text) => {
                let text = text.as_ref().to_string();
                add(&mut open, Node::Text(text));
            }
            Event::CData(text) => {
                let text = text.as_ref().to_string();
                add(&mut open, Node::Text(text));
            }
            Event::GeneralRef(entity) => {
                let name = entity.as_ref().to_string();
                let text = match entity.resolve_char_ref() {
                    Ok(Some(c)) => c.to_string(),
                    _ => resolve_html5_entity(&name)
                        .map_or_else(|| format!("&{name};"), str::to_string),
                };
                add(&mut open, Node::Text(text));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    close_to(&mut open, 1);
    Ok(open.pop().map(|e| e.children).unwrap_or_default())
}

fn add(open: &mut [Element], node: Node) {
    if let Some(parent) = open.last_mut() {
        parent.children.push(node);
    }
}

/// Closes the element at `at` and every one still open inside it.
fn close_to(open: &mut Vec<Element>, at: usize) {
    while open.len() > at {
        if let Some(done) = open.pop() {
            add(open, Node::Element(done));
        }
    }
}

fn element(tag: &BytesStart<'_>) -> Element {
    let attributes = tag
        .attributes()
        .with_checks(false)
        .filter_map(Result::ok)
        .map(|a| {
            let key = a.key.as_ref().to_string();
            let raw = a.value.as_ref().to_string();
            let value = quick_xml::escape::unescape_with(&raw, resolve_html5_entity)
                .map_or_else(|_| raw.clone(), std::borrow::Cow::into_owned);
            (key, value)
        })
        .collect();
    Element {
        name: tag.name().as_ref().to_string(),
        attributes,
        children: Vec::new(),
    }
}

impl Element {
    fn attribute(&self, name: &str) -> &str {
        self.attributes
            .iter()
            .find(|(k, _)| k == name)
            .map_or("", |(_, v)| v)
    }

    fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|e| e.name == name)
    }

    fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|n| match n {
            Node::Element(e) => Some(e),
            Node::Text(_) => None,
        })
    }

    fn is_macro(&self) -> bool {
        matches!(self.name.as_str(), "ac:structured-macro" | "ac:macro")
    }

    /// A macro's setting, such as a code block's language.
    fn setting(&self, name: &str) -> String {
        self.elements()
            .find(|e| e.name == "ac:parameter" && e.attribute("ac:name") == name)
            .map(|e| one_line(&e.raw()))
            .unwrap_or_default()
    }

    /// Every letter inside, as written.
    fn raw(&self) -> String {
        let mut text = String::new();
        for node in &self.children {
            match node {
                Node::Text(t) => text.push_str(t),
                Node::Element(e) if e.name == "br" => text.push('\n'),
                Node::Element(e) => text.push_str(&e.raw()),
            }
        }
        text
    }

    /// Whether it holds a code block or a table, which no table cell can.
    fn holds_code(&self) -> bool {
        self.elements().any(|e| {
            matches!(e.name.as_str(), "pre" | "ac:plain-text-body" | "table") || e.holds_code()
        })
    }

    fn is_block(&self) -> bool {
        match self.name.as_str() {
            "p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "table"
            | "pre" | "blockquote" | "hr" | "ac:task-list" | "ac:adf-extension" => true,
            _ if self.is_macro() => {
                self.child("ac:plain-text-body").is_some()
                    || self.child("ac:rich-text-body").is_some()
            }
            // The text of a link is a macro body by name alone.
            "ac:link" | "ac:image" => false,
            _ => self.elements().any(Element::is_block),
        }
    }
}

fn blocks(nodes: &[Node]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut line = String::new();
    for node in nodes {
        match node {
            Node::Element(e) if e.is_block() => {
                end_paragraph(&mut line, &mut out);
                out.extend(block(e));
            }
            node => inline(node, &mut line),
        }
    }
    end_paragraph(&mut line, &mut out);
    out
}

fn block(e: &Element) -> Vec<Block> {
    let paragraph = |text: String| vec![Block::paragraph(text)];
    match e.name.as_str() {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = usize::from(e.name.as_bytes()[1] - b'0');
            let text = one_line(&words(&e.children));
            let mut out: Vec<Block> = Vec::new();
            if !text.is_empty() {
                out = paragraph(format!("{} {text}", "#".repeat(level)));
            }
            // A macro put into a heading keeps its text under it.
            out.extend(e.elements().filter(|c| c.is_block()).flat_map(block));
            out
        }
        "ul" => list(e, |_| "- ".into()),
        "ol" => {
            let first = e.attribute("start").parse::<usize>().unwrap_or(1);
            list(e, |n| format!("{}. ", first.saturating_add(n)))
        }
        "ac:task-list" => tasks(e),
        "table" => table(e),
        "pre" => code(&e.raw(), ""),
        "blockquote" => quoted(blocks(&e.children)),
        "hr" => paragraph("---".into()),
        // Cloud stores the same content twice: for its editor, and as plain storage format.
        "ac:adf-extension" => match e.child("ac:adf-fallback") {
            Some(fallback) => blocks(&fallback.children),
            None => e
                .elements()
                .flat_map(Element::elements)
                .filter(|c| c.name == "ac:adf-content")
                .flat_map(|c| blocks(&c.children))
                .collect(),
        },
        _ if e.is_macro() => macro_blocks(e),
        _ => blocks(&e.children),
    }
}

fn macro_blocks(e: &Element) -> Vec<Block> {
    let name = e.attribute("ac:name");
    if LISTS.contains(&name) {
        return Vec::new();
    }
    let title = e.setting("title");
    let mut out = Vec::new();
    if !title.is_empty() {
        out.push(Block::paragraph(format!("**{title}**")));
    }
    if let Some(body) = e.child("ac:plain-text-body") {
        let language = if name == "code" {
            e.setting("language")
        } else {
            String::new()
        };
        out.extend(code(&body.raw(), &language));
    }
    if let Some(body) = e.child("ac:rich-text-body") {
        out.extend(blocks(&body.children));
    }
    out
}

fn list(e: &Element, mark: impl Fn(usize) -> String) -> Vec<Block> {
    let mut out = Vec::new();
    let mut n = 0;
    for child in e.elements() {
        // Some pages nest a list straight in a list, without an item around it.
        if child.name == "li" {
            out.extend(item(&mark(n), blocks(&child.children)));
            n += 1;
        } else {
            out.extend(item("  ", blocks(&child.children)));
        }
    }
    out
}

fn tasks(e: &Element) -> Vec<Block> {
    e.elements()
        .filter(|t| t.name == "ac:task")
        .flat_map(|t| {
            let status = t.child("ac:task-status").map(Element::raw);
            let done = status.is_some_and(|s| s.trim() == "complete");
            let body = t.child("ac:task-body").map(|b| blocks(&b.children));
            item(
                if done { "- [x] " } else { "- [ ] " },
                body.unwrap_or_default(),
            )
        })
        .collect()
}

fn table(e: &Element) -> Vec<Block> {
    let mut rows = Vec::new();
    collect_rows(e, &mut rows);
    if e.holds_code() {
        // Markdown's tables hold one line a cell, so the cells follow one another instead.
        return rows
            .into_iter()
            .flatten()
            .flat_map(|cell| blocks(&cell.children))
            .collect();
    }
    grid(
        rows.into_iter()
            .map(|row| {
                row.into_iter()
                    .map(|c| cell(&blocks(&c.children)))
                    .collect()
            })
            .collect(),
    )
}

fn collect_rows<'a>(e: &'a Element, rows: &mut Vec<Vec<&'a Element>>) {
    for child in e.elements() {
        match child.name.as_str() {
            "tr" => rows.push(
                child
                    .elements()
                    .filter(|c| matches!(c.name.as_str(), "td" | "th"))
                    .collect(),
            ),
            "thead" | "tbody" | "tfoot" => collect_rows(child, rows),
            _ => {}
        }
    }
}

/// The text of nodes without any block of its own.
fn words(nodes: &[Node]) -> String {
    let mut line = String::new();
    for node in nodes {
        match node {
            Node::Element(e) if e.is_macro() && e.is_block() => {}
            node => inline(node, &mut line),
        }
    }
    line
}

fn inline(node: &Node, line: &mut String) {
    let e = match node {
        Node::Text(text) => return flowing(text, line),
        Node::Element(e) => e,
    };
    match e.name.as_str() {
        "br" => line.push('\n'),
        "strong" | "b" => wrapped(&words(&e.children), "**", line),
        "em" | "i" => wrapped(&words(&e.children), "*", line),
        "code" | "tt" | "kbd" | "samp" => {
            code_span(&e.raw(), line);
        }
        "a" => anchor(e, line),
        "ac:link" => link(e, line),
        "time" => flowing(e.attribute("datetime"), line),
        "ac:image" | "ac:emoticon" | "ac:placeholder" | "ac:parameter" | "colgroup" | "style"
        | "script" => {}
        name if name.starts_with("ri:") => {}
        _ if e.is_macro() => match e.attribute("ac:name") {
            "status" => flowing(&e.setting("title"), line),
            "jira" => flowing(&e.setting("key"), line),
            _ => {}
        },
        _ => line.push_str(&words(&e.children)),
    }
}

fn anchor(e: &Element, line: &mut String) {
    let inside = words(&e.children);
    let text = one_line(&inside);
    let to = e.attribute("href").trim();
    // A person's page: its text is their name.
    if to.contains("/people/") || to.contains("/display/~") || to.contains("viewuserprofile") {
        return;
    }
    let web = to.starts_with("http://") || to.starts_with("https://");
    if !web || text == to {
        flowing(&text, line);
    } else if text.is_empty() {
        flowing(to, line);
    } else {
        web_link(&text, to, line);
    }
    space_after(&inside, line);
}

/// A link's text can end in the only space or line end between it and the next word.
fn space_after(inside: &str, line: &mut String) {
    if inside.ends_with(char::is_whitespace) {
        flowing(" ", line);
    }
}

/// A link inside the wiki: its text, else the title of the page it leads to.
fn link(e: &Element, line: &mut String) {
    if e.child("ri:user").is_some()
        || e.child("ri:space")
            .is_some_and(|s| s.attribute("ri:space-key").starts_with('~'))
    {
        return;
    }
    let own = e
        .child("ac:link-body")
        .or_else(|| e.child("ac:plain-text-link-body"))
        .map(|b| words(&b.children))
        .filter(|t| !t.trim().is_empty());
    match own {
        Some(text) => {
            flowing(&one_line(&text), line);
            space_after(&text, line);
        }
        None => {
            if let Some(page) = e.child("ri:page") {
                flowing(page.attribute("ri:content-title"), line);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    //! Intent: the approved plan: "page text with code blocks" is copied as Markdown a search
    //! cuts at headings, and "e-mail addresses in the text are masked". That no person, picture
    //! or attachment comes along is checked by `wiki_copy.rs` of the end-to-end tests.
    //! Layer: unit, because both are functions of a page's stored text.
    use super::{markdown, masked};

    /// The page is recorded from a public wiki (`fixtures/wiki/README.md`). It has headings, a
    /// table, inline code, a panel, a list of contents and blocks of code.
    #[test]
    fn a_recorded_page_reads_as_markdown() {
        let page = include_str!("../../../../fixtures/wiki/confluence/34015941.json");
        let page: serde_json::Value = serde_json::from_str(page).unwrap();
        let text = markdown(page["body"]["storage"]["value"].as_str().unwrap()).unwrap();
        let want = r#"# Current Status — GET status

## Description

Returns the current status of the WebHCat (Templeton) server. Useful for heartbeat monitoring.

## URL

`http://`*www.myserver.com*`/templeton/v1/status`

## Parameters

Only the standard parameters are accepted.

## Results

| Name | Description |
| --- | --- |
| **status** | "ok" if the WebHCat server was contacted. |
| **version** | String containing the version number similar to "v1". |

## Example

### Curl Command

```
% curl -s 'http://localhost:50111/templeton/v1/status'
```

### JSON Output

```
{
 "status": "ok",
 "version": "v1"
}
```

**Navigation Links**

Previous: Response Types (GET :version) Next: GET version

General: WebHCat Reference – WebHCat Manual – HCatalog Manual – Hive Wiki Home – [Hive Project Site](http://hive.apache.org/)
"#;
        assert_eq!(text, want);
    }

    /// A command in a step of a list is copied and run as the page has it, so nothing is put
    /// before its lines, its empty lines stay, and backticks in it do not end the block.
    #[test]
    fn code_in_a_list_keeps_every_letter() {
        let code = "if true; then\n    echo ```\n\n  fi";
        let page = format!(
            "<ol><li><p>Run:</p><ac:structured-macro ac:name=\"code\"><ac:parameter ac:name=\"language\">bash</ac:parameter><ac:plain-text-body><![CDATA[{code}]]></ac:plain-text-body></ac:structured-macro></li><li>Wait</li></ol>"
        );
        let want = format!("1. Run:\n\n````bash\n{code}\n````\n\n2. Wait\n");
        assert_eq!(markdown(&page).unwrap(), want);
    }

    #[test]
    fn an_e_mail_address_is_masked_and_the_address_of_a_repository_is_not() {
        for (text, want) in [
            (
                "ask first.last+ops@mail.example.com.",
                "ask [e-mail address].",
            ),
            ("mailto:ops%40example.com", "mailto:[e-mail address]"),
            ("<ops@example.com>", "<[e-mail address]>"),
            (
                "git clone git@example.com:a/b.git",
                "git clone git@example.com:a/b.git",
            ),
            ("@Override and 5 @ 3", "@Override and 5 @ 3"),
        ] {
            assert_eq!(masked(text), want);
        }
    }
}
