use super::*;
use crate::host::fake;

fn app() -> App {
    fake::with(|h| *h = fake::Host::default());
    App::new(1.0, 900, 600)
}

#[test]
fn custom_draft_cancels_or_applies_all_four_scripts_through_the_field_routes() {
    let mut app = app();
    app.set_grouping(Grouping::Album);
    app.set_grouping(Grouping::Custom);
    assert_eq!(app.view.grouping, Grouping::Album);
    assert_eq!(
        app.group_form.as_ref().unwrap().fields[0].text.text(),
        "[%album%]"
    );
    assert!(app.look_key(0x1b, Mods::NONE));
    assert!(!app.modal_form_open());
    assert_eq!(app.view.grouping, Grouping::Album);

    app.set_grouping(Grouping::Custom);
    let ctrl = Mods {
        ctrl: true,
        ..Mods::NONE
    };
    app.look_key(0x41, ctrl);
    for (i, script) in [
        "[%artist%]",
        "Artist %artist%",
        "[%album%]",
        "%date% %album%",
    ]
    .into_iter()
    .enumerate()
    {
        if i != 0 {
            app.look_key(0x09, Mods::NONE);
        }
        for ch in script.chars() {
            assert!(app.char_in(ch));
        }
    }
    assert_eq!(app.view.grouping, Grouping::Album);
    app.look_key(0x0d, Mods::NONE);
    assert!(!app.modal_form_open());
    let expected = Custom {
        key: "[%artist%]".into(),
        head: "Artist %artist%".into(),
        sub_key: "[%album%]".into(),
        sub_head: "%date% %album%".into(),
    };
    assert_eq!(app.view.custom, expected);
    assert_eq!(app.view.grouping, Grouping::Custom);
    assert_eq!(
        crate::playlist::view::View::parse(&host::view_get()).custom,
        expected
    );
}

#[test]
fn custom_fields_open_edit_menus_and_cancel_edge_drag_on_focus_loss() {
    let mut app = app();
    app.open_group_form();
    let layout = app.group_geometry();
    let r = layout.fields[0];
    app.look_right_press(r.cx(), r.cy());
    assert!(app.group_form.as_ref().unwrap().menu_open());
    app.look_key(0x1b, Mods::NONE);
    assert!(app.modal_form_open());
    assert!(!app.group_form.as_ref().unwrap().menu_open());
    let form = app.group_form.as_mut().unwrap();
    form.fields[0].text.set_text(&"%album%".repeat(400));
    app.group_press((r.cx(), r.cy()), Mods::NONE, false);
    app.group_pointer((r.right() + 100.0, r.cy()));
    assert!(app.group_deadline().is_some());
    app.text_focus_lost();
    assert!(!app.group_form.as_ref().unwrap().dragging());
    assert!(app.group_deadline().is_none());
    assert!(app.look_keyboard_menu());
    assert!(app.group_form.as_ref().unwrap().menu_open());
}

#[test]
fn a_middle_press_in_custom_grouping_closes_the_fields_edit_menu() {
    let mut app = app();
    app.set_grouping(Grouping::Custom);
    app.paint();
    let r = app.group_geometry().fields[0];
    let (x, y) = (r.cx() as i32, r.cy() as i32);
    app.right_down(x, y);
    assert!(app.group_form.as_ref().unwrap().menu_open());
    app.middle_down(x, y);
    app.middle_up(x, y);
    assert!(app.modal_form_open());
    assert!(!app.group_form.as_ref().unwrap().menu_open());
    assert!(app.pending.is_empty());
}
