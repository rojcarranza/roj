//! Followed sources (ADR-0045): the sources this computer keeps current as `/roj` routes.
//! Only the computer's own `roj.toml` can follow one, because a project's file arrives with
//! cloned code and following accepts that source's scripts without asking.

use crate::commands::update;
use crate::manifest::{Manifest, Source};
use crate::registry::Ctx;
use std::time::{Duration, Instant};

/// What a route waits for its followed sources, fetches and registry lock together.
const BUDGET: Duration = Duration::from_secs(5);

/// The followed sources. Following needs the whole collection, so that a skill added
/// upstream arrives.
pub(crate) fn sources(ctx: &Ctx) -> crate::error::Result<Vec<Source>> {
    Ok(Manifest::load(&ctx.machine().manifest)?
        .sources()
        .into_iter()
        .filter(|s| s.follow && s.whole())
        .collect())
}

/// Updates the followed sources and returns one line when there is something to say. It never
/// fails: whatever goes wrong, the copy already here is what the route uses.
pub(crate) fn refresh(ctx: &Ctx) -> Option<String> {
    let deadline = Instant::now() + BUDGET;
    let line = match sources(ctx) {
        Ok(s) if s.is_empty() => return None,
        Ok(s) => update::refresh(ctx, &s, deadline),
        Err(e) => Err(e),
    };
    line.unwrap_or_else(|e| Some(not_refreshed("followed sources", &e)))
        .map(|l| l.replace(['\r', '\n'], " "))
}

/// The command that follows `repo`. It names the ref, because without one the source would move
/// to the default branch and take its scripts.
pub(crate) fn command(repo: &str, git_ref: Option<&str>) -> String {
    let at = git_ref.map_or_else(String::new, |r| format!(" --ref {r}"));
    format!("roj add {repo}{at} --follow")
}

/// The commands that follow a registered source again, whole and at the ref it has.
pub(crate) fn again(source: &Source) -> String {
    let add = command(&source.repo, source.git_ref.as_deref());
    format!("roj remove {}, then {add}", source.name)
}

pub(crate) fn not_refreshed(what: &str, why: &crate::error::Error) -> String {
    format!("{what} not refreshed, using the copy here: {}", why.message)
}
