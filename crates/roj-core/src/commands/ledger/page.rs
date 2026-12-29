//! `roj ledger page`: the plan and the design as one HTML file beside the ledger, for a
//! person to read and mark in a review tool. The page is a view: the ledger stays the record.

use super::{LedgerIdArgs, setting};
use crate::atomic_file;
use crate::error::Result;
use crate::ledger::{self, Ledger};
use crate::manifest::Manifest;
use crate::output::Report;
use crate::paths::display;
use crate::registry::Ctx;
use crate::tool;
use crate::view::{Mark, View, friendly_path};
use serde::Serialize;
use std::fmt::Write as _;

pub fn ledger_page(ctx: &Ctx, args: &LedgerIdArgs) -> Result<LedgerPageResult> {
    let path = ledger::find(ctx, &args.id)?;
    // A save of the ledger removes the copies left beside it, and the page's own copy has the
    // same name while it is written.
    let _lock = Ledger::lock(&path)?;
    let led = Ledger::load(&path)?;
    let file = led.path.with_extension("html");
    atomic_file::write_atomic(&file, &html(&led))?;
    // The page is offered for review only when the person named a tool for it and it is
    // on this machine; otherwise the plan stays in the chat.
    // A tool counts only when registered with `roj tool add` (ADR-0010), so its outside
    // flag is known and it is on this machine.
    let tools = tool::all_tools(ctx)?;
    let review = setting(ctx, |m: &Manifest| m.string_in("plan", "review"))?
        .and_then(|name| tool::find_tool(&tools, &name).ok().cloned())
        .filter(tool::ToolInfo::ready);
    Ok(LedgerPageResult {
        id: led.id,
        profile: led.profile,
        path: display(&file),
        review_outside: review.as_ref().is_some_and(|t| t.outside),
        review_tool: review.map(|t| t.name),
    })
}

fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn html(led: &Ledger) -> String {
    let mut out = String::from(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n",
    );
    let _ = writeln!(out, "<title>Plan {}</title>", esc(&led.id));
    out.push_str(
        "<style>body{font:16px/1.5 system-ui,sans-serif;max-width:60rem;margin:2rem auto;padding:0 1rem}\
table{border-collapse:collapse;width:100%}th,td{border:1px solid #8886;padding:.4rem .6rem;text-align:left;vertical-align:top}\
pre{white-space:pre-wrap;background:#8881;padding:.8rem;border-radius:4px}.ask{font-weight:600}</style></head><body>\n",
    );
    let _ = writeln!(
        out,
        "<h1>Plan for run {}</h1>\n<p>Project {}, kind {}, revision {}, state {}.</p>",
        esc(&led.id),
        esc(&led.project),
        esc(&led.kind),
        led.revision,
        led.state.name()
    );
    let _ = writeln!(
        out,
        "<h2 id=\"words\">Your words</h2>\n<pre>{}</pre>",
        esc(&led.words)
    );
    if !led.design.is_empty() {
        let _ = writeln!(
            out,
            "<h2 id=\"design\">Design</h2>\n<pre>{}</pre>",
            esc(&led.design)
        );
    }
    out.push_str("<h2 id=\"plan\">Plan</h2>\n<table><tr><th>Step</th><th>Job</th><th>Uses</th><th>Where</th><th>State</th></tr>\n");
    for (i, s) in led.steps.iter().enumerate() {
        let n = i + 1;
        let place = if s.crew { "subagent" } else { "this chat" };
        let ask = if s.outside {
            "<br><span class=\"ask\">acts outside this machine: asks first</span>"
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "<tr id=\"step-{n}\"><td>{n}</td><td>{}</td><td>{}</td><td>{place}{ask}</td><td>{}</td></tr>",
            esc(&s.job),
            esc(&s.target()),
            s.state.name()
        );
    }
    out.push_str("</table>\n");
    let _ = writeln!(
        out,
        "<p>Touches: {}. Acts outside this machine: {}.</p>",
        esc(&led.touches.join(", ")),
        ledger::yes_no(led.outside())
    );
    out.push_str("</body></html>\n");
    out
}

#[derive(Debug, Serialize)]
pub struct LedgerPageResult {
    pub id: String,
    pub profile: String,
    pub path: String,
    /// The registered review tool that can open the page; none keeps the plan in the chat.
    pub review_tool: Option<String>,
    /// The tool acts outside the machine, so opening the page waits for a yes.
    pub review_outside: bool,
}

impl Report for LedgerPageResult {
    fn view(&self, v: &mut View) {
        v.answer(Mark::Ok, "Review page written").pairs(vec![
            ("Page", friendly_path(&self.path)),
            ("Ledger", self.id.clone()),
            ("Profile", self.profile.clone()),
        ]);
        if self.review_tool.is_none() {
            v.context("No review tool is registered: keep the plan in the chat.");
        } else if self.review_outside {
            v.context("The review tool acts outside this machine: ask before opening it.");
        }
        if let Some(n) = self.next() {
            v.next(n, None);
        }
    }

    fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!(
            "page: {}  ledger: {}  profile: {}",
            self.path, self.id, self.profile
        )];
        if self.review_tool.is_none() {
            lines.push("no review tool: keep the plan in the chat".into());
        } else if self.review_outside {
            lines.push("the review tool acts outside this machine: ask before opening it".into());
        }
        lines
    }

    fn next(&self) -> Option<String> {
        self.review_tool
            .as_ref()
            .map(|t| format!("{t} \"{}\"", self.path))
    }
}
