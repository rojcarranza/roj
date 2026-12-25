//! The one line a person sees on standard error while roj fetches. It is drawn only when
//! standard error is a terminal and the format is text (`wanted`); in every other case the
//! core gets no hook and nothing is written anywhere.

use anstyle::Effects;
use roj_core::{Progress, harmless};
use std::io::Write;
use std::sync::Mutex;

/// Draws "Fetching <source>  n of m …" in place on one terminal row.
pub(crate) struct Line<W: Write + Send> {
    /// The stream and how many columns of the row are drawn on.
    out: Mutex<(W, usize)>,
    width: usize,
    /// The source in bold and the rest dim, as the plan draws it. The stream must pass the
    /// escape codes through (`anstream` with colour always) when this is on.
    color: bool,
}

impl<W: Write + Send> Line<W> {
    pub(crate) fn new(out: W, width: usize, color: bool) -> Self {
        Line {
            out: Mutex::new((out, 0)),
            width,
            color,
        }
    }
}

/// Whether this run shows progress: a person reads standard error and asked for text. A pipe
/// or a file gets nothing, so a script that keeps standard error sees no stray lines.
pub(crate) fn wanted(stderr_is_terminal: bool, text_format: bool, quiet: bool) -> bool {
    stderr_is_terminal && text_format && !quiet
}

const LEAD: &str = "Fetching ";

impl<W: Write + Send> Progress for Line<W> {
    fn fetching(&self, source: &str, n: usize, of: usize) {
        let mut guard = self
            .out
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (out, drawn) = &mut *guard;
        let tail = format!("  {n} of {of} \u{2026}");
        // One column short of the width: a line that fills the row wraps in some terminals
        // and then cannot be redrawn in place.
        let mut room = self.width.saturating_sub(1);
        let mut part = |text: &str| {
            let shown: String = text.chars().take(room).collect();
            room -= shown.chars().count();
            shown
        };
        let (lead, source, tail) = (part(LEAD), part(&harmless(source)), part(&tail));
        let len = lead.chars().count() + source.chars().count() + tail.chars().count();
        let pad = " ".repeat(drawn.saturating_sub(len));
        let (dim, bold) = (Effects::DIMMED.render(), Effects::BOLD.render());
        let reset = anstyle::Reset.render();
        // Carriage return and spaces, not cursor codes, so it draws the same on every console.
        let _ = if self.color {
            write!(
                out,
                "\r{dim}{lead}{reset}{bold}{source}{reset}{dim}{tail}{reset}{pad}"
            )
        } else {
            write!(out, "\r{lead}{source}{tail}{pad}")
        };
        let _ = out.flush();
        *drawn = len;
    }

    fn done(&self) {
        let mut guard = self
            .out
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (out, drawn) = &mut *guard;
        if *drawn > 0 {
            let _ = write!(out, "\r{:w$}\r", "", w = *drawn);
            let _ = out.flush();
            *drawn = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    //! Intent: the brief's progress line, "Fetching <source>  n of m …", updated in place and
    //! cleared before the result prints, only on a text-format terminal on standard error.
    //! Layer: unit, because the drawing is a pure function of the calls and the decision a
    //! pure function of three facts; the real streams are covered end to end.
    use super::*;
    use std::sync::Arc;

    #[derive(Clone, Default)]
    struct Buf(Arc<Mutex<Vec<u8>>>);

    impl Write for Buf {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(b);
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    fn written(b: &Buf) -> String {
        String::from_utf8(b.0.lock().unwrap().clone()).unwrap()
    }

    #[test]
    fn a_fetch_is_drawn_in_place_and_cleared_when_it_ends() {
        let buf = Buf::default();
        let line = Line::new(buf.clone(), 80, false);
        line.fetching("matt/skills", 2, 19);
        line.done();
        assert_eq!(
            written(&buf),
            format!(
                "\rFetching matt/skills  2 of 19 \u{2026}\r{}\r",
                " ".repeat("Fetching matt/skills  2 of 19 \u{2026}".chars().count())
            )
        );
    }

    #[test]
    fn a_shorter_line_blanks_the_rest_of_the_longer_one_before_it() {
        let buf = Buf::default();
        let line = Line::new(buf.clone(), 80, false);
        line.fetching("a/long-source-name", 1, 2);
        line.fetching("b/c", 2, 2);
        let out = written(&buf);
        let second = out.rsplit('\r').next().unwrap();
        assert_eq!(
            second,
            format!(
                "Fetching b/c  2 of 2 \u{2026}{}",
                " ".repeat(
                    "Fetching a/long-source-name  1 of 2 \u{2026}"
                        .chars()
                        .count()
                        - "Fetching b/c  2 of 2 \u{2026}".chars().count()
                )
            )
        );
    }

    #[test]
    fn a_line_wider_than_the_terminal_is_cut_to_stay_on_one_row() {
        let buf = Buf::default();
        Line::new(buf.clone(), 20, false).fetching("owner/a-very-long-repository", 1, 1);
        assert_eq!(written(&buf), "\rFetching owner/a-ve");
    }

    /// Source: issue #74: a source named in a project's `roj.toml` is text somebody else wrote.
    #[test]
    fn a_source_s_control_characters_are_written_out_and_counted() {
        let buf = Buf::default();
        Line::new(buf.clone(), 30, false).fetching("ma\u{1b}[2Ktt", 1, 3);
        assert_eq!(written(&buf), "\rFetching ma\\u{1b}[2Ktt  1 of ");
    }

    #[test]
    fn with_colour_the_source_is_bold_and_the_rest_dim() {
        let buf = Buf::default();
        Line::new(buf.clone(), 80, true).fetching("matt", 1, 3);
        assert_eq!(
            written(&buf),
            "\r\u{1b}[2mFetching \u{1b}[0m\u{1b}[1mmatt\u{1b}[0m\u{1b}[2m  1 of 3 \u{2026}\u{1b}[0m"
        );
    }

    #[test]
    fn nothing_is_cleared_when_nothing_was_drawn() {
        let buf = Buf::default();
        Line::new(buf.clone(), 80, false).done();
        assert_eq!(written(&buf), "");
    }

    #[test]
    fn progress_needs_a_terminal_on_standard_error_and_the_text_format_and_no_quiet() {
        assert!(wanted(true, true, false));
        assert!(!wanted(false, true, false), "a pipe or a file");
        assert!(!wanted(true, false, false), "agent or JSON output");
        assert!(!wanted(true, true, true), "--quiet");
    }
}
