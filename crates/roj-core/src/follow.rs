//! Followed sources (ADR-0045): the sources this computer keeps current as `/roj` routes.
//! Only the computer's own `roj.toml` can follow one, because a project's file arrives with
//! cloned code and following accepts that source's scripts without asking.

use crate::again;
use crate::commands::update;
use crate::manifest::{Manifest, Source};
use crate::registry::Ctx;
use std::time::{Duration, Instant};

/// What a route waits for its followed sources, fetches and registry lock together.
const BUDGET: Duration = Duration::from_secs(5);

/// `BUDGET`, or the seconds a test gives in `ROJ_TEST_REFRESH_SECONDS`, because on a busy computer
/// a fetch that works can take longer. Not in release builds.
#[cfg(debug_assertions)]
fn budget() -> Duration {
    std::env::var("ROJ_TEST_REFRESH_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .map_or(BUDGET, Duration::from_secs)
}

#[cfg(not(debug_assertions))]
fn budget() -> Duration {
    BUDGET
}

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
    let deadline = Instant::now() + budget();
    let line = match sources(ctx) {
        Ok(s) if s.is_empty() => return None,
        Ok(s) => update::refresh(ctx, &s, deadline),
        Err(e) => Err(e),
    };
    line.unwrap_or_else(|e| Some(not_refreshed("followed sources", &e)))
        .map(|l| l.replace(['\r', '\n'], " "))
}

/// The command that follows `repo`.
pub(crate) fn command(repo: &str, git_ref: Option<&str>) -> String {
    format!("{} --follow", again::add(repo, git_ref))
}

/// The commands that follow a registered source again, whole and at the ref it has.
pub(crate) fn again(ctx: &Ctx, source: &Source) -> String {
    again::whole(ctx, &ctx.machine(), source, true)
}

pub(crate) fn not_refreshed(what: &str, why: &crate::error::Error) -> String {
    format!("{what} not refreshed, using the copy here: {}", why.message)
}
