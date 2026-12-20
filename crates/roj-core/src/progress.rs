//! Telling the program that a fetch is under way. The core prints nothing (tech spec,
//! chapter 6): it names each fetch to a hook the program supplies, and the program decides
//! whether anyone sees it.

use std::sync::atomic::{AtomicUsize, Ordering};

/// What the program hears while roj fetches from the network.
pub trait Progress: Send + Sync {
    /// The `n`th of `of` fetches of this command starts, for the source named `source`.
    fn fetching(&self, source: &str, n: usize, of: usize);
    /// That fetch has ended, whether it worked or not. Whatever `fetching` drew is withdrawn
    /// before the command prints a question or its result.
    fn done(&self);
}

struct Silent;

impl Progress for Silent {
    fn fetching(&self, _source: &str, _n: usize, _of: usize) {}
    fn done(&self) {}
}

/// The hook of one command run and its count of fetches.
pub(crate) struct FetchProgress {
    hook: Box<dyn Progress>,
    /// How many fetches the command expects; 0 until it says.
    expected: AtomicUsize,
    started: AtomicUsize,
}

impl Default for FetchProgress {
    fn default() -> Self {
        FetchProgress {
            hook: Box::new(Silent),
            expected: AtomicUsize::new(0),
            started: AtomicUsize::new(0),
        }
    }
}

impl FetchProgress {
    pub(crate) fn with_hook(hook: Box<dyn Progress>) -> Self {
        FetchProgress {
            hook,
            ..FetchProgress::default()
        }
    }

    pub(crate) fn expect(&self, total: usize) {
        self.expected.store(total, Ordering::Relaxed);
        self.started.store(0, Ordering::Relaxed);
    }

    /// Runs one fetch, naming it to the hook. A command that fetches more than it expected
    /// shows the larger count, so the line never reads "4 of 3".
    pub(crate) fn fetching<T>(&self, source: &str, fetch: impl FnOnce() -> T) -> T {
        let n = self.started.fetch_add(1, Ordering::Relaxed) + 1;
        let of = self.expected.load(Ordering::Relaxed).max(n);
        self.hook.fetching(source, n, of);
        let result = fetch();
        self.hook.done();
        result
    }
}

#[cfg(test)]
mod tests {
    //! Intent: the brief's "n of m" line. Layer: unit, because the counting is a pure rule
    //! of the hook's calls.
    use super::*;
    use std::sync::Mutex;

    struct Log(std::sync::Arc<Mutex<Vec<String>>>);

    impl Progress for Log {
        fn fetching(&self, source: &str, n: usize, of: usize) {
            self.0.lock().unwrap().push(format!("{source} {n}/{of}"));
        }
        fn done(&self) {
            self.0.lock().unwrap().push("done".into());
        }
    }

    fn logged(expected: Option<usize>, sources: &[&str]) -> Vec<String> {
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        let p = FetchProgress::with_hook(Box::new(Log(log.clone())));
        if let Some(n) = expected {
            p.expect(n);
        }
        for s in sources {
            p.fetching(s, || log.lock().unwrap().push("fetch".into()));
        }
        log.lock().unwrap().clone()
    }

    #[test]
    fn a_command_that_said_how_many_counts_up_to_it_and_clears_each_fetch() {
        assert_eq!(
            logged(Some(2), &["a/x", "b/y"]),
            ["a/x 1/2", "fetch", "done", "b/y 2/2", "fetch", "done"]
        );
    }

    #[test]
    fn a_command_that_said_nothing_is_one_of_one_and_never_reads_past_its_total() {
        assert_eq!(logged(None, &["a/x"]), ["a/x 1/1", "fetch", "done"]);
        assert_eq!(
            logged(Some(1), &["a/x", "b/y"]),
            ["a/x 1/1", "fetch", "done", "b/y 2/2", "fetch", "done"]
        );
    }

    #[test]
    fn the_hook_hears_the_end_even_when_the_fetch_fails() {
        let log = std::sync::Arc::new(Mutex::new(Vec::new()));
        let p = FetchProgress::with_hook(Box::new(Log(log.clone())));
        let r: Result<(), &str> = p.fetching("a/x", || {
            log.lock().unwrap().push("fetch".into());
            Err("no route")
        });
        assert!(r.is_err());
        assert_eq!(*log.lock().unwrap(), ["a/x 1/1", "fetch", "done"]);
    }
}
