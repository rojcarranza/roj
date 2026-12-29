//! Intent: rule R13, "a page with a read restriction, its own or from a page above, is never copied
//! from a Confluence space, and neither is a page in which a secret is found", and issue 217: a
//! page this person may not view is such a page, and is no refused sign-in.
//! Layer: end to end, as in `wiki_copy.rs`, because the claims reach from the answer the wiki's
//! tool prints to the files in the repository.
use super::*;

impl Wiki {
    /// Pages this person may no longer view, which the wiki's list then leaves out.
    fn hide(&self, ids: &[&str]) {
        write(&self.0, "hidden", &ids.join("\n"));
        let listed: Vec<&str> = PAGES.into_iter().filter(|p| !ids.contains(p)).collect();
        self.list(&listed);
    }
}

/// A bug this fixes (issue 217): Data Center answers 403, not 404, for a page this person may not
/// view, and that ended the update as a refused sign-in. Every page below such a page is left out
/// and counted, in a first copy too.
#[test]
fn a_page_above_that_this_person_may_not_view_leaves_out_all_below_it() {
    let s = setup();
    s.wiki.change("30740239", |p| p["ancestors"] = json!([]));
    s.wiki.hide(&[PARENT]);
    let done = s.update();
    assert_eq!(done["added"], 1, "{done}");
    assert_eq!(
        [&done["copy"]["restricted"], &done["copy"]["unknown"]],
        [3, 0]
    );
    assert_eq!(s.pages(), ["30740239".to_string()].into());
}

/// The same 403 (issue 217) for a page the last copy has: its text leaves both copies, also when
/// it is shut after the wiki listed it and before its new text is read.
#[test]
fn a_copied_page_this_person_may_no_longer_view_leaves_both_copies() {
    let s = setup();
    s.update();
    s.wiki.hide(&[PLUGIN]);
    let done = s.update();
    assert_eq!(done["removed"], 1, "{done}");
    assert_eq!(
        s.pages(),
        [PARENT, MEMORY, "30740239", "5604505"]
            .map(str::to_string)
            .into()
    );
    let copy = text_of(&s.published());
    assert!(!copy.contains("NoPluginFound"), "its title is still there");

    s.wiki.say(MEMORY, "<p>New.</p>");
    s.wiki.hide(&[PLUGIN, MEMORY]);
    s.wiki.list(&[PARENT, MEMORY, "30740239", "5604505"]);
    assert_eq!(s.update()["removed"], 1);
    assert_eq!(
        s.pages(),
        [PARENT, "30740239", "5604505"].map(str::to_string).into()
    );
}

/// Issue 217: "Keep "refused the sign-in" for 401, and for a 403 on the first request (the space
/// itself) or where `valid` is false." Taking one of these for a page
/// nobody may view would empty the copy.
#[test]
fn a_sign_in_the_wiki_refuses_is_never_taken_for_a_restricted_page() {
    let s = setup();
    s.update();
    let before = (s.published(), snapshot(&current(&s.h)));
    s.wiki.hide(&[PARENT]);
    // Counted from 0: request 1 is the space, 2 and 3 its list, and 4 asks for the page above.
    for fault in [
        "1 not-allowed",
        "2 not-allowed",
        "4 signed-out",
        "4 not-valid",
        "4 forbidden",
    ] {
        s.wiki.asked();
        write(&s.wiki.0, "fault", fault);
        let said = s.refused();
        assert!(said.contains("refused the sign-in"), "{fault}: {said}");
        let asked = s.wiki.asked();
        let at: usize = fault[..1].parse().unwrap();
        assert_eq!(asked.len(), at + 1, "{fault}: {asked:?}");
        assert_eq!(
            asked[at].starts_with(&format!("content/{PARENT} ")),
            at == 4,
            "{fault}: {asked:?}"
        );
        assert_eq!(s.published(), before.0, "{fault}");
        assert_unchanged(&before.1, &snapshot(&current(&s.h)));
    }
}

/// `docs/usage.md`: "when a request fails, the sign-in has ended or the list of pages is not whole,
/// both copies stay as they were". A signed-out caller gets the 403 of a restricted page (issue
/// 217), an empty search and lists without the pages, so the sign-in ends before each request of
/// an update in turn.
#[test]
fn a_sign_in_that_ends_during_an_update_changes_neither_copy() {
    let s = setup();
    s.update();
    let before = (s.published(), snapshot(&current(&s.h)));
    s.wiki.say(MEMORY, "<p>New.</p>");
    // Two requests find the space, three list it, one reads the text and two find it again.
    for from in 0..8 {
        s.wiki.asked();
        write(&s.wiki.0, "signed-out-from", &from.to_string());
        let said = s.refused();
        assert!(said.contains("sign"), "{from}: {said}");
        let asked = s.wiki.asked();
        assert!(asked.len() > from, "{from}: {asked:?}");
        assert_eq!(s.published(), before.0, "{from}");
        assert_unchanged(&before.1, &snapshot(&current(&s.h)));
    }
    std::fs::remove_file(s.wiki.0.join("signed-out-from")).unwrap();
    s.wiki.asked();
    assert_eq!(s.update()["changed"], 1);
    assert_eq!(s.wiki.asked().len(), 8);
}

/// Issue 215's small ask: "a link to the "Your wiki, searched first" section would save a search,
/// because the tool also needs installing and signing in first".
#[test]
fn a_wiki_tool_that_is_not_registered_leads_to_the_steps_that_install_it() {
    let h = Home::new();
    let dir = project(&h, "app");
    let add =
        "wiki add maven --space MAVEN --repo https://example.com/you/copy.git --tool confluence";
    let said = fails(roj_in(&h, &dir, "work").args(add.split(' ')))
        .1
        .to_string();
    assert!(said.contains("not-registered"), "{said}");
    assert!(said.contains("roj tool add confluence --use"), "{said}");
    let section = "docs/usage.md#your-wiki-searched-first";
    assert!(said.contains(section), "{said}");
}

/// Source: rule R13. The cases and their answers are those of its proof (`proofs/cases/R13.txt`),
/// so this ties the proof to the program, also on a computer without Lean. All cases are trees
/// of one space, which one update copies. `proofs/cases/R13.sh` names other cases in `R13_CASES`
/// and takes the program's own answers from `R13_ANSWERS`.
#[test]
fn the_program_copies_the_pages_the_proof_of_r13_says() {
    let cases = std::env::var_os("R13_CASES").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../proofs/cases/R13.txt"),
        PathBuf::from,
    );
    let cases = std::fs::read_to_string(cases).unwrap();
    let cases: Vec<(&str, &str)> = cases
        .lines()
        .map(|l| l.trim().split_once(" => ").expect(l))
        .collect();
    let s = setup();
    let recorded = s.wiki.page(MEMORY);
    let (mut listed, mut hidden) = (Vec::new(), Vec::new());
    for (n, (pages, _)) in cases.iter().enumerate() {
        // No case has more than nine pages, so each case has its own ten numbers.
        let number = |id: &str| (n * 10 + id.parse::<usize>().unwrap() + 1000).to_string();
        for page in pages.split(' ') {
            let (id, said) = page.split_once(':').unwrap();
            let id = number(id);
            let (said, above) = said.split_once('^').unwrap_or((said, ""));
            let above = above.split(',').filter(|up| !up.is_empty());
            let answer = said.trim_start_matches('-');
            if answer == said {
                listed.push(id.clone());
            }
            let mut page = recorded.clone();
            page["id"] = id.as_str().into();
            page["title"] = format!("Page {id}").into();
            page["ancestors"] = above.map(|up| json!({ "id": number(up) })).collect();
            page["body"]["storage"]["value"] = "<p>Text.</p>".into();
            match answer {
                "open" => {}
                "secret" => {
                    page["body"]["storage"]["value"] = "<p>Try Tulip-4417-river</p>".into();
                }
                "named" => restrict(&mut page),
                "notsaid" => drop(page.as_object_mut().unwrap().remove("restrictions")),
                "abovenotsaid" => drop(page.as_object_mut().unwrap().remove("ancestors")),
                "maynotview" => hidden.push(id.clone()),
                "nothing" => continue,
                _ => panic!("no such answer: {answer}"),
            }
            s.wiki.put(&id, &page);
        }
    }
    write(&s.wiki.0, "part", "50");
    write(&s.wiki.0, "list", &listed.join("\n"));
    write(&s.wiki.0, "hidden", &hidden.join("\n"));
    s.update();
    let copied = s.pages();
    let answers: Vec<String> = (0..cases.len())
        .map(|n| {
            let ids: Vec<String> = (1..10)
                .filter(|id| copied.contains(&(n * 10 + id + 1000).to_string()))
                .map(|id| id.to_string())
                .collect();
            if ids.is_empty() {
                "none".to_string()
            } else {
                ids.join(",")
            }
        })
        .collect();
    if let Some(to) = std::env::var_os("R13_ANSWERS") {
        std::fs::write(to, answers.join("\n") + "\n").unwrap();
    }
    for ((pages, want), got) in cases.iter().zip(&answers) {
        assert_eq!(got, want, "{pages}");
    }
}
