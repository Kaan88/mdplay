//! The saved layouts' list and its text (D-070).

use super::*;

fn wide() -> Layout {
    Layout::parse("(mdplay-layout 1 (slot playlist))").expect("the format")
}

#[test]
fn saved_layouts_are_written_and_read_back_in_order() {
    let mut p = Presets::default();
    assert_eq!(
        p.save("  Wide playlist ", &wide()),
        Ok("Wide playlist".into())
    );
    let mut hidden = Layout::default_layout();
    assert!(hidden.set_hidden("console", true));
    assert!(hidden.set_locked(true));
    assert_eq!(p.save("Çok küçük", &hidden), Ok("Çok küçük".into()));
    let text = p.to_text();
    assert!(text.starts_with("mdplay-layouts 1\npreset Wide playlist\n(mdplay-layout 1\n"));
    let back = Presets::parse(&text).expect("it reads back");
    assert_eq!(back, p);
    assert_eq!(back.names(), ["Wide playlist", "Çok küçük"]);
    assert_eq!(back.layout(1), Some(hidden));
    assert_eq!(back.layout(0), Some(wide()));
    assert_eq!(back.to_text(), text);
}

#[test]
fn a_save_under_a_name_in_use_replaces_it_and_the_match_is_found() {
    let mut p = Presets::default();
    p.save("A", &wide()).expect("saved");
    p.save("B", &Layout::default_layout()).expect("saved");
    assert_eq!(p.matching(&Layout::default_layout()), Some(1));
    p.save("B", &wide()).expect("replaced");
    assert_eq!(p.len(), 2);
    assert_eq!(p.matching(&Layout::default_layout()), None);
    assert_eq!(p.matching(&wide()), Some(0), "the first of two equal ones");
}

#[test]
fn names_are_refused_when_empty_long_or_holding_a_control_character() {
    let mut p = Presets::default();
    for bad in ["", "   ", "a\nb", "tab\there", &"x".repeat(65)] {
        assert_eq!(p.save(bad, &wide()), Err(Refused::BadName), "{bad:?}");
    }
    assert!(
        p.save(&"y".repeat(64), &wide()).is_ok(),
        "64 characters fit"
    );
    assert!(
        p.save(&"ü".repeat(64), &wide()).is_ok(),
        "counted in characters"
    );
}

#[test]
fn a_rename_refuses_a_name_another_has_and_a_delete_takes_one_out() {
    let mut p = Presets::default();
    p.save("A", &wide()).expect("saved");
    p.save("B", &wide()).expect("saved");
    assert_eq!(p.rename("A", "B"), Err(Refused::Taken));
    assert_eq!(p.rename("A", " "), Err(Refused::BadName));
    assert_eq!(p.rename("Z", "Q"), Err(Refused::Missing));
    assert_eq!(p.rename("A", "A"), Ok("A".into()), "its own name again");
    assert_eq!(p.rename("A", " C "), Ok("C".into()));
    assert_eq!(p.names(), ["C", "B"]);
    assert!(p.delete("C"));
    assert!(!p.delete("C"));
    assert_eq!(p.names(), ["B"]);
}

#[test]
fn no_more_than_the_most_are_kept() {
    let mut p = Presets::default();
    for i in 0..MAX_PRESETS {
        p.save(&format!("L{i}"), &wide()).expect("room");
    }
    assert_eq!(p.save("one more", &wide()), Err(Refused::Full));
    assert_eq!(
        p.save("L3", &Layout::default_layout()).map(|_| p.len()),
        Ok(MAX_PRESETS)
    );
    assert!(Presets::parse(&p.to_text()).is_some());
}

#[test]
fn the_list_refuses_malformed_text_without_panicking() {
    let one = "(mdplay-layout 1 (slot playlist))";
    let bad = [
        String::new(),
        "mdplay-layouts 2\n".into(),
        "mdplay-layout 1\n".into(),
        format!("mdplay-layouts 1\n{one}\n"),
        format!("mdplay-layouts 1\npreset \n{one}\n"),
        "mdplay-layouts 1\npreset A\n".to_string(),
        "mdplay-layouts 1\npreset A\n(mdplay-layout 1 (slot\n".to_string(),
        format!("mdplay-layouts 1\npreset A\n{one}\npreset A\n{one}\n"),
        format!("mdplay-layouts 1\npreset A\n{one}\n{one}\n"),
        format!("mdplay-layouts 1\npreset A\u{7}\n{one}\n"),
        format!("mdplay-layouts 1\npreset {}\n{one}\n", "n".repeat(65)),
        (0..=MAX_PRESETS).fold("mdplay-layouts 1\n".to_string(), |s, i| {
            s + &format!("preset L{i}\n{one}\n")
        }),
        "x".repeat(MAX_TEXT + 1),
    ];
    for text in &bad {
        assert!(Presets::parse(text).is_none(), "{text:?} must be refused");
        assert!(Presets::parse_or_empty(text).is_empty());
    }
    assert_eq!(
        Presets::parse("mdplay-layouts 1\n").map(|p| p.len()),
        Some(0),
        "an empty list"
    );
    assert_eq!(
        Presets::parse(&format!("mdplay-layouts 1\r\npreset A\r\n{one}\r\n")).map(|p| p.len()),
        Some(1),
        "line ends of either kind"
    );
}

#[test]
fn a_saved_layout_with_an_option_this_version_does_not_know_still_reads() {
    // As the branch build of D-080 wrote a layout with Lock reordering in it.
    let text = "mdplay-layouts 1\npreset Wide\n(mdplay-layout 2\n  (order-locked)\n  \
        (slot playlist)\n)\npreset Other\n(mdplay-layout 1 (slot playlist))\n";
    let p = Presets::parse(text).expect("the list reads");
    assert_eq!(p.names(), ["Wide", "Other"]);
    assert_eq!(p.layout(0), Some(wide()));
}
