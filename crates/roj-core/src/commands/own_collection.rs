//! What `roj starter` and `roj init` say of Roj's own collection beside their result. It is
//! registered without the trust question (architecture, chapter 13), so its licence, scripts and
//! size, and how its later changes arrive, are printed at every run instead.

use crate::error::Result;
use crate::index;
use crate::lock::Lock;
use crate::manifest::{Manifest, Source};
use crate::output::Report;
use crate::registry::{Ctx, skills_in};
use crate::skill;
use crate::starter::OWN;
use crate::view::View;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct OwnCollection {
    /// The name it is registered under on this computer.
    pub source: String,
    pub repo: String,
    pub licence: String,
    /// Scripts in its skills and the scripts its tools run.
    pub scripts: usize,
    pub tools: usize,
    pub size_bytes: u64,
    /// The next `/roj` takes its changes, scripts included, with no yes.
    pub followed: bool,
}

/// The collection as it is on this computer, or none when it could not be registered.
fn own_collection(ctx: &Ctx) -> Result<Option<OwnCollection>> {
    let machine = ctx.machine();
    let Some(source) = index::registered(&Manifest::load(&machine.manifest)?, OWN) else {
        return Ok(None);
    };
    let mut licences = Vec::new();
    let mut scripts = 0;
    let mut size_bytes = 0;
    for info in skills_in(ctx, &machine)? {
        if info.source != source.name || !info.work_dir.is_dir() {
            continue;
        }
        let meta = ctx.store().meta(&machine.id, &info.source, &info.skill);
        licences.push(meta.and_then(|m| m.licence).unwrap_or("unknown".into()));
        let (size, count) = skill::size_and_scripts(&info.work_dir)?;
        size_bytes += size;
        scripts += count;
    }
    let stored = ctx.store().tools(&machine.id, &source.name);
    if stored.is_dir() {
        let (size, count) = skill::size_and_scripts(&stored)?;
        size_bytes += size;
        scripts += count;
    }
    let tools = Lock::load(&machine.lock)?.tools_of(&source.name).len();
    let pairs: Vec<(&str, &str)> = licences.iter().map(|l| ("", l.as_str())).collect();
    let followed = source.follow && source.whole();
    let Source { name, repo, .. } = source;
    Ok(Some(OwnCollection {
        source: name,
        repo,
        licence: skill::licence_label(&pairs),
        scripts,
        tools,
        size_bytes,
        followed,
    }))
}

impl OwnCollection {
    fn updates(&self) -> String {
        if self.followed {
            format!(
                "followed: the next /roj takes its changes, new and changed scripts included, without asking; roj add {OWN} --no-follow ends that"
            )
        } else {
            format!(
                "not followed: roj update brings its changes; with roj add {OWN} --follow the next /roj takes them, scripts included, without asking"
            )
        }
    }

    fn lines(&self) -> Vec<String> {
        vec![
            format!(
                "roj's own collection: {}  registered as: {}  {}",
                self.repo,
                self.source,
                skill::trust_line(&self.licence, self.scripts, self.tools, self.size_bytes)
            ),
            self.updates(),
        ]
    }

    fn words(&self) -> Vec<String> {
        vec![
            format!(
                "{} is Roj's own collection, {}: {}",
                self.source,
                self.repo,
                skill::trust_words(&self.licence, self.scripts, self.tools, self.size_bytes)
            ),
            format!("It is {}", self.updates()),
        ]
    }
}

/// A command's result with what is said of Roj's own collection.
#[derive(Debug, Serialize)]
pub struct WithOwn<R> {
    #[serde(flatten)]
    result: R,
    own_collection: Option<OwnCollection>,
    /// Said before the result, for one that ends with what is left for the person.
    #[serde(skip)]
    first: bool,
}

impl<R: Report> WithOwn<R> {
    pub fn after(ctx: &Ctx, result: R) -> Result<WithOwn<R>> {
        Ok(WithOwn {
            result,
            own_collection: own_collection(ctx)?,
            first: false,
        })
    }

    pub fn before(ctx: &Ctx, result: R) -> Result<WithOwn<R>> {
        Ok(WithOwn {
            first: true,
            ..WithOwn::after(ctx, result)?
        })
    }
}

impl<R: Report> Report for WithOwn<R> {
    fn view(&self, v: &mut View) {
        let words = self.own_collection.as_ref().map(OwnCollection::words);
        if self.first {
            v.raw(words.unwrap_or_default());
            self.result.view(v);
        } else {
            self.result.view(v);
            for line in words.unwrap_or_default() {
                v.wrapped_before_next(line);
            }
        }
    }

    fn lines(&self) -> Vec<String> {
        let own = self.own_collection.as_ref().map(OwnCollection::lines);
        let own = own.unwrap_or_default();
        if self.first {
            [own, self.result.lines()].concat()
        } else {
            [self.result.lines(), own].concat()
        }
    }

    fn next(&self) -> Option<String> {
        self.result.next()
    }

    fn exit(&self) -> u8 {
        self.result.exit()
    }
}
