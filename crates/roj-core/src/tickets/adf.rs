//! Jira Cloud's text, a tree of nodes that Atlassian calls the Atlassian Document Format, as
//! Markdown. A node of a kind this file does not know keeps the words in it.

use crate::clock;
use crate::markdown::{
    Block, cell, code, code_span, end_paragraph, flowing, grid, item, one_line, quoted, web_link,
    wrapped,
};
use serde_json::Value;

/// The blocks of a document or of any node that holds blocks.
pub(super) fn blocks(node: &Value) -> Vec<Block> {
    let mut out = Vec::new();
    let mut line = String::new();
    for child in children(node) {
        if is_block(child) {
            end_paragraph(&mut line, &mut out);
            out.extend(block(child));
        } else {
            inline(child, &mut line);
        }
    }
    end_paragraph(&mut line, &mut out);
    out
}

fn children(node: &Value) -> &[Value] {
    node["content"].as_array().map_or(&[], Vec::as_slice)
}

fn kind(node: &Value) -> &str {
    node["type"].as_str().unwrap_or_default()
}

fn attribute<'a>(node: &'a Value, name: &str) -> &'a str {
    node["attrs"][name].as_str().unwrap_or_default()
}

fn is_block(node: &Value) -> bool {
    match kind(node) {
        "text" | "hardBreak" | "mention" | "emoji" | "date" | "status" | "inlineCard"
        | "mediaInline" | "placeholder" | "inlineExtension" => false,
        "paragraph" | "heading" | "bulletList" | "orderedList" | "listItem" | "codeBlock"
        | "blockquote" | "rule" | "panel" | "table" | "expand" | "nestedExpand" | "taskList"
        | "taskItem" | "decisionList" | "decisionItem" | "mediaSingle" | "mediaGroup"
        | "blockCard" | "embedCard" => true,
        _ => !children(node).is_empty(),
    }
}

fn block(node: &Value) -> Vec<Block> {
    match kind(node) {
        "heading" => {
            let level = usize::try_from(node["attrs"]["level"].as_u64().unwrap_or(1)).unwrap_or(1);
            let text = one_line(&words(node));
            if text.is_empty() {
                Vec::new()
            } else {
                vec![Block::paragraph(format!(
                    "{} {text}",
                    "#".repeat(level.clamp(1, 6))
                ))]
            }
        }
        "bulletList" | "decisionList" => list(node, |_| "- ".into()),
        "orderedList" => {
            let first = node["attrs"]["order"].as_u64().unwrap_or(1);
            list(node, |n| format!("{}. ", first.saturating_add(n)))
        }
        "taskList" => children(node)
            .iter()
            .flat_map(|t| match kind(t) {
                "taskItem" if attribute(t, "state") == "DONE" => item("- [x] ", blocks(t)),
                "taskItem" => item("- [ ] ", blocks(t)),
                _ => item("  ", block(t)),
            })
            .collect(),
        "codeBlock" => {
            let text: String = children(node)
                .iter()
                .filter_map(|t| t["text"].as_str())
                .collect();
            code(&text, attribute(node, "language"))
        }
        "blockquote" => quoted(blocks(node)),
        "rule" => vec![Block::paragraph("---".into())],
        "expand" | "nestedExpand" => {
            let title = one_line(attribute(node, "title"));
            let mut out = Vec::new();
            if !title.is_empty() {
                out.push(Block::paragraph(format!("**{title}**")));
            }
            out.extend(blocks(node));
            out
        }
        "table" => table(node),
        "blockCard" | "embedCard" => {
            let (mut line, mut out) = (String::new(), Vec::new());
            inline(node, &mut line);
            end_paragraph(&mut line, &mut out);
            out
        }
        _ => blocks(node),
    }
}

fn list(node: &Value, mark: impl Fn(u64) -> String) -> Vec<Block> {
    (0..)
        .zip(children(node))
        .flat_map(|(n, child)| item(&mark(n), blocks(child)))
        .collect()
}

fn table(node: &Value) -> Vec<Block> {
    let rows: Vec<Vec<Vec<Block>>> = children(node)
        .iter()
        .map(|row| children(row).iter().map(blocks).collect())
        .collect();
    let holds_code = |b: &Block| b.kind == crate::markdown::Kind::Code;
    if rows.iter().flatten().flatten().any(holds_code) {
        // Markdown's tables hold one line a cell, so the cells follow one another instead.
        return rows.into_iter().flatten().flatten().collect();
    }
    grid(
        rows.iter()
            .map(|row| row.iter().map(|c| cell(c)).collect())
            .collect(),
    )
}

/// The text of a node without any block of its own.
fn words(node: &Value) -> String {
    let mut line = String::new();
    for child in children(node) {
        inline(child, &mut line);
    }
    line
}

fn inline(node: &Value, line: &mut String) {
    match kind(node) {
        "text" => text(node, line),
        "hardBreak" => line.push('\n'),
        "emoji" => flowing(either(node, "text", "shortName"), line),
        "date" => {
            let millis = &node["attrs"]["timestamp"];
            let millis = millis
                .as_i64()
                .or_else(|| millis.as_str().and_then(|t| t.parse().ok()));
            if let Some(millis) = millis {
                let day = clock::rfc3339(millis.div_euclid(1000));
                flowing(day.split('T').next().unwrap_or_default(), line);
            }
        }
        "inlineCard" | "blockCard" | "embedCard" => {
            let named = node["attrs"]["data"]["url"].as_str().unwrap_or_default();
            let url = attribute(node, "url");
            flowing(if url.is_empty() { named } else { url }, line);
        }
        // Its words tell the reader that something is missing here.
        "media" | "mediaInline" => {
            let name = one_line(either(node, "alt", "url"));
            if name.is_empty() {
                flowing("[attachment]", line);
            } else {
                flowing(&format!("[attachment: {name}]"), line);
            }
        }
        _ if children(node).is_empty() => flowing(either(node, "text", "title"), line),
        _ => line.push_str(&words(node)),
    }
}

fn either<'a>(node: &'a Value, first: &str, second: &str) -> &'a str {
    let first = attribute(node, first);
    if first.is_empty() {
        attribute(node, second)
    } else {
        first
    }
}

fn text(node: &Value, line: &mut String) {
    let marks = node["marks"].as_array().map_or(&[][..], Vec::as_slice);
    let mark = |name: &str| marks.iter().find(|m| kind(m) == name);
    let mut out = String::new();
    let plain = node["text"].as_str().unwrap_or_default();
    if mark("code").is_some() {
        code_span(plain, &mut out);
    } else {
        flowing(plain, &mut out);
    }
    for (name, around) in [("strong", "**"), ("em", "*"), ("strike", "~~")] {
        if mark(name).is_some() {
            let inside = std::mem::take(&mut out);
            wrapped(&inside, around, &mut out);
        }
    }
    let to = mark("link").map_or("", |l| attribute(l, "href").trim());
    if to.is_empty() || out.trim() == to {
        // `flowing` keeps one space of two that meet, one of the text before and one of this.
        if out.starts_with(' ') && line.ends_with([' ', '\n']) {
            out.remove(0);
        }
        line.push_str(&out);
    } else {
        let label = one_line(&out);
        flowing(if out.starts_with(' ') { " " } else { "" }, line);
        web_link(&label, to, line);
        flowing(if out.ends_with(' ') { " " } else { "" }, line);
    }
}

#[cfg(test)]
mod tests {
    use super::blocks;
    use crate::markdown::joined;

    fn markdown(document: &str) -> String {
        joined(&blocks(&serde_json::from_str(document).unwrap()))
    }

    /// Source: the goal of the change, the description "as readable Markdown", from Jira Cloud's
    /// tree of nodes, for a skill to work from.
    #[test]
    fn a_cloud_description_is_the_markdown_a_person_would_write() {
        let document = include_str!("../../../../fixtures/tickets/document.json");
        let wanted = include_str!("../../../../fixtures/tickets/document.md");
        assert_eq!(markdown(document), wanted);
    }

    /// Source: ADR-0056, no word of a ticket is lost. The kinds of node are Atlassian's, with the
    /// attributes its schema of the format gives them; the last kind is one Roj does not know.
    #[test]
    fn a_node_with_no_markdown_of_its_own_keeps_its_words() {
        for (node, wanted) in [
            (
                r#"{"type":"paragraph","content":[{"type":"mention","attrs":{"id":"5a","text":"@Ana Reyes"}},{"type":"text","text":" by "},{"type":"date","attrs":{"timestamp":"1767052800000"}},{"type":"text","text":" is "},{"type":"status","attrs":{"text":"BLOCKED","color":"red"}}]}"#,
                "@Ana Reyes by 2025-12-30 is BLOCKED\n",
            ),
            (
                r#"{"type":"taskList","content":[{"type":"taskItem","attrs":{"state":"DONE"},"content":[{"type":"text","text":"write it"}]},{"type":"taskItem","attrs":{"state":"TODO"},"content":[{"type":"text","text":"prove it"}]}]}"#,
                "- [x] write it\n- [ ] prove it\n",
            ),
            (
                r#"{"type":"panel","attrs":{"panelType":"info"},"content":[{"type":"paragraph","content":[{"type":"text","text":"read this"}]}]}"#,
                "read this\n",
            ),
            (
                r#"{"type":"expand","attrs":{"title":"Log"},"content":[{"type":"paragraph","content":[{"type":"text","text":"line"}]}]}"#,
                "**Log**\n\nline\n",
            ),
            (
                r#"{"type":"mediaSingle","content":[{"type":"media","attrs":{"type":"file","id":"1","alt":"error.png"}}]}"#,
                "[attachment: error.png]\n",
            ),
            (
                r#"{"type":"paragraph","content":[{"type":"emoji","attrs":{"shortName":":warning:"}},{"type":"text","text":" see "},{"type":"inlineCard","attrs":{"url":"https://example.com/a"}}]}"#,
                ":warning: see https://example.com/a\n",
            ),
            (
                r#"{"type":"blockCard","attrs":{"data":{"url":"https://example.com/b"}}}"#,
                "https://example.com/b\n",
            ),
            (
                r#"{"type":"paragraph","content":[{"type":"text","text":"old ","marks":[{"type":"strike"}]},{"type":"text","text":"the docs","marks":[{"type":"em"},{"type":"link","attrs":{"href":"https://example.com/c"}}]}]}"#,
                "~~old~~ [*the docs*](https://example.com/c)\n",
            ),
            (
                r#"{"type":"table","content":[{"type":"tableRow","content":[{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"Run"}]}]},{"type":"tableCell","content":[{"type":"codeBlock","attrs":{"language":"sh"},"content":[{"type":"text","text":"make\nmake test"}]}]}]}]}"#,
                "Run\n\n```sh\nmake\nmake test\n```\n",
            ),
            (
                r#"{"type":"mediaGroup","content":[{"type":"media","attrs":{"type":"file","id":"038e38ea","collection":""}}]}"#,
                "[attachment]\n",
            ),
            (
                r#"{"type":"layoutSection","content":[{"type":"layoutColumn","content":[{"type":"paragraph","content":[{"type":"text","text":"left"}]}]}]}"#,
                "left\n",
            ),
        ] {
            let document = format!(r#"{{"type":"doc","version":1,"content":[{node}]}}"#);
            assert_eq!(markdown(&document), wanted, "{node}");
        }
    }
}
