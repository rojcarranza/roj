//! Intent: "let an update of a large space finish" when "one request" of it stalls. Two copies of a
//! public space of 1,714 pages ended after about 60 requests with "the wiki did not answer in
//! time", and the same request was answered at once when it was sent again.
//! Layer: end to end, as in `wiki_copy.rs`, because what stalls is the wiki's tool, which Roj has
//! to stop before it asks again. `ROJ_TEST_TIME_IS_UP` stands for the two minutes, in debug
//! builds only.
#![cfg(debug_assertions)]
use super::*;

/// An update of a copy of which one page changed, in which these requests stall.
fn update_with_stalls(s: &Setup, at: &[usize], word: &str) -> std::process::Output {
    s.wiki.say(MEMORY, &format!("<p>{word}</p>"));
    s.wiki.asked();
    let faults: Vec<String> = at.iter().map(|n| format!("{n} stall")).collect();
    write(&s.wiki.0, "fault", &faults.join("\n"));
    roj(&s.h, &s.dir, &s.wiki)
        .env("ROJ_TEST_TIME_IS_UP", s.base.path().join("time-is-up"))
        .env("ROJ_FORMAT", "json")
        .args(["wiki", "update", "maven"])
        .output()
        .unwrap()
}

/// Each request of an update in turn: two find the space, three list it, one reads the text and
/// two find the space again.
#[test]
fn an_update_in_which_one_request_stalls_asks_it_again_and_goes_on() {
    let s = setup();
    s.update();
    for at in 0..8 {
        let word = format!("After stall {at}.");
        let out = update_with_stalls(&s, &[at], &word);
        assert!(out.status.success(), "{at}: {out:?}");
        let asked = s.wiki.asked();
        assert_eq!(asked.len(), 9, "{at}: {asked:#?}");
        assert_eq!(asked[at], asked[at + 1], "{at}");
        assert!(text_of(&s.published()).contains(&word), "{at}");
        assert_eq!(s.pages().len(), 5, "{at}");
    }
}

/// `docs/usage.md`: "when a request fails ... both copies stay as they were". A wiki that is
/// down is not asked for ever.
#[test]
fn a_request_that_stalls_twice_ends_the_update_and_changes_neither_copy() {
    let s = setup();
    s.update();
    let before = (s.published(), snapshot(&current(&s.h)));
    for at in [0, 3, 5] {
        let out = update_with_stalls(&s, &[at, at + 1], "Never copied.");
        assert!(!out.status.success(), "{at}: {out:?}");
        let said = String::from_utf8(out.stdout).unwrap();
        assert!(said.contains("did not answer in time"), "{at}: {said}");
        let asked = s.wiki.asked();
        assert_eq!(asked.len(), at + 2, "{at}: {asked:#?}");
        assert_eq!(s.published(), before.0, "{at}");
        assert_unchanged(&before.1, &snapshot(&current(&s.h)));
    }
}
