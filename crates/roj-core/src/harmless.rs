//! Text as roj prints it. A name, a description or a script comes from a repository somebody
//! else wrote, and what a person sees must be what it says. A terminal acts on a control
//! character: it can retitle the window, hide or rewrite text, or write the clipboard. It also
//! shows text in another order after some characters, such as a right-to-left override, and
//! shows others as nothing at all. So each one is written out, such as `\u{1b}` for an escape
//! or `\u{202e}` for the override.

use std::fmt::Write as _;

/// `text` on one line, what would act on a terminal or hide from a reader written out. A tab
/// stays: it only moves the cursor along, and it is the indentation of a script a person reads
/// before an allow. So does a character real text needs where it stands; see `needed`.
///
/// Give it the whole text and split what comes back: a part on its own may lack the letters
/// that let a direction mark stay.
pub fn harmless(text: &str) -> String {
    let right_to_left = text.chars().any(is_right_to_left);
    write_out(text, right_to_left, |c, out| out.extend(c.escape_default()))
}

/// The same for text that has lines of its own, such as an error that quotes a file: its line
/// ends stay, a Windows one as a plain one.
pub fn harmless_lines(text: &str) -> String {
    text.split('\n')
        .map(|line| harmless(line.strip_suffix('\r').unwrap_or(line)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `json` with the same characters in JSON's own form, such as `\u009b`. They sit only inside
/// its strings, so what reads it gets the same text back. No direction mark stays: the line is
/// the whole result, where a letter of one text says nothing about a mark in another.
pub(crate) fn harmless_json(json: &str) -> String {
    write_out(json, false, |c, out| {
        for unit in c.encode_utf16(&mut [0; 2]) {
            let _ = write!(out, "\\u{unit:04x}");
        }
    })
}

fn write_out(text: &str, right_to_left: bool, escape: impl Fn(char, &mut String)) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut before = None;
    while let Some(c) = chars.next() {
        let stays = if c.is_control() {
            c == '\t'
        } else {
            !is_unseen(c) || needed(c, before, chars.peek().copied(), right_to_left)
        };
        if stays {
            out.push(c);
        } else {
            escape(c, &mut out);
        }
        before = Some(c);
    }
    out
}

/// A character that is not seen itself: it reorders the text around it, or a terminal shows
/// nothing or a blank for it. These are Unicode's `Default_Ignorable_Code_Point`, the line and
/// paragraph separators and the marks around an annotation.
fn is_unseen(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}'
        | '\u{180b}'..='\u{180f}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}'
        | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1bca0}'..='\u{1bca3}'
        | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// Whether real text needs the unseen `c` where it stands. In a script of plain ASCII nothing
/// does, so there each one is written out.
fn needed(c: char, before: Option<char>, after: Option<char>, right_to_left: bool) -> bool {
    match c {
        // The direction marks put a full stop or `C++` on the right side in Hebrew or Arabic.
        // With no such letter in the text they still swap numbers: `kill 10 20` can show as
        // `kill 20 10`.
        '\u{61c}' | '\u{200e}' | '\u{200f}' => right_to_left,
        // Joiners, word breaks and variation selectors: they build an emoji such as a
        // technician, or shape letters in Persian, Hindi, Khmer or Mongolian. One stays only
        // beside a character of such text, so a run of them cannot carry a hidden message.
        '\u{34f}'
        | '\u{180b}'..='\u{180f}'
        | '\u{200b}'..='\u{200d}'
        | '\u{fe00}'..='\u{fe0f}'
        | '\u{e0100}'..='\u{e01ef}' => [before, after]
            .into_iter()
            .flatten()
            .any(|c| !c.is_ascii() && !c.is_control() && !c.is_whitespace() && !is_unseen(c)),
        _ => false,
    }
}

/// A letter of a script written from right to left, such as Hebrew, Arabic or Adlam: Unicode
/// keeps these blocks for them.
fn is_right_to_left(c: char) -> bool {
    c.is_alphabetic()
        && matches!(c,
            '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}'
            | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
}

#[cfg(test)]
pub(crate) mod tests {
    //! Intent: issue #108, the characters of a fetched skill or tool that reorder or hide text
    //! are shown as visible text, above all in the script a person reads before an allow, and
    //! the joiners inside an emoji and the marks right-to-left languages need stay as they are.
    //! Layer: unit, because the rule is a pure function of a character and its neighbours, so
    //! each such character can be tried beside each kind of neighbour.
    use super::*;

    /// The characters that are not seen themselves, typed from Unicode 17: the 4,174 of
    /// `Default_Ignorable_Code_Point` in `DerivedCoreProperties.txt`, then the line and
    /// paragraph separators (U+2028, U+2029) and the annotation marks (U+FFF9 to U+FFFB).
    pub(crate) fn unseen() -> impl Iterator<Item = char> {
        [
            0xad..=0xad,
            0x34f..=0x34f,
            0x61c..=0x61c,
            0x115f..=0x1160,
            0x17b4..=0x17b5,
            0x180b..=0x180f,
            0x200b..=0x200f,
            0x202a..=0x202e,
            0x2060..=0x206f,
            0x3164..=0x3164,
            0xfe00..=0xfe0f,
            0xfeff..=0xfeff,
            0xffa0..=0xffa0,
            0xfff0..=0xfff8,
            0x1bca0..=0x1bca3,
            0x1d173..=0x1d17a,
            0xe0000..=0xe0fff,
            0x2028..=0x2029,
            0xfff9..=0xfffb,
        ]
        .into_iter()
        .flatten()
        .filter_map(char::from_u32)
    }

    #[test]
    fn an_unseen_character_stays_only_where_real_text_needs_it() {
        assert_eq!(unseen().count(), 4_174 + 2 + 3);
        let marks = ['\u{61c}', '\u{200e}', '\u{200f}'];
        let joins = |c: char| {
            c == '\u{34f}'
                || ('\u{180b}'..='\u{180f}').contains(&c)
                || ('\u{200b}'..='\u{200d}').contains(&c)
                || ('\u{fe00}'..='\u{fe0f}').contains(&c)
                || ('\u{e0100}'..='\u{e01ef}').contains(&c)
        };
        // Before it, after it, whether a visible character that is not ASCII touches it, and
        // whether the text has a right-to-left letter.
        let places = [
            ("", "", false, false),
            ("con", "fig", false, false),
            ("kill ", "10 20", false, false),
            ("\u{a0}", "\u{3000}", false, false),
            ("\u{9b}", "\u{85}", false, false),
            ("é \u{202e}", "\u{200d} é", false, false),
            ("caf\u{e9}", "s", true, false),
            ("1", "\u{20e3}", true, false),
            ("\u{1f469}", "\u{1f4bb}", true, false),
            ("می", "کند", true, true),
            ("C++", " לפני", false, true),
            ("סקירת C++", "", false, true),
            ("𞤀 ", "", false, true),
        ];
        for c in unseen() {
            for (before, after, touched, right_to_left) in places {
                let stays = (joins(c) && touched) || (marks.contains(&c) && right_to_left);
                let shown = harmless(&format!("{before}{c}{after}"));
                let written = format!("\\u{{{:x}}}", u32::from(c));
                assert_eq!(
                    (shown.contains(c), shown.contains(&written)),
                    (stays, !stays),
                    "{c:?} between {before:?} and {after:?}: {shown:?}"
                );
            }
        }
    }

    /// Text as people write it: none of it may change.
    #[test]
    fn text_that_needs_an_unseen_character_prints_as_it_was_written() {
        for text in [
            "Ship with the team \u{1f469}\u{200d}\u{1f4bb} and check it",
            "\u{1f469}\u{1f3fd}\u{200d}\u{1f52c} \u{2764}\u{fe0f}\u{200d}\u{1f525} 1\u{fe0f}\u{20e3} \u{26a0}\u{fe0f} \u{2714}\u{fe0e}",
            "\u{1f3f3}\u{fe0f}\u{200d}\u{26a7}\u{fe0f}",
            "סקירת קוד ב-C++\u{200e}",
            "مراجعة (HTTP)\u{200f}، ثم 5\u{61c}-3",
            "بررسی می\u{200c}کند",
            "क्\u{200d}ष और क्\u{200c}ष",
            "ពិនិត្យ\u{200b}កូដ",
            "葛\u{e0100}城市",
        ] {
            assert_eq!(harmless(text), text);
        }
    }

    /// A character that stays beside one letter must not open the way for a run of them, which
    /// can carry a whole message.
    #[test]
    fn a_message_in_a_run_of_unseen_characters_is_written_out() {
        assert_eq!(
            harmless("ok \u{1f642}\u{e0158}\u{e0159}\u{e015a} go"),
            "ok \u{1f642}\u{e0158}\\u{e0159}\\u{e015a} go"
        );
        assert_eq!(
            harmless("Format.\u{e0052}\u{e0075}\u{e006e}"),
            r"Format.\u{e0052}\u{e0075}\u{e006e}"
        );
    }

    /// One JSON line holds every text of a result: Hebrew in a description must not let a mark
    /// swap the numbers in a script.
    #[test]
    fn json_writes_a_direction_mark_out_whatever_else_the_result_holds() {
        assert_eq!(
            harmless_json("{\"description\":\"סקירה\",\"line\":\"kill \u{200f}10 20\"}"),
            "{\"description\":\"סקירה\",\"line\":\"kill \\u200f10 20\"}"
        );
    }
}
