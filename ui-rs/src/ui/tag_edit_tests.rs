use super::*;
use crate::host::fake;

fn app(selected: [bool; 3]) -> App {
    fake::reset();
    fake::with(|h| {
        h.pl = ["first", "second", "third"].map(String::from).to_vec();
        h.pl_selected = selected.to_vec();
        h.pl_focus = 0;
        h.fields.insert("title".into(), h.pl.clone());
        h.fields.insert(
            "tracknumber".into(),
            ["1", "2", "3"].map(String::from).to_vec(),
        );
    });
    let mut a = App::new(1.0, 1100, 700);
    a.refresh();
    a.playlist_keys = true;
    a
}

fn begin(a: &mut App) {
    assert!(a.key_down(0x71, Mods::NONE));
    assert!(a.tag_edit.is_some());
}

fn draft(a: &mut App, value: &str) {
    for ch in value.chars() {
        assert!(a.char_in(ch));
    }
}

fn enter(a: &mut App) {
    assert!(a.key_down(0x0d, Mods::NONE));
    a.apply_actions();
}

fn titles() -> Vec<String> {
    fake::with(|h| h.fields["title"].clone())
}

fn no_write(a: &mut App) {
    a.apply_actions();
    assert!(a.tag_edit.is_none());
    assert_eq!(titles(), ["first", "second", "third"]);
    fake::with(|h| {
        assert!(h.field_taken.is_none());
        assert!(!h.calls.iter().any(|s| s.starts_with("field commit")));
    });
}

fn with_draft() -> App {
    let mut a = app([true, false, false]);
    begin(&mut a);
    draft(&mut a, "discard");
    a
}

fn scrolled_flat_playlist(focus: i32) -> App {
    let mut a = app([true, false, false]);
    fake::with(|h| {
        h.pl = (0..64).map(|i| format!("Track {i}")).collect();
        h.pl_selected = vec![false; h.pl.len()];
        h.pl_focus = focus;
        h.fields.insert("title".into(), h.pl.clone());
    });
    a.set_grouping(crate::playlist::view::Grouping::None);
    a.event(host::EV_PLAYLIST, 0.0);
    let list = a.playlist_rect().unwrap();
    assert!(a.playlist.scroll_by(0.3, list));
    a.refresh();
    a
}

#[test]
fn f2_reveals_a_partly_visible_focused_track_and_opens_its_editor() {
    let mut a = scrolled_flat_playlist(0);
    let list = a.playlist_rect().unwrap();
    assert_eq!(a.playlist.row_at(list, list.cx(), list.y + 1.0), Some(0));
    assert!(a.playlist.item_rect(list, 0).is_none());

    begin(&mut a);
    assert!(a.playlist.item_rect(list, 0).is_some());
    assert!(a.tag_area().is_some());
    assert_eq!(a.tag_edit.as_ref().unwrap().field.text(), "Track 0");
    a.key_down(0x1b, Mods::NONE);
    fake::with(|h| assert!(h.field_taken.is_none()));
}

#[test]
fn f2_scrolls_to_an_offscreen_focused_track_and_opens_its_editor() {
    let mut a = scrolled_flat_playlist(40);
    let list = a.playlist_rect().unwrap();
    let old_scroll = a.playlist.scroll();
    assert!(a.playlist.item_rect(list, 40).is_none());

    begin(&mut a);
    assert!(a.playlist.scroll() > old_scroll);
    assert!(a.playlist.item_rect(list, 40).is_some());
    assert!(a.tag_area().is_some());
    assert_eq!(a.tag_edit.as_ref().unwrap().field.text(), "Track 40");
    a.key_down(0x1b, Mods::NONE);
    fake::with(|h| assert!(h.field_taken.is_none()));
}

fn folded_album() -> App {
    let mut a = app([true, true, false]);
    fake::with(|h| h.pl_keys = Some(vec!["Album".into(); 3]));
    a.event(host::EV_PLAYLIST, 0.0);
    let list = a.playlist_rect().unwrap();
    let (x, y) = ((list.x + 10.0) as i32, (list.y + 10.0) as i32);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
    assert!(a.playlist.item_rect(list, 0).is_none());
    a
}

#[test]
fn f2_consumes_the_key_without_capturing_tracks_behind_a_fold() {
    let mut a = folded_album();
    assert!(a.key_down(0x71, Mods::NONE));
    assert!(a.tag_edit.is_none());
    fake::with(|h| assert!(h.field_taken.is_none()));
    a.char_in('x');
    a.key_down(0x0d, Mods::NONE);
    no_write(&mut a);
}

#[test]
fn a_returning_fold_cancels_the_draft_opened_on_its_temporary_flat_row() {
    let mut a = folded_album();
    fake::with(|h| h.pl_groups_pending = true);
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    begin(&mut a);
    draft(&mut a, "discard");

    fake::with(|h| h.pl_groups_pending = false);
    a.event(host::EV_GROUPS, 0.0);
    assert!(
        a.playlist
            .item_rect(a.playlist_rect().unwrap(), 0)
            .is_none()
    );
    assert!(a.tag_edit.is_none());
    fake::with(|h| assert!(h.field_taken.is_none()));
    a.char_in('x');
    a.key_down(0x0d, Mods::NONE);
    no_write(&mut a);
}

#[test]
fn a_field_that_needs_properties_has_a_specific_note_at_open_and_submit() {
    let mut a = app([true, true, false]);
    fake::with(|h| h.field_needs_properties = true);
    assert!(a.key_down(0x71, Mods::NONE));
    assert_eq!(a.status_text(), NEEDS_PROPERTIES);
    no_write(&mut a);

    fake::with(|h| h.field_needs_properties = false);
    begin(&mut a);
    draft(&mut a, "discard");
    fake::with(|h| h.field_needs_properties = true);
    enter(&mut a);
    assert_eq!(a.status_text(), NEEDS_PROPERTIES);
    no_write(&mut a);
}

#[test]
fn a_batch_shows_the_count_and_reserves_room_in_a_narrow_column() {
    let mut a = app([true, true, false]);
    a.tag_column = Some("track".into());
    let list = a.playlist_rect().unwrap();
    let track_width = a.playlist.spans(list)[2].1;
    begin(&mut a);
    let edit = a.tag_edit.as_ref().unwrap();
    let label = edit.batch.as_ref().unwrap();
    assert_eq!(label.text, "Editing 2 tracks");
    let area = a.tag_area().unwrap();
    assert!(area.frame().w > track_width);
    assert!(area.frame().right() - area.text().area.right() >= label.width + BATCH_GAP);
    a.tag_cancel();

    let mut a = app([true, false, false]);
    begin(&mut a);
    assert!(a.tag_edit.as_ref().unwrap().batch.is_none());
    a.tag_cancel();
}

#[test]
fn selection_event_discards_the_draft() {
    for value in [0.0, host::EV_SELECTION_FOCUS] {
        let mut a = with_draft();
        a.event(host::EV_SELECTION, value);
        no_write(&mut a);
    }
}

#[test]
fn resize_discards_the_tag_draft() {
    let mut a = with_draft();
    a.resize(1080, 690, 1.0);
    no_write(&mut a);
}

#[test]
fn scrolling_the_playlist_discards_the_tag_draft() {
    let mut a = with_draft();
    a.wheel(600, 220, -1.0);
    no_write(&mut a);
}

#[test]
fn side_button_closes_the_inline_edit_menu_and_a_form_releases_the_tag_draft() {
    for custom in [false, true] {
        let mut a = with_draft();
        a.paint();
        let field = a.tag_area().unwrap().frame();
        let (x, y) = (field.cx() as i32, field.cy() as i32);
        a.right_down(x, y);
        assert!(a.tag_menu_open());
        assert!(a.other_button_down(x, y));
        assert!(!a.tag_menu_open());
        assert!(a.tag_edit.is_some());

        if custom {
            a.set_grouping(crate::playlist::view::Grouping::Custom);
        } else {
            a.open_look();
        }
        assert!(a.modal_form_open());
        no_write(&mut a);
    }
}

#[test]
fn a_middle_press_discards_the_tag_draft() {
    let mut a = with_draft();
    a.middle_down(600, 220);
    no_write(&mut a);
}

#[test]
fn alt_discards_the_tag_draft_and_passes_the_key_on() {
    let mut a = with_draft();
    assert!(!a.key_down(
        0x12,
        Mods {
            alt: true,
            ..Mods::NONE
        }
    ));
    no_write(&mut a);
}

#[test]
fn enter_refuses_a_draft_that_reaches_the_abi_byte_limit() {
    let mut a = with_draft();
    let value = "é".repeat(host::FIELD_MAX / 2);
    a.tag_edit.as_mut().unwrap().field.set_text(&value);
    enter(&mut a);
    assert_eq!(a.status_text(), VALUE_TOO_LONG);
    no_write(&mut a);
    assert!(valid_tag_value(&value[..value.len() - 2]));
}

#[test]
fn the_submit_guard_refuses_line_breaks_and_embedded_nuls() {
    // FieldInput also cleans single-line text. Test the guard directly with unclean input.
    for value in ["part\npart", "part\rpart", "part\0part"] {
        assert!(!valid_tag_value(value), "{value:?}");
    }
    assert!(valid_tag_value("Allegro; Adagio"));
}

#[test]
fn enter_submits_only_the_edited_field_of_the_captured_selection() {
    let mut a = app([true, true, false]);
    begin(&mut a);
    assert!(a.tag_edit.as_ref().unwrap().mixed);
    draft(&mut a, "Néw; Other");
    assert_eq!(titles(), ["first", "second", "third"]);
    enter(&mut a);
    assert_eq!(titles(), ["Néw; Other", "Néw; Other", "third"]);
    fake::with(|h| {
        assert_eq!(h.fields["tracknumber"], ["1", "2", "3"]);
        assert!(h.field_taken.is_none());
    });
}

#[test]
fn a_click_in_track_number_edits_the_focus_alone_when_it_is_unselected() {
    let mut a = app([false, true, false]);
    let list = a.playlist_rect().unwrap();
    let row = a.playlist.item_rect(list, 0).unwrap();
    let (x, w) = a.playlist.spans(list)[2];
    a.mouse_down((x + w / 2.0) as i32, row.cy() as i32);
    a.cancel_drag();
    a.pending.clear();
    begin(&mut a);
    draft(&mut a, "23");
    enter(&mut a);
    assert_eq!(titles(), ["first", "second", "third"]);
    assert_eq!(
        fake::with(|h| h.fields["tracknumber"].clone()),
        ["23", "2", "3"]
    );
}

#[test]
fn untouched_single_and_mixed_values_cannot_be_written_by_enter() {
    for selected in [[true, false, false], [true, true, false]] {
        let mut a = app(selected);
        begin(&mut a);
        enter(&mut a);
        no_write(&mut a);
    }
}

#[test]
fn escape_discards_the_draft_even_with_the_edit_menu_open() {
    let mut a = app([true, false, false]);
    begin(&mut a);
    draft(&mut a, "discard");
    a.context_key(false);
    assert!(a.tag_menu_open());
    assert!(a.key_down(0x1b, Mods::NONE));
    no_write(&mut a);
}

#[test]
fn clicking_outside_discards_the_draft() {
    let mut a = app([true, false, false]);
    begin(&mut a);
    draft(&mut a, "discard");
    a.mouse_down(8, 8);
    no_write(&mut a);
}

#[test]
fn losing_keyboard_focus_discards_the_draft() {
    let mut a = app([true, false, false]);
    begin(&mut a);
    draft(&mut a, "discard");
    a.text_focus_lost();
    no_write(&mut a);
}

#[test]
fn a_structural_playlist_event_ends_the_edit_before_enter_can_retarget_it() {
    let mut a = app([true, false, false]);
    begin(&mut a);
    draft(&mut a, "discard");
    a.event(host::EV_PLAYLIST, 0.0);
    no_write(&mut a);
}

#[test]
fn a_stream_prevents_opening_the_editor_for_the_selection() {
    let mut a = app([true, true, false]);
    fake::with(|h| h.fields_stream.push(1));
    assert!(a.key_down(0x71, Mods::NONE));
    assert_eq!(a.status_text(), UNWRITABLE);
    no_write(&mut a);
}

#[test]
fn a_read_only_file_is_left_for_the_async_updater() {
    let mut a = app([true, true, false]);
    fake::with(|h| h.fields_read_only.push(1));
    begin(&mut a);
    draft(&mut a, "replacement");
    enter(&mut a);
    assert_ne!(a.status_text(), UNWRITABLE);
    assert_eq!(titles(), ["replacement", "second", "third"]);
    assert!(fake::with(|h| h
        .calls
        .contains(&"field commit title [0, 1] replacement".to_owned())));
}

#[test]
fn field_input_routes_drag_release_right_press_and_the_keyboard() {
    let mut a = app([true, false, false]);
    let long = "A long title ".repeat(100);
    fake::with(|h| h.fields.get_mut("title").unwrap()[0] = long.clone());
    begin(&mut a);
    a.paint();
    let area = a.tag_area().unwrap().frame();
    let y = area.cy() as i32;
    a.mouse_down(area.right() as i32 - 1, y);
    assert!(!a.tag_edit.as_ref().unwrap().field.has_selection());
    a.mouse_move(area.x as i32 - 10, y, true);
    assert!(a.tag_edit.as_ref().unwrap().field.has_selection());
    assert!(a.tag_next().is_some());
    a.mouse_up(area.x as i32 - 10, y);
    assert!(a.tag_next().is_none());
    a.right_down(area.cx() as i32, y);
    a.right_up(area.cx() as i32, y, false);
    assert!(a.tag_menu_open());
    assert!(a.key_down(0x1b, Mods::NONE));
    assert_eq!(titles()[0], long);
    assert!(fake::with(|h| h.field_taken.is_none()));
}

#[test]
fn delete_then_enter_clears_a_mixed_selection_only() {
    let mut a = app([true, true, false]);
    begin(&mut a);
    assert!(a.key_down(0x2e, Mods::NONE));
    enter(&mut a);
    assert_eq!(titles(), ["", "", "third"]);
}

#[test]
fn closing_an_edit_releases_the_host_without_submitting() {
    let mut a = app([true, true, false]);
    begin(&mut a);
    assert!(fake::with(|h| h.field_taken.is_some()));
    a.key_down(0x2e, Mods::NONE);
    a.tag_cancel();
    no_write(&mut a);
}
