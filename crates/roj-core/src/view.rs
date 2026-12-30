//! The text view a person at a terminal reads: a command builds it from a few blocks, and
//! `View::lines` lays them out for a width as styled lines. The core builds no escape codes
//! and prints nothing; the program decides colour and width and draws the lines.

use crate::error::Error;
use crate::harmless::{harmless, harmless_lines};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Two spaces between columns, and after a pair's or a group's label.
const GAP: &str = "  ";
/// Two spaces before the rows of a table, a list of pairs or a list of groups.
const INDENT: &str = "  ";
/// A prose column never gets less than this, so a long name beside it cannot squeeze it away.
const MIN_PROSE: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Cyan,
    Green,
    Yellow,
    Red,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub bold: bool,
    pub dim: bool,
    pub color: Option<Color>,
}

impl Style {
    pub const PLAIN: Style = Style {
        bold: false,
        dim: false,
        color: None,
    };
    pub const BOLD: Style = Style {
        bold: true,
        dim: false,
        color: None,
    };
    pub const DIM: Style = Style {
        bold: false,
        dim: true,
        color: None,
    };
    pub const COMMAND: Style = Style {
        bold: false,
        dim: false,
        color: Some(Color::Cyan),
    };
    pub const RED: Style = Style {
        bold: false,
        dim: false,
        color: Some(Color::Red),
    };
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

impl Span {
    /// Every piece of text in a view becomes a span here or in `part`, so none reaches the
    /// terminal with a control character in it, or with one that reorders or hides text.
    pub fn new(text: impl Into<String>, style: Style) -> Span {
        Span::part(harmless(&text.into()), style)
    }

    /// A part of a text that went through `harmless` whole, in `cut` or `wrap`: on its own it
    /// may lack the letters that let a direction mark stay.
    fn part(text: String, style: Style) -> Span {
        Span { text, style }
    }
}

/// One line of the view: spans, each with its own style.
pub type Line = Vec<Span>;

/// The mark that opens a line, by how things went. `Plain` has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Plain,
    Ok,
    Attention,
    Fail,
    Nothing,
}

impl Mark {
    fn span(self) -> Option<Span> {
        let (glyph, color, dim) = match self {
            Mark::Plain => return None,
            Mark::Ok => ("✓", Some(Color::Green), false),
            Mark::Attention => ("!", Some(Color::Yellow), false),
            Mark::Fail => ("✗", Some(Color::Red), false),
            Mark::Nothing => ("·", None, true),
        };
        Some(Span::new(
            glyph,
            Style {
                bold: false,
                dim,
                color,
            },
        ))
    }
}

/// One cell of a table row. Only `Prose` is cut to the width; names, paths, commands and ids
/// are never cut.
#[derive(Debug, Clone)]
pub enum Cell {
    Mark(Mark),
    Spans(Vec<Span>),
    Prose(String),
}

impl Cell {
    pub fn name(text: impl Into<String>) -> Cell {
        Cell::Spans(vec![Span::new(text, Style::PLAIN)])
    }

    pub fn dim(text: impl Into<String>) -> Cell {
        Cell::Spans(vec![Span::new(text, Style::DIM)])
    }

    pub fn prose(text: impl Into<String>) -> Cell {
        Cell::Prose(text.into())
    }

    /// A name followed by a dim note, as in `skill-name (edited)`.
    pub fn name_noted(text: impl Into<String>, note: impl AsRef<str>) -> Cell {
        Cell::Spans(vec![
            Span::new(text, Style::PLAIN),
            Span::new(format!(" ({})", note.as_ref()), Style::DIM),
        ])
    }

    fn spans(&self) -> Vec<Span> {
        match self {
            Cell::Mark(m) => m.span().into_iter().collect(),
            Cell::Spans(s) => s.clone(),
            Cell::Prose(t) => vec![Span::new(t.clone(), Style::PLAIN)],
        }
    }
}

/// A table row, with optional lines under it that are shown dim and uncut, such as the end
/// of a failing check's output.
#[derive(Debug, Clone, Default)]
pub struct Row {
    pub cells: Vec<Cell>,
    pub detail: Vec<String>,
    /// Text a person asked to read whole: wrapped under the row in the normal colour, never cut.
    pub whole: Option<String>,
}

impl Row {
    pub fn new(cells: Vec<Cell>) -> Row {
        Row {
            cells,
            detail: Vec::new(),
            whole: None,
        }
    }

    #[must_use]
    pub fn whole(mut self, text: impl Into<String>) -> Row {
        self.whole = Some(text.into());
        self
    }

    #[must_use]
    pub fn detail(mut self, lines: Vec<String>) -> Row {
        self.detail = lines;
        self
    }
}

#[derive(Debug, Clone)]
enum Block {
    Answer(Mark, String),
    Title(String),
    Heading(String, Option<String>),
    Table(Vec<Row>, bool),
    Pairs(Vec<(String, Vec<Span>)>),
    Context(String),
    Next(String, Option<String>),
    Raw(Vec<String>),
    Wrapped(String),
    Groups(Vec<(String, Vec<String>)>),
}

/// What a command says to a person, built block by block. A table, a list of pairs or a list
/// of groups with no rows is dropped here, with the heading just before it; the other blocks
/// always show.
#[derive(Debug, Clone, Default)]
pub struct View {
    blocks: Vec<Block>,
    sharing: bool,
}

impl View {
    pub fn new() -> View {
        View::default()
    }

    /// The one-line answer, bold, led by a mark when the result passed, failed or needs you.
    pub fn answer(&mut self, mark: Mark, text: impl Into<String>) -> &mut View {
        self.blocks.push(Block::Answer(mark, text.into()));
        self
    }

    /// A bold name that opens a block, such as the skill `roj show` describes.
    pub fn title(&mut self, text: impl Into<String>) -> &mut View {
        self.blocks.push(Block::Title(text.into()));
        self
    }

    /// A bold heading.
    pub fn section(&mut self, title: impl Into<String>) -> &mut View {
        self.blocks.push(Block::Heading(title.into(), None));
        self
    }

    /// A bold heading with a dim note beside it.
    pub fn section_noted(
        &mut self,
        title: impl Into<String>,
        note: impl Into<String>,
    ) -> &mut View {
        self.blocks
            .push(Block::Heading(title.into(), Some(note.into())));
        self
    }

    /// From here on, tables line their columns up with each other, so the rows of tables under
    /// separate headings read as one list.
    pub fn share_columns(&mut self) -> &mut View {
        self.sharing = true;
        self
    }

    /// From here on, each table sizes its own columns again.
    pub fn own_columns(&mut self) -> &mut View {
        self.sharing = false;
        self
    }

    pub fn table(&mut self, rows: Vec<Row>) -> &mut View {
        if rows.is_empty() {
            self.drop_heading();
        } else {
            self.blocks.push(Block::Table(rows, self.sharing));
        }
        self
    }

    /// A heading whose rows turned out to be none has nothing to head.
    fn drop_heading(&mut self) {
        if matches!(self.blocks.last(), Some(Block::Heading(..))) {
            self.blocks.pop();
        }
    }

    /// Labels in dim, values beside them, the labels aligned.
    pub fn pairs(&mut self, pairs: Vec<(&str, String)>) -> &mut View {
        let pairs: Vec<(String, Vec<Span>)> = pairs
            .into_iter()
            .map(|(l, v)| (l.to_string(), vec![Span::new(v, Style::PLAIN)]))
            .collect();
        if pairs.is_empty() {
            self.drop_heading();
        } else {
            self.blocks.push(Block::Pairs(pairs));
        }
        self
    }

    /// Prose wrapped on word breaks to the width, never cut: text a person asked to read whole.
    pub fn paragraph(&mut self, text: impl Into<String>) -> &mut View {
        self.blocks.push(Block::Wrapped(text.into()));
        self
    }

    /// A label and a list of names beside it, wrapped under the label, such as the skills of
    /// each source.
    pub fn groups(&mut self, groups: Vec<(String, Vec<String>)>) -> &mut View {
        if groups.is_empty() {
            self.drop_heading();
        } else {
            self.blocks.push(Block::Groups(groups));
        }
        self
    }

    /// One dim line of facts that matter only beside the answer.
    pub fn context(&mut self, text: impl Into<String>) -> &mut View {
        self.blocks.push(Block::Context(text.into()));
        self
    }

    /// A wrapped paragraph for a view that is already whole, so that its `next` still ends it.
    pub fn wrapped_before_next(&mut self, text: impl Into<String>) -> &mut View {
        let ends_with_next = matches!(self.blocks.last(), Some(Block::Next(..)));
        let at = self.blocks.len() - usize::from(ends_with_next);
        self.blocks.insert(at, Block::Wrapped(text.into()));
        self
    }

    /// Puts one dim line of facts before everything else.
    pub fn open_with(&mut self, text: impl Into<String>) -> &mut View {
        self.blocks.insert(0, Block::Context(text.into()));
        self
    }

    /// The one line that ends the view: the command to run, and optionally why.
    pub fn next(&mut self, command: impl Into<String>, why: Option<&str>) -> &mut View {
        self.blocks
            .push(Block::Next(command.into(), why.map(str::to_string)));
        self
    }

    /// Lines as they are, uncut and unstyled: what a command that has no designed view yet
    /// shows a person.
    pub fn raw(&mut self, lines: Vec<String>) -> &mut View {
        self.blocks.push(Block::Raw(lines));
        self
    }

    /// The view laid out for `width` columns. A line that has prose is at most `width - 1`
    /// columns, so a terminal never wraps it.
    pub fn lines(&self, width: usize) -> Vec<Line> {
        let mut out: Vec<Line> = Vec::new();
        let mut previous: Option<&Block> = None;
        let mut shared: Vec<usize> = Vec::new();
        for block in &self.blocks {
            if let Block::Table(rows, true) = block {
                for (i, w) in column_widths(rows).into_iter().enumerate() {
                    if i == shared.len() {
                        shared.push(0);
                    }
                    shared[i] = shared[i].max(w);
                }
            }
        }
        for block in &self.blocks {
            let produced = layout(block, width, &shared);
            if produced.is_empty() {
                continue;
            }
            if let Some(prev) = previous
                && blank_between(prev, block)
            {
                out.push(Vec::new());
            }
            out.extend(produced);
            previous = Some(block);
        }
        out
    }
}

/// A blank line separates blocks, except raw lines from raw lines, a heading from its body, a
/// title from its text, and a Next line from an answer or a context line before it.
fn blank_between(prev: &Block, next: &Block) -> bool {
    !matches!(
        (prev, next),
        (Block::Raw(_), Block::Raw(_))
            | (Block::Heading(..), _)
            | (Block::Title(_), Block::Wrapped(_))
            | (Block::Answer(..), Block::Context(_))
            | (Block::Answer(..) | Block::Context(_), Block::Next(..))
    )
}

fn plain_line(text: &str, style: Style) -> Line {
    vec![Span::new(text, style)]
}

fn layout(block: &Block, width: usize, shared: &[usize]) -> Vec<Line> {
    match block {
        Block::Answer(mark, text) => {
            let mut line = Line::new();
            if let Some(m) = mark.span() {
                line.push(m);
                line.push(Span::new(" ", Style::PLAIN));
            }
            line.push(Span::new(text.clone(), Style::BOLD));
            vec![line]
        }
        Block::Title(t) => vec![plain_line(t, Style::BOLD)],
        Block::Heading(title, note) => {
            let mut line = plain_line(title, Style::BOLD);
            if let Some(n) = note {
                line.push(Span::new(GAP, Style::PLAIN));
                line.push(Span::new(n.clone(), Style::DIM));
            }
            vec![line]
        }
        Block::Table(rows, sharing) => {
            table_lines(rows, width, if *sharing { shared } else { &[] })
        }
        Block::Pairs(pairs) => {
            let label_width = pairs.iter().map(|(l, _)| l.width()).max().unwrap_or(0);
            pairs
                .iter()
                .map(|(label, value)| {
                    let mut line = vec![
                        Span::new(INDENT, Style::PLAIN),
                        Span::new(pad(label, label_width), Style::DIM),
                        Span::new(GAP, Style::PLAIN),
                    ];
                    line.extend(value.clone());
                    line
                })
                .collect()
        }
        Block::Context(text) => vec![plain_line(text, Style::DIM)],
        Block::Next(command, why) => {
            let mut line = vec![
                Span::new("Next: ", Style::BOLD),
                Span::new(command.clone(), Style::COMMAND),
            ];
            if let Some(w) = why {
                line.push(Span::new(format!("   {w}"), Style::DIM));
            }
            vec![line]
        }
        Block::Raw(lines) => lines.iter().map(|l| plain_line(l, Style::PLAIN)).collect(),
        Block::Wrapped(text) => wrap(text, width.saturating_sub(1))
            .into_iter()
            .map(|l| vec![Span::part(l, Style::PLAIN)])
            .collect(),
        Block::Groups(groups) => {
            let label_width = groups.iter().map(|(l, _)| l.width()).max().unwrap_or(0);
            let lead = INDENT.width() + label_width + GAP.width();
            let room = width.saturating_sub(1).saturating_sub(lead).max(MIN_PROSE);
            let mut out = Vec::new();
            for (label, names) in groups {
                let text = names.join(", ");
                for (n, part) in wrap(&text, room).into_iter().enumerate() {
                    let shown = if n == 0 { label.as_str() } else { "" };
                    out.push(vec![
                        Span::new(INDENT, Style::PLAIN),
                        Span::new(pad(shown, label_width), Style::DIM),
                        Span::new(GAP, Style::PLAIN),
                        Span::part(part, Style::PLAIN),
                    ]);
                }
            }
            out
        }
    }
}

fn pad(text: &str, to: usize) -> String {
    let mut s = text.to_string();
    s.push_str(&" ".repeat(to.saturating_sub(text.width())));
    s
}

fn spans_width(spans: &[Span]) -> usize {
    spans.iter().map(|s| s.text.width()).sum()
}

/// A column is as wide as its widest cell that is not prose; prose in the last column of a
/// row takes what is left of the line.
fn column_widths(rows: &[Row]) -> Vec<usize> {
    let columns = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    let mut widths = vec![0usize; columns];
    for row in rows {
        for (i, cell) in row.cells.iter().enumerate() {
            let is_last_prose = matches!(cell, Cell::Prose(_)) && i + 1 == row.cells.len();
            if !is_last_prose {
                widths[i] = widths[i].max(spans_width(&cell.spans()));
            }
        }
    }
    widths
}

/// `shared` holds the column widths of the tables that line up with each other, or is empty.
fn table_lines(rows: &[Row], width: usize, shared: &[usize]) -> Vec<Line> {
    let mut widths = column_widths(rows);
    for (w, s) in widths.iter_mut().zip(shared) {
        *w = (*w).max(*s);
    }
    let mut out = Vec::new();
    for row in rows {
        let mut line = vec![Span::new(INDENT, Style::PLAIN)];
        let mut used = INDENT.width();
        for (i, cell) in row.cells.iter().enumerate() {
            let last = i + 1 == row.cells.len();
            let mut spans = cell.spans();
            if let (Cell::Prose(text), true) = (cell, last) {
                let room = width.saturating_sub(1).saturating_sub(used).max(MIN_PROSE);
                spans = vec![Span::part(cut(text, room), Style::PLAIN)];
            }
            let cell_width = spans_width(&spans);
            line.extend(spans);
            used += cell_width;
            // A column with nothing in it for every row takes no gap either.
            if !last && widths[i] > 0 {
                let fill = widths[i].saturating_sub(cell_width);
                let gap = format!("{}{GAP}", " ".repeat(fill));
                used += gap.width();
                line.push(Span::new(gap, Style::PLAIN));
            }
        }
        out.push(line);
        for d in row.detail.iter().flat_map(|d| d.trim_end().split('\n')) {
            out.push(vec![
                Span::new(format!("{INDENT}{INDENT}{INDENT}"), Style::PLAIN),
                Span::new(d, Style::DIM),
            ]);
        }
        if let Some(text) = &row.whole {
            let indent = format!("{INDENT}{INDENT}{INDENT}");
            let room = width.saturating_sub(1 + indent.width());
            for part in wrap(text, room) {
                out.push(vec![
                    Span::new(indent.clone(), Style::PLAIN),
                    Span::part(part, Style::PLAIN),
                ]);
            }
        }
    }
    out
}

/// `text` with each run of white space as one space, then through `harmless` whole.
fn on_one_line(text: &str) -> String {
    harmless(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// `text` shortened to at most `room` columns, ending in `…` when anything was cut.
pub(crate) fn cut(text: &str, room: usize) -> String {
    let text = on_one_line(text);
    if text.width() <= room {
        return text;
    }
    let mut out = String::new();
    let mut taken = 0;
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if taken + w + 1 > room {
            break;
        }
        out.push(c);
        taken += w;
    }
    let trimmed = out.trim_end();
    format!("{trimmed}…")
}

pub(crate) fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

/// How a state reads in a count, such as `1 edited by you`.
pub(crate) fn state_words(state: crate::state::State) -> &'static str {
    match state {
        crate::state::State::Edited => "edited by you",
        other => other.name(),
    }
}

/// `text` broken on spaces into lines of at most `room` columns; a word longer than that
/// stays whole on a line of its own.
fn wrap(text: &str, room: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut current = String::new();
    for word in on_one_line(text).split_whitespace() {
        if !current.is_empty() && current.width() + 1 + word.width() > room {
            lines.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// A path as a person reads it: the home folder is `~` on macOS and Linux; Windows keeps the
/// full path with forward slashes.
pub(crate) fn friendly_path(path: &str) -> String {
    if cfg!(windows) {
        return path.to_string();
    }
    let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) else {
        return path.to_string();
    };
    let home = crate::paths::display(std::path::Path::new(&home));
    let home = home.trim_end_matches('/');
    match path.strip_prefix(home) {
        Some("") => "~".into(),
        Some(rest) if rest.starts_with('/') => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// `text` with the home folder written `~` wherever a path in it starts there.
pub(crate) fn friendly_text(text: &str) -> String {
    if cfg!(windows) {
        return text.to_string();
    }
    let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) else {
        return text.to_string();
    };
    let home = crate::paths::display(std::path::Path::new(&home));
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return text.to_string();
    }
    let prefix = format!("{home}/");
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(&prefix) {
        out.push_str(&rest[..i]);
        // A home path inside a longer one (`/mnt/<home>/x`) is not the home folder.
        let inside = out
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || "/._-~".contains(c));
        out.push_str(if inside { &prefix } else { "~/" });
        rest = &rest[i + prefix.len()..];
    }
    out.push_str(rest);
    out
}

/// A date as a person reads it, by calendar days in the reader's own time zone: `today` or
/// `3 days ago` within a week, else `Dec 20, 2026`. Text that is not a date comes back as it was.
pub(crate) fn friendly_date(text: &str) -> String {
    friendly_date_at(
        text,
        crate::clock::now_secs(),
        &jiff::tz::TimeZone::system(),
    )
}

/// `secs` since the epoch, moved by the zone's offset at that moment, so that dividing by a day
/// counts the zone's calendar days.
fn local_secs(zone: &jiff::tz::TimeZone, secs: i64) -> i64 {
    jiff::Timestamp::from_second(secs)
        .map_or(secs, |at| secs + i64::from(zone.to_offset(at).seconds()))
}

fn friendly_date_at(text: &str, now: i64, zone: &jiff::tz::TimeZone) -> String {
    let Some(then) = crate::clock::parse(text) else {
        return text.to_string();
    };
    // A plain date, such as a copy's `2026-12-20`, already names a calendar day; shifting its
    // midnight by the zone would move it to the day before west of UTC.
    let then_day = if text.contains('T') {
        local_secs(zone, then).div_euclid(86_400)
    } else {
        then.div_euclid(86_400)
    };
    // A date in the future by the reader's calendar reads as today.
    let days_ago = (local_secs(zone, now).div_euclid(86_400) - then_day).max(0);
    match days_ago {
        0 => "today".into(),
        1 => "yesterday".into(),
        2..=6 => format!("{days_ago} days ago"),
        _ => {
            const MONTHS: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ];
            let (y, m, d) = crate::clock::civil_from_days(then_day);
            let month = usize::try_from(m - 1)
                .ok()
                .and_then(|i| MONTHS.get(i))
                .copied()
                .unwrap_or("?");
            format!("{month} {d}, {y}")
        }
    }
}

/// An error as a person reads it: what went wrong in red, then the way out. The hint wraps at
/// `width` on word breaks and is never cut; a long word stays whole, and so does a line to paste,
/// which a shell would read as several commands.
pub fn error_lines(err: &Error, width: usize) -> Vec<Line> {
    const LABEL: &str = "hint: ";
    let mut lines: Vec<Line> = harmless_lines(&format!("error: {}", err.message))
        .split('\n')
        .map(|l| plain_line(l, Style::RED))
        .collect();
    if let Some(hint) = &err.next {
        let room = width
            .saturating_sub(1)
            .saturating_sub(LABEL.width())
            .max(MIN_PROSE);
        let room = if err.paste { usize::MAX } else { room };
        for (n, part) in wrap(hint, room).into_iter().enumerate() {
            let lead = if n == 0 { LABEL } else { "      " };
            lines.push(vec![
                Span::new(lead, Style::DIM),
                Span::part(part, Style::PLAIN),
            ]);
        }
    }
    lines
}

/// The lines without any style, one string per line, as a file or a test reads them.
pub fn plain(lines: &[Line]) -> String {
    let mut out = String::new();
    for line in lines {
        for span in line {
            out.push_str(&span.text);
        }
        let trimmed = out.trim_end_matches(' ').len();
        out.truncate(trimmed);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    //! Intent: the card's shape rules for the text view: prose is cut with an ellipsis one
    //! column short of the width, names are never cut, columns align on display width.
    //! Layer: unit, because layout is a pure function of the blocks and the width.
    use super::*;
    use crate::error::Kind;

    /// Source: issue #108, the marks right-to-left languages need keep working: the mark after
    /// `C++` stays on a line that a cut or a wrap left without its Hebrew.
    #[test]
    fn a_direction_mark_stays_where_hebrew_is_cut_or_wrapped() {
        let text = "Format, C++\u{200e} הסקירה";
        let mut v = View::new();
        v.paragraph(text)
            .table(vec![
                Row::new(vec![Cell::name("x"), Cell::prose(text)]).whole(text),
            ])
            .groups(vec![("y".into(), vec![text.into()])]);
        assert_eq!(
            plain(&v.lines(18)),
            "Format, C++\u{200e}\nהסקירה\n\n\
             \x20 x  Format, C++\u{200e}…\n\
             \x20     Format, C++\u{200e}\n\
             \x20     הסקירה\n\n\
             \x20 y  Format, C++\u{200e}\n\
             \x20    הסקירה\n"
        );
    }

    #[test]
    fn prose_is_cut_one_column_short_with_an_ellipsis() {
        let mut v = View::new();
        v.table(vec![Row::new(vec![
            Cell::name("kun"),
            Cell::prose(
                "Summon Kun to solve your problems. Use on /kun or when asked how Kun thinks",
            ),
        ])]);
        let text = plain(&v.lines(40));
        let line = text.lines().next().unwrap();
        // 2 indent + "kun" + 2 gap = 7; the line stops at 39 columns, ellipsis included.
        assert_eq!(line.width(), 39);
        assert_eq!(line, "  kun  Summon Kun to solve your proble…");
    }

    #[test]
    fn friendly_text_shortens_the_home_folder_only_where_a_path_starts() {
        // Intent: the review's finding that a home path inside a longer one lost its prefix.
        let home = std::env::var("HOME").unwrap_or_default();
        if cfg!(windows) || home.trim_end_matches('/').is_empty() {
            return;
        }
        let home = home.trim_end_matches('/');
        let text = format!("named in {home}/roj.toml, not /mnt{home}/roj.toml");
        assert_eq!(
            friendly_text(&text),
            format!("named in ~/roj.toml, not /mnt{home}/roj.toml")
        );
    }

    /// Source: the captain's choice that learn and advise print each note whole, wrapped
    /// under its row, so a person reads what they are asked to accept.
    #[test]
    fn a_whole_row_wraps_its_text_under_the_row_and_cuts_nothing() {
        let mut v = View::new();
        v.table(vec![
            Row::new(vec![Cell::name("a1b2"), Cell::dim("3 runs")]).whole(
                "For debugging, I choose superpowers/systematic-debugging over brainstorming",
            ),
        ]);
        let text = plain(&v.lines(40));
        assert_eq!(
            text,
            "  a1b2  3 runs\n      For debugging, I choose\n      superpowers/systematic-debugging\n      over brainstorming\n"
        );
    }

    #[test]
    fn a_name_longer_than_the_width_is_not_cut() {
        let mut v = View::new();
        v.table(vec![Row::new(vec![
            Cell::name("superpowers/verification-before-completion"),
            Cell::prose("Use when about to claim work is complete"),
        ])]);
        let text = plain(&v.lines(30));
        assert!(text.starts_with("  superpowers/verification-before-completion  "));
    }

    #[test]
    fn columns_align_on_display_width_not_on_characters() {
        let mut v = View::new();
        v.table(vec![
            Row::new(vec![
                Cell::Mark(Mark::Ok),
                Cell::name("format"),
                Cell::dim("0"),
            ]),
            Row::new(vec![
                Cell::Mark(Mark::Fail),
                Cell::name("lint-all"),
                Cell::dim("101"),
            ]),
        ]);
        let text = plain(&v.lines(80));
        assert_eq!(text, "  ✓  format    0\n  ✗  lint-all  101\n");
    }

    /// Source: the review of the list view: skills under separate source headings read as one
    /// list, so the second column starts in the same place under each.
    #[test]
    fn tables_that_share_columns_line_up_under_their_own_headings() {
        let table = |name: &str| vec![Row::new(vec![Cell::name(name), Cell::dim("note")])];
        let mut v = View::new();
        v.share_columns()
            .section("a")
            .table(table("x"))
            .section("b")
            .table(table("longer-name"));
        assert_eq!(
            plain(&v.lines(80)),
            "a\n  x            note\n\nb\n  longer-name  note\n"
        );
        let mut v = View::new();
        v.section("a")
            .table(table("x"))
            .section("b")
            .table(table("longer-name"));
        assert_eq!(
            plain(&v.lines(80)),
            "a\n  x  note\n\nb\n  longer-name  note\n"
        );
    }

    /// Source: the review of the search view: a column empty in every row leaves no gap.
    #[test]
    fn a_column_empty_in_every_row_takes_no_space() {
        let mut v = View::new();
        v.table(vec![
            Row::new(vec![Cell::name("a"), Cell::dim(""), Cell::prose("about a")]),
            Row::new(vec![
                Cell::name("bb"),
                Cell::dim(""),
                Cell::prose("about b"),
            ]),
        ]);
        assert_eq!(plain(&v.lines(80)), "  a   about a\n  bb  about b\n");
    }

    #[test]
    fn a_next_line_follows_an_answer_with_no_blank_and_a_body_with_one() {
        let mut v = View::new();
        v.answer(Mark::Nothing, "matt is already registered")
            .next("roj list", None);
        assert_eq!(
            plain(&v.lines(80)),
            "· matt is already registered\nNext: roj list\n"
        );
        let mut v = View::new();
        v.answer(Mark::Ok, "2 skills")
            .section("addy")
            .table(vec![Row::new(vec![Cell::name("a")])])
            .next("roj show a", None);
        assert_eq!(
            plain(&v.lines(80)),
            "✓ 2 skills\n\naddy\n  a\n\nNext: roj show a\n"
        );
    }

    #[test]
    fn dates_within_a_week_read_as_days_ago_and_older_ones_in_full() {
        // 2026-12-20 12:00 UTC.
        let now = crate::clock::parse("2026-12-20T12:00:00Z").unwrap();
        let utc = jiff::tz::TimeZone::UTC;
        assert_eq!(friendly_date_at("2026-12-20T07:32:59Z", now, &utc), "today");
        assert_eq!(friendly_date_at("2026-12-17", now, &utc), "3 days ago");
        assert_eq!(friendly_date_at("2026-12-10", now, &utc), "Dec 10, 2026");
        assert_eq!(friendly_date_at("never", now, &utc), "never");
    }

    /// Source: the captain's answer on the review of ROJ-153: days are counted in the reader's
    /// own time zone. A skill used at 9 in the morning in California (UTC-8) and read at 5 in
    /// the afternoon is from today, though it is "yesterday" by the UTC calendar.
    #[test]
    fn days_are_counted_in_the_readers_time_zone() {
        let california = jiff::tz::TimeZone::fixed(jiff::tz::offset(-8));
        let now = crate::clock::parse("2026-12-21T01:00:00Z").unwrap();
        assert_eq!(
            friendly_date_at("2026-12-20T17:00:00Z", now, &california),
            "today"
        );
        // 10 p.m. in California on the 19th is already the 20th in UTC.
        let late = crate::clock::parse("2026-12-20T22:00:00Z").unwrap();
        assert_eq!(
            friendly_date_at("2026-12-20T06:00:00Z", late, &california),
            "yesterday"
        );
        assert_eq!(
            friendly_date_at("2026-12-10T06:00:00Z", now, &california),
            "Dec 9, 2026"
        );
    }

    #[test]
    fn a_hint_wraps_on_words_and_keeps_a_long_word_whole() {
        let lines = error_lines(
            &Error::new(Kind::NotFound, "no skill or tool named nothing/here").next(
                "registered: addy/documentation-and-adrs, addy/git-workflow-and-versioning, kun/kun",
            ),
            40,
        );
        assert_eq!(
            plain(&lines),
            "error: no skill or tool named nothing/here\n\
             hint: registered:\n      addy/documentation-and-adrs,\n      addy/git-workflow-and-versioning,\n      kun/kun\n"
        );
    }

    /// Source: the review of the dates fix: `roj show`'s "Copied" is a plain date, which names
    /// its day in any zone and must not slide to the day before west of UTC.
    #[test]
    fn a_plain_date_keeps_its_day_west_of_utc() {
        let california = jiff::tz::TimeZone::fixed(jiff::tz::offset(-8));
        let now = crate::clock::parse("2026-12-20T19:00:00Z").unwrap();
        assert_eq!(friendly_date_at("2026-12-20", now, &california), "today");
        assert_eq!(
            friendly_date_at("2026-12-10", now, &california),
            "Dec 10, 2026"
        );
        // A copy dated tomorrow in UTC, read this evening in California, is not in the future.
        let evening = crate::clock::parse("2026-12-21T02:00:00Z").unwrap();
        assert_eq!(
            friendly_date_at("2026-12-21", evening, &california),
            "today"
        );
    }
}
