//! Tests of the toolbar's choices (L3, D-029): one Play/Pause or two buttons, and the seek bar on
//! its own row, in the toolbar, or after a now-playing strip; and a narrow toolbar dropping what
//! does not fit rather than drawing past the menu button.

use super::*;
use crate::host::fake;
use crate::theme::{MenuBar, SeekBar, Transport};

/// A stopped app at `w`x700 with the look's toolbar choices set.
fn tools_app(w: u32, transport: Transport, seek: SeekBar) -> App {
    fake::reset();
    let mut a = App::new(1.0, w, 700);
    a.look.transport = transport;
    a.look.seek = seek;
    a.apply_look();
    a.paint();
    a
}

fn actions(a: &mut App) -> Vec<String> {
    std::mem::take(&mut a.pending)
        .iter()
        .map(|x| format!("{x:?}"))
        .collect()
}

fn click(a: &mut App, r: Rect) {
    let (x, y) = (r.cx() as i32, r.cy() as i32);
    a.mouse_move(x, y, false);
    a.mouse_down(x, y);
    a.mouse_up(x, y);
}

/// The pixel at logical (x, y) at 100%.
fn px(a: &App, x: f32, y: f32) -> Rgb {
    let b = a.bitmap();
    let i = (y as usize * b.width as usize + x as usize) * 4;
    [b.pixels[i + 2], b.pixels[i + 1], b.pixels[i]]
}

#[test]
fn the_owners_look_has_one_play_pause_and_the_seek_bar_on_its_row() {
    fake::reset();
    let a = App::new(1.0, 1100, 700);
    assert_eq!(a.skin.transport, Transport::Toggle);
    assert_eq!(a.skin.seek, SeekBar::Row);
    assert_eq!(Skin::classic().transport, Transport::Separate);
}

#[test]
fn one_play_pause_takes_plays_place_and_the_rest_close_up() {
    let a = tools_app(1100, Transport::Toggle, SeekBar::Row);
    let two = tools_app(1100, Transport::Separate, SeekBar::Row);
    let (l, l2) = (a.geom(), two.geom());
    assert_eq!(l.buttons[1], l2.buttons[1], "the toggle where Play was");
    assert_eq!(l.buttons[2].w, 0.0, "no Pause");
    assert_eq!(
        l.buttons[3].x,
        l.buttons[1].right() + 2.0,
        "Previous next to it"
    );
    assert_eq!(
        l.order.x,
        l2.order.x - (BTN + 2.0),
        "the order field one button nearer"
    );
}

#[test]
fn one_play_pause_plays_when_stopped_or_paused_and_pauses_while_playing() {
    let mut a = tools_app(1100, Transport::Toggle, SeekBar::Row);
    let toggle = a.geom().buttons[1];
    click(&mut a, toggle);
    assert_eq!(
        actions(&mut a),
        [format!("Pb({})", host::PB_PLAY)],
        "stopped"
    );
    fake::play(10.0, 200.0, false);
    a.refresh();
    click(&mut a, toggle);
    assert_eq!(
        actions(&mut a),
        [format!("Pb({})", host::PB_PAUSE)],
        "playing"
    );
    fake::play(10.0, 200.0, true);
    a.refresh();
    click(&mut a, toggle);
    assert_eq!(
        actions(&mut a),
        [format!("Pb({})", host::PB_PLAY)],
        "paused: resumes"
    );
}

#[test]
fn one_play_pause_shows_what_a_press_does() {
    let mut a = tools_app(1100, Transport::Toggle, SeekBar::Row);
    let b = a.geom().buttons[1];
    a.mouse_move(0, 600, false);
    a.paint();
    let bar = a.skin.pal.bar;
    // Play's triangle covers the middle; Pause's two bars leave it empty.
    assert_ne!(px(&a, b.cx(), b.cy()), bar, "a triangle while stopped");
    fake::play(10.0, 200.0, false);
    a.refresh();
    a.paint();
    assert_eq!(px(&a, b.cx(), b.cy()), bar, "two bars while playing");
    assert_ne!(px(&a, b.cx() - 4.0, b.cy()), bar, "the left bar");
    // Not lit in the accent while playing, as the separate Play is.
    assert_ne!(px(&a, b.cx() - 4.0, b.cy()), a.skin.pal.accent);
}

#[test]
fn in_the_toolbar_the_seek_bar_sits_between_the_transport_and_the_order_field() {
    let a = tools_app(1100, Transport::Toggle, SeekBar::Toolbar);
    let l = a.geom();
    assert_eq!(l.bars_end, l.tool.bottom(), "no seek row");
    assert_eq!(l.main.y, l.tool.bottom());
    assert_eq!(
        l.time_l.x,
        l.buttons[5].right() + 2.0 + 12.0,
        "12 px after the transport"
    );
    assert_eq!(l.seek.x, l.time_l.right() + 8.0);
    assert_eq!(
        l.time_r.right() + 28.0,
        l.order.x,
        "its 14 px and the order field's 14 px before it"
    );
    // The block and the spacer before the menu button share what is left (both `flex: 1`).
    let block = l.time_r.right() - l.time_l.x;
    let spacer = l.menu.x - 8.0 - l.volume_text.right();
    assert!((block - spacer).abs() < 0.01, "{block} and {spacer}");
    assert!(l.seek.cy() == l.tool.cy() && l.seek.w > 100.0);
    assert_eq!(a.hit(l.seek.cx(), l.seek.cy()), Hit::Seek);
    assert_eq!(a.hit(l.order.cx(), l.order.cy()), Hit::Order);
}

#[test]
fn a_narrow_toolbar_drops_the_volume_text_then_the_volume_then_the_order_field() {
    // The menu bar and the seek bar both in the toolbar at the smallest window.
    fake::reset();
    fake::fake_main_menus();
    let mut a = App::new(1.0, MIN_W as u32, 700);
    a.look.menubar = MenuBar::Toolbar;
    a.look.seek = SeekBar::Toolbar;
    a.apply_look();
    a.paint();
    let l = a.geom();
    let limit = l.menu.x - 8.0;
    for r in [l.order, l.volume, l.volume_text, l.seek, l.time_l, l.time_r] {
        assert!(
            r.w == 0.0 || r.right() <= limit,
            "{r:?} stops before the menu"
        );
    }
    assert_eq!(l.volume_text.w, 0.0, "the volume's text goes first");
    assert!(l.seek.w > 0.0, "the seek bar stays");
    // Dropped is not there: nothing after the seek bar is hit or drawn, up to the menu button.
    a.mouse_move(0, 600, false);
    a.paint();
    let bar = a.skin.pal.bar;
    let mut x = l.seek.right().max(l.time_r.right()) + 1.0;
    while x < limit {
        assert_eq!(a.hit(x, l.menu.cy()), Hit::None, "a hit at {x}");
        for y in [l.menu.y + 2.0, l.menu.cy(), l.menu.bottom() - 2.0] {
            assert_eq!(px(&a, x, y), bar, "drawn at {x},{y}");
        }
        x += 1.0;
    }
    // On its own row the seek bar leaves the toolbar its fields; too narrow, they go the same way.
    a.look.seek = SeekBar::Row;
    a.apply_look();
    a.paint();
    let l = a.geom();
    for r in [l.order, l.volume, l.volume_text] {
        assert!(
            r.w == 0.0 || r.right() <= l.menu.x - 8.0,
            "{r:?} stops before the menu"
        );
    }
}

#[test]
fn a_wide_window_keeps_every_field_whatever_the_choices() {
    for seek in [SeekBar::Row, SeekBar::Toolbar, SeekBar::NowPlaying] {
        let a = tools_app(1100, Transport::Toggle, seek);
        let l = a.geom();
        assert!(
            l.order.w > 0.0 && l.volume.w > 0.0 && l.volume_text.w > 0.0,
            "{seek:?}"
        );
    }
}

#[test]
fn the_now_playing_strip_comes_before_the_times_and_reads_title_and_artist() {
    let mut a = tools_app(1100, Transport::Toggle, SeekBar::NowPlaying);
    let l = a.geom();
    assert_eq!(
        (l.np.x, l.np.w),
        (14.0, 250.0),
        "the prototype's 250 px strip"
    );
    assert_eq!(l.time_l.x, l.np.right() + 6.0);
    assert_eq!(l.np.y, l.tool.bottom(), "on the seek bar's row");
    fake::play(10.0, 200.0, false);
    fake::with(|h| h.title_text = "Song number 2\tNadia Reid".into());
    a.refresh();
    assert_eq!(a.np, ("Song number 2".into(), "Nadia Reid".into()));
    // Another place reads nothing for it.
    a.look.seek = SeekBar::Row;
    a.apply_look();
    a.refresh();
    assert_eq!(a.np, (String::new(), String::new()));
    assert_eq!(a.geom().np.w, 0.0);
}

#[test]
fn the_strips_text_is_split_at_its_first_tab() {
    assert_eq!(split_np("A\tB\tC"), ("A".into(), "B\tC".into()));
    assert_eq!(split_np("Only"), ("Only".into(), String::new()));
    assert_eq!(split_np(""), (String::new(), String::new()));
}

#[test]
fn a_narrow_window_keeps_half_the_row_for_the_seek_bar_beside_the_strip() {
    // At the window's smallest the strip keeps its 250 px.
    let a = tools_app(MIN_W as u32, Transport::Toggle, SeekBar::NowPlaying);
    assert_eq!(a.geom().np.w, 250.0);
    assert!(a.geom().seek.w >= 150.0, "{:?}", a.geom().seek);
    // Narrower (a layout asked for below the window's minimum), it gives way to the bar.
    let tools = Tools {
        toggle: true,
        seek: SeekBar::NowPlaying,
        items: ToolList::DEFAULT,
    };
    let l = layout_with(500.0, 700.0, menubar::Space::NONE, tools, 0.0);
    assert!(l.np.w < 250.0 && l.np.w > 0.0, "{:?}", l.np);
    assert!(l.np.right() <= 250.0, "no more than half the row");
}

#[test]
fn with_the_seek_bar_in_the_toolbar_the_bars_end_with_the_toolbar() {
    let mut a = tools_app(1100, Transport::Toggle, SeekBar::Toolbar);
    a.look.depth = crate::theme::Depth::Tones;
    a.apply_look();
    a.mouse_move(0, 600, false);
    a.paint();
    // Left of every control: the bars' colour down to their hairline at the toolbar's bottom.
    let tool = a.geom().tool;
    assert_eq!(
        px(&a, 3.0, tool.y + 40.0),
        a.skin.pal.bar,
        "the toolbar to its bottom"
    );
    assert_eq!(
        px(&a, 3.0, tool.bottom() - 0.5),
        a.skin.pal.line,
        "the hairline"
    );
}

fn apart(a: Rect, b: Rect) -> bool {
    a.w == 0.0
        || b.w == 0.0
        || a.right() <= b.x + 0.01
        || b.right() <= a.x + 0.01
        || a.bottom() <= b.y + 0.01
        || b.bottom() <= a.y + 0.01
}

#[test]
fn every_choice_at_every_width_fits_before_the_menu_button_and_nothing_overlaps() {
    let bars = [
        menubar::Space::NONE,
        menubar::Space {
            row: 28.0,
            inline: 0.0,
        },
        menubar::Space {
            row: 0.0,
            inline: 340.0,
        },
        // Longer than any real one: titles that would push the transport past the menu button.
        menubar::Space {
            row: 0.0,
            inline: 600.0,
        },
    ];
    // The default, and lists of the owner's own (D-045): empty, one item, fields first, fields
    // between buttons, the seek block with buttons after it, every item from the volume.
    use crate::theme::ToolItem::*;
    let lists = [
        ToolList::DEFAULT,
        ToolList::new([]),
        ToolList::new([Order]),
        ToolList::new([Volume]),
        ToolList::new([Pause]),
        ToolList::new([Order, Volume]),
        ToolList::new([Volume, Order]),
        ToolList::new([Order, Volume, Stop, Play, Pause, Next]),
        ToolList::new([Stop, Order, Play, Volume, Next, Random]),
        ToolList::new([Play, Pause, Order, Previous, Next, Volume, Random]),
        ToolList::new([Volume, Random, Next, Previous, Pause, Play, Stop, Order]),
    ];
    for items in lists {
        for bar in bars {
            for toggle in [false, true] {
                for seek in [SeekBar::Row, SeekBar::Toolbar, SeekBar::NowPlaying] {
                    for w in [660.0, 700.0, 729.9, 730.0, 799.9, 800.0, 1100.0, 1920.0] {
                        let l = layout_with(
                            w,
                            700.0,
                            bar,
                            Tools {
                                toggle,
                                seek,
                                items,
                            },
                            0.0,
                        );
                        let at = format!("{items:?} {bar:?} toggle {toggle} {seek:?} at {w}");
                        let limit = l.menu.x - 8.0;
                        let mut parts: Vec<Rect> = l.buttons.to_vec();
                        parts.extend([l.order, l.volume, l.volume_text]);
                        if seek == SeekBar::Toolbar {
                            parts.extend([l.time_l, l.seek, l.time_r]);
                        }
                        for (i, r) in parts.iter().enumerate() {
                            assert!(r.w >= 0.0 && r.h >= 0.0, "{r:?} {at}");
                            assert!(r.w == 0.0 || r.right() <= limit + 0.01, "{r:?} past ≡ {at}");
                            assert!(
                                r.w == 0.0 || r.x >= bar.inline,
                                "{r:?} under the titles {at}"
                            );
                            for o in &parts[i + 1..] {
                                assert!(apart(*r, *o), "{r:?} overlaps {o:?} {at}");
                            }
                        }
                        if seek != SeekBar::Toolbar {
                            for r in [l.np, l.time_l, l.seek, l.time_r] {
                                assert!(r.w >= 0.0 && r.right() <= w, "{r:?} {at}");
                            }
                            assert!(apart(l.np, l.time_l) && apart(l.time_l, l.seek), "{at}");
                            assert!(apart(l.seek, l.time_r), "{at}");
                        }
                        assert_eq!(l.main.y, l.bars_end, "{at}");
                    }
                }
            }
        }
    }
}

#[test]
fn the_strip_keeps_the_covers_place_while_there_is_no_cover() {
    let mut a = tools_app(1100, Transport::Toggle, SeekBar::NowPlaying);
    fake::play(10.0, 200.0, false);
    fake::with(|h| h.title_text = "Song number 2\tNadia Reid".into());
    a.refresh();
    a.mouse_move(0, 600, false);
    a.paint();
    let np = a.geom().np;
    let bar = a.skin.pal.bar;
    for x in np.x as i32..(np.x + 28.0) as i32 {
        for y in np.y as i32..np.bottom() as i32 {
            assert_eq!(px(&a, x as f32, y as f32), bar, "drawn at {x},{y}");
        }
    }
    let text = (np.x as i32 + 28..np.x as i32 + 80)
        .any(|x| (np.y as i32..np.bottom() as i32).any(|y| px(&a, x as f32, y as f32) != bar));
    assert!(text, "the title after the cover's place");
}

#[test]
fn the_strips_text_is_read_on_events_and_not_on_the_seekbars_tick() {
    let mut a = tools_app(1100, Transport::Toggle, SeekBar::NowPlaying);
    fake::play(10.0, 200.0, false);
    fake::with(|h| h.title_text = "One\tA".into());
    a.refresh();
    assert_eq!(a.np.0, "One");
    fake::with(|h| h.title_text = "Two\tB".into());
    a.tick();
    assert_eq!(a.np.0, "One", "a tick reads no title");
    a.event(host::EV_TIME, 11.0);
    assert_eq!(a.np.0, "One", "nor does the time's event");
    a.event(host::EV_PLAYLIST, host::EV_PLAYLIST_INFO);
    assert_eq!(a.np.0, "Two", "an event does");
}

#[test]
fn choosing_the_strip_reads_its_text_at_once_and_leaving_it_drops_it() {
    let mut a = tools_app(1100, Transport::Toggle, SeekBar::Row);
    fake::play(10.0, 200.0, true);
    fake::with(|h| h.title_text = "Paused song\tSomeone".into());
    a.refresh();
    assert_eq!(a.np, (String::new(), String::new()));
    // Paused, so no tick comes: the look's change alone reads it.
    a.look.seek = SeekBar::NowPlaying;
    a.apply_look();
    assert_eq!(a.np, ("Paused song".into(), "Someone".into()));
    a.look.seek = SeekBar::Toolbar;
    a.apply_look();
    assert_eq!(a.np, (String::new(), String::new()));
}

#[test]
fn a_transport_pushed_past_the_menu_button_loses_its_last_buttons() {
    let bar = menubar::Space {
        row: 0.0,
        inline: 500.0,
    };
    let l = layout_with(MIN_W, 700.0, bar, Tools::CLASSIC, 0.0);
    let limit = l.menu.x - 8.0;
    assert!(l.buttons[0].w > 0.0, "Stop stays");
    assert_eq!(l.buttons[5].w, 0.0, "Random goes");
    assert!(l.buttons.iter().all(|b| b.w == 0.0 || b.right() <= limit));
}
