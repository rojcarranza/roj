//! What Jira answered, as jira-cli hands it over: one ticket as Jira's own JSON, a list as
//! jira-cli writes it.

use super::{adf, markup};
use crate::markdown::{Block, joined};
use serde::Serialize;
use serde_json::Value;

/// jira-cli lists no more tickets than this, and Jira Cloud puts no more comments in a ticket.
const AT_MOST: usize = 100;

/// Another ticket: the parent, or one that is linked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Linked {
    /// How this ticket stands to it, such as `blocks`; none for the parent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relation: Option<String>,
    pub key: String,
    pub title: String,
    pub status: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Comment {
    pub author: String,
    /// As Jira gives it, with the offset of the reader's own time zone there.
    pub created: String,
    pub text: String,
}

/// The newest comments that were asked for, oldest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Comments {
    pub shown: Vec<Comment>,
    /// How many Jira says there are.
    pub total: usize,
    /// Jira handed over fewer than were asked for and it has.
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Ticket {
    pub key: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub status: String,
    pub priority: Option<String>,
    pub title: String,
    pub description: String,
    /// The text of the field that `criteria` names; none without that setting.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub acceptance_criteria: Option<String>,
    pub parent: Option<Linked>,
    pub links: Vec<Linked>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comments: Option<Comments>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SprintTicket {
    pub key: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub status: String,
    pub priority: Option<String>,
    pub title: String,
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().trim().to_string()
}

fn name(value: &Value) -> Option<String> {
    Some(text(&value["name"])).filter(|n| !n.is_empty())
}

/// The ticket in Jira's answer, or none when it is no ticket.
pub(crate) fn ticket(answer: &str, criteria: Option<&str>, comments: usize) -> Option<Ticket> {
    let answer: Value = serde_json::from_str(answer).ok()?;
    let fields = answer.get("fields")?;
    let key = answer["key"].as_str()?.to_string();
    // Version 3 of Jira's interface gives text as a tree, and a string there is plain words.
    let cloud = fields["description"].is_object() || text(&answer["self"]).contains("/rest/api/3/");
    Some(Ticket {
        key,
        kind: name(&fields["issuetype"]).unwrap_or_default(),
        status: name(&fields["status"]).unwrap_or_default(),
        priority: name(&fields["priority"]),
        title: text(&fields["summary"]),
        description: rich(&fields["description"], cloud),
        acceptance_criteria: criteria.map(|id| rich(&fields[id], cloud)),
        parent: linked(&fields["parent"], None),
        links: list(&fields["issuelinks"])
            .iter()
            .filter_map(|l| {
                linked(&l["outwardIssue"], Some(&l["type"]["outward"]))
                    .or_else(|| linked(&l["inwardIssue"], Some(&l["type"]["inward"])))
            })
            .collect(),
        comments: (comments > 0).then(|| newest(&fields["comment"], comments, cloud)),
    })
}

/// The tickets in jira-cli's list, and whether there may be more than it hands over.
pub(crate) fn sprint(answer: &str) -> Option<(Vec<SprintTicket>, bool)> {
    let answer: Value = serde_json::from_str(answer).ok()?;
    let tickets: Vec<SprintTicket> = answer
        .as_array()?
        .iter()
        .map(|t| {
            let fields = &t["fields"];
            Some(SprintTicket {
                key: t["key"].as_str()?.to_string(),
                // jira-cli's own spelling, not Jira's.
                kind: name(&fields["issueType"]).unwrap_or_default(),
                status: name(&fields["status"]).unwrap_or_default(),
                priority: name(&fields["priority"]),
                title: text(&fields["summary"]),
            })
        })
        .collect::<Option<_>>()?;
    let more = tickets.len() >= AT_MOST;
    Some((tickets, more))
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

fn linked(ticket: &Value, relation: Option<&Value>) -> Option<Linked> {
    Some(Linked {
        relation: relation.map(text),
        key: ticket["key"].as_str()?.to_string(),
        title: text(&ticket["fields"]["summary"]),
        status: name(&ticket["fields"]["status"]),
    })
}

fn newest(field: &Value, wanted: usize, cloud: bool) -> Comments {
    let mut all: Vec<&Value> = list(&field["comments"]).iter().collect();
    // Jira numbers comments as they are written; its times are in the reader's own zone.
    all.sort_by_key(|c| c["id"].as_str().and_then(|id| id.parse::<u64>().ok()));
    let had = all.len();
    let total = field["total"]
        .as_u64()
        .and_then(|t| usize::try_from(t).ok())
        .unwrap_or(0)
        .max(had);
    Comments {
        shown: all[had.saturating_sub(wanted)..]
            .iter()
            .map(|c| Comment {
                author: text(&c["author"]["displayName"]),
                created: text(&c["created"]),
                text: rich(&c["body"], cloud),
            })
            .collect(),
        total,
        more: wanted > had && (total > had || had >= AT_MOST),
    }
}

/// A field's words as Markdown, whatever kind of field it is.
fn rich(value: &Value, cloud: bool) -> String {
    let blocks: Vec<Block> = match value {
        Value::String(words) if cloud => vec![Block::paragraph(words.trim().to_string())],
        Value::String(words) => markup::blocks(words),
        Value::Object(node) if node.get("type").is_some_and(|t| t == "doc") => adf::blocks(value),
        // A choice of a list, or a line of a checklist.
        Value::Object(_) => {
            let own = ["value", "name", "text"].map(|k| text(&value[k]));
            let own = own.into_iter().find(|t| !t.is_empty()).unwrap_or_default();
            vec![Block::paragraph(own)]
        }
        Value::Array(all) => {
            let lines = all.iter().map(|v| rich(v, cloud));
            let lines: Vec<String> = lines.map(|l| format!("- {}", l.trim_end())).collect();
            vec![Block::paragraph(lines.join("\n"))]
        }
        Value::Number(n) => vec![Block::paragraph(n.to_string())],
        Value::Bool(_) | Value::Null => Vec::new(),
    };
    joined(&blocks).trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::ticket;
    use serde_json::{Value, json};

    /// Source: the goal of the change, "acceptance criteria", and ADR-0056: a team names its own
    /// field for them. The kinds of field are those Jira's REST API lists for custom fields.
    #[test]
    fn criteria_are_read_from_each_kind_of_field() {
        for (field, wanted) in [
            (
                json!("* it saves\n* it loads"),
                Some("- it saves\n- it loads"),
            ),
            (json!({"id": "1", "value": "Reviewed"}), Some("Reviewed")),
            (
                json!([{"id": "1", "value": "Reviewed"}, {"id": "2", "name": "Tested"}, "Shown"]),
                Some("- Reviewed\n- Tested\n- Shown"),
            ),
            (json!(3), Some("3")),
            (Value::Null, Some("")),
        ] {
            let answer = json!({"key": "PAY-1", "fields": {"customfield_1": field}});
            let read = ticket(&answer.to_string(), Some("customfield_1"), 0).unwrap();
            assert_eq!(read.acceptance_criteria.as_deref(), wanted, "{field}");
        }
    }
}
