//! Intent: issue 233, "the update copies the rest of the space and names the page it left out. A
//! page that is already in the copy stays there. A failure that is not about one page still ends
//! the update and changes neither copy."
//! Layer: end to end, as in `wiki_copy.rs`, because the claims reach from the words the wiki's
//! tool prints to the files in the repository. Every set of pages without a text is tried in
//! `crates/roj-core/src/wiki_copy/rules.rs`.
use super::*;

impl Wiki {
    /// From now on the wiki cannot give this page's text. Gives that text, for `repair`.
    fn lose_the_text_of(&self, id: &str) -> Value {
        let mut page = self.page(id);
        let text = page.as_object_mut().unwrap().remove("body").unwrap();
        self.put(id, &page);
        text
    }

    fn repair(&self, id: &str, text: &Value) {
        self.change(id, |p| p["body"] = text.clone());
    }
}

fn printed(s: &Setup) -> String {
    let mut cmd = roj(&s.h, &s.dir, &s.wiki);
    cmd.env("ROJ_FORMAT", "agent")
        .args(["wiki", "update", "maven"]);
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// Two of four public spaces could not be copied at all: the first copy ended at such a page, and
/// so did every one after it.
#[test]
fn a_page_whose_text_the_wiki_cannot_give_is_named_and_the_rest_is_copied() {
    let s = setup();
    let text = s.wiki.lose_the_text_of(PLUGIN);
    let done = s.update();
    let named = "page 4589160: the wiki answered 500 for its text";
    assert_eq!(done["copy"]["unreadable"], json!([named]), "{done}");
    assert_eq!([&done["added"], &done["copy"]["read"]], [4, 4], "{done}");
    assert_eq!(
        s.pages(),
        [PARENT, MEMORY, "30740239", "5604505"]
            .map(str::to_string)
            .into()
    );

    // It is asked for again each time, and comes along once somebody has repaired it.
    let again = printed(&s);
    assert!(again.contains(&format!("left out: {named}")), "{again}");
    s.wiki.repair(PLUGIN, &text);
    let done = s.update();
    assert_eq!(done["added"], 1, "{done}");
    assert_eq!(done["copy"]["unreadable"], json!([]), "{done}");
    assert_eq!(s.pages().len(), 5);
}

#[test]
fn a_copied_page_whose_new_text_the_wiki_cannot_give_stays_as_it_was() {
    let s = setup();
    s.update();
    let file = |s: &Setup, id: &str| {
        let start = format!("MAVEN/{id}-");
        let mut all = s.published().into_iter();
        all.find(|(name, _)| name.starts_with(&start)).unwrap()
    };
    let old = file(&s, PLUGIN);
    s.wiki.say(PLUGIN, "<p>Quokka words.</p>");
    s.wiki.change(PLUGIN, |p| p["title"] = "Another".into());
    s.wiki.say(MEMORY, "<p>Numbat words.</p>");
    let text = s.wiki.lose_the_text_of(PLUGIN);
    let done = s.update();
    assert_eq!(done["copy"]["kept"], json!(["page 4589160"]), "{done}");
    assert_eq!(done["copy"]["unreadable"], json!([]), "{done}");
    assert_eq!([&done["changed"], &done["removed"]], [1, 0], "{done}");
    assert_eq!(file(&s, PLUGIN), old);
    assert!(file(&s, MEMORY).1.contains("Numbat words."));
    assert_eq!(s.pages().len(), 5);

    let again = printed(&s);
    let line = "kept as it was, the wiki answered 500 for its new text: page 4589160";
    assert!(again.contains(line), "{again}");
    s.wiki.repair(PLUGIN, &text);
    assert_eq!(s.update()["changed"], 1);
    assert!(file(&s, PLUGIN).1.contains("Quokka words."));
}

/// A 500 for each kind of request but the ones for one page's text by itself, another failure for
/// the page without a text, and then a wiki that gives no page's text. `rules.rs` has a 500 for
/// every request.
#[test]
fn a_failure_that_is_not_about_one_page_ends_the_update_and_changes_neither_copy() {
    let s = setup();
    s.update();
    let before = (s.published(), snapshot(&current(&s.h)));
    s.wiki.say(PLUGIN, "<p>New.</p>");
    s.wiki.lose_the_text_of(PLUGIN);
    let same = |case: &str| {
        assert_eq!(s.published(), before.0, "{case}");
        assert_unchanged(&before.1, &snapshot(&current(&s.h)));
        assert!(s.doctor().contains("its last update failed: "), "{case}");
    };
    // Counted from 0: 1 is the space, 2 to 4 its list and 5 the search for the text. 6 asks for
    // the page with its text, 7 without it, 8 for another page's text and 9 for the space again.
    for (fault, why) in [
        ("1 broken", "status code 500"),
        ("2 broken", "status code 500"),
        ("4 broken", "status code 500"),
        ("5 broken", "status code 500"),
        ("6 unavailable", "status code 503"),
        ("6 unreachable", "ECONNREFUSED"),
        ("7 broken", "status code 500"),
        ("9 broken", "status code 500"),
    ] {
        s.wiki.asked();
        write(&s.wiki.0, "fault", fault);
        let said = s.refused();
        assert!(said.contains(why), "{fault}: {said}");
        let at: usize = fault[..1].parse().unwrap();
        assert_eq!(s.wiki.asked().len(), at + 1, "{fault}");
        same(fault);
    }
    std::fs::remove_file(s.wiki.0.join("fault")).unwrap();

    let others = [PARENT, MEMORY, "30740239", "5604505"];
    let texts = others.map(|id| (id, s.wiki.lose_the_text_of(id)));
    let said = s.refused();
    assert!(said.contains("the text of every page asked for"), "{said}");
    same("no text");

    for (id, text) in &texts {
        s.wiki.repair(id, text);
    }
    s.update();
    assert!(!s.doctor().contains("last update failed"));
}
