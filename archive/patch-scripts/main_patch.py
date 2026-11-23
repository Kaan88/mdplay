"""One-off edit of src/main.rs for the second feature batch."""
import sys
p = sys.argv[1]
s = open(p, encoding="utf8").read()
def rep(old, new):
    global s
    if old not in s: sys.exit("missing: " + old[:70])
    s = s.replace(old, new, 1)

rep("""        Row {
            mark: if playing { if p.paused { "❚❚".into() } else { "▶".into() } } else { SharedString::new() },""",
"""        let q = p.queue_marks(i);
        let qtext = if q.is_empty() { String::new() } else { format!("[{}]", q.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",")) };
        Row {
            mark: if playing { if p.paused { "❚❚".into() } else { "▶".into() } } else { qtext.into() },""")
rep("""    let same_len = ui.get_rows().row_count() == rows.len();
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
    if !same_len { ui.set_list_scroll(ui.get_list_scroll().min(0.0)); }""",
"""    // Update the existing rows in place: replacing the model recreates every row, which swallows
    // the second click of a double-click.
    let model = ui.get_rows();
    match model.as_any().downcast_ref::<VecModel<Row>>() {
        Some(vm) if vm.row_count() == rows.len() => {
            for (k, r) in rows.into_iter().enumerate() { if vm.row_data(k).as_ref() != Some(&r) { vm.set_row_data(k, r); } }
        }
        Some(vm) => vm.set_vec(rows),
        None => ui.set_rows(ModelRc::new(VecModel::from(rows))),
    }""")
rep("""    if ui.get_search_text().as_str() != p.filter { ui.set_search_text(p.filter.clone().into()); }
    sync_status(ui, p);
}""", """    if ui.get_search_text().as_str() != p.filter { ui.set_search_text(p.filter.clone().into()); }
    ui.set_rg_mode(p.rg_mode as i32);
    ui.set_queue_len(p.queue.len() as i32);
    sync_panel(ui, p);
    sync_status(ui, p);
}

thread_local! {
    static COVER_FOR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Side panel: cover picture and details of the playing (else focused) track.
fn sync_panel(ui: &AppWindow, p: &Player) {
    let t = p.panel_track().cloned();
    let path = t.as_ref().map(|t| t.path.clone());
    let album_key = path.as_ref().map(|p| p.parent().map(|d| d.to_path_buf()).unwrap_or_default());
    let changed = COVER_FOR.with(|c| {
        let mut c = c.borrow_mut();
        if *c != path { *c = path.clone(); true } else { false }
    });
    if changed {
        let img = path.as_ref().and_then(|p| crate::core::cover_bytes(p)).and_then(|b| image::load_from_memory(&b).ok()).map(|im| {
            let im = im.thumbnail(600, 600).to_rgba8();
            let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(im.as_raw(), im.width(), im.height());
            slint::Image::from_rgba8(buf)
        });
        ui.set_has_cover(img.is_some());
        ui.set_cover(img.unwrap_or_default());
    }
    let _ = album_key;
    match t {
        Some(t) => {
            ui.set_panel_title(t.title.clone().into());
            ui.set_panel_artist(if t.album.is_empty() { t.artist.clone().into() } else { format!("{}\n{}", t.artist, t.album).into() });
            let mut info = Vec::new();
            if !t.year.is_empty() { info.push(t.year.clone()); }
            if !t.genre.is_empty() { info.push(t.genre.clone()); }
            if let Some(s) = t.secs { info.push(fmt_time(s)); }
            let (c, _) = p.play_count(&t.path);
            if c > 0 { info.push(format!("played {} time{}", c, if c == 1 { "" } else { "s" })); }
            ui.set_panel_info(info.join(" · ").into());
        }
        None => {
            ui.set_panel_title("Nothing playing".into());
            ui.set_panel_artist(SharedString::new());
            ui.set_panel_info(SharedString::new());
        }
    }
}

fn open_props(ui: &AppWindow, p: &Player) {
    let (Some(t), Some(info)) = (p.focused_track(), p.properties_text()) else { return };
    ui.set_tag_artist(t.artist.clone().into());
    ui.set_tag_title(t.title.clone().into());
    ui.set_tag_album(t.album.clone().into());
    ui.set_tag_track(t.trackno.map(|n| n.to_string()).unwrap_or_default().into());
    ui.set_tag_genre(t.genre.clone().into());
    ui.set_tag_year(t.year.clone().into());
    ui.set_tag_error(SharedString::new());
    ui.set_props_text(info.into());
    ui.set_show_props(true);
}""")
rep("""            "props" => { if let Some(t) = p.properties_text() { ui.set_props_text(t.into()); ui.set_show_props(true); } }""",
"""            "props" => open_props(ui, &p),
            "undo" => p.undo(),
            "redo" => p.redo(),
            "cut" => p.cut(),
            "copy" => p.copy(),
            "paste" => p.paste(),
            "move-up" => { p.move_selected(-1); reveal = true; }
            "move-down" => { p.move_selected(1); reveal = true; }
            "dup-pl" => p.duplicate_playlist(),
            "enqueue" => p.enqueue_selected(),
            "dequeue" => p.dequeue_selected(),
            "clear-queue" => p.queue.clear(),
            "rg-0" => p.set_rg_mode(0),
            "rg-1" => p.set_rg_mode(1),
            "rg-2" => p.set_rg_mode(2),
            "panel" => ui.set_show_panel(!ui.get_show_panel()),""")
rep("""    if reveal && p.cursor_follows { reveal_focus(ui, &p); }
}""", """    if reveal { reveal_focus(ui, &p); }
}""")
rep("""        "up" | "down" => {""", """        "up" if alt => "move-up",
        "down" if alt => "move-down",
        "up" | "down" => {""")
rep("""        k if ctrl && k.eq_ignore_ascii_case("a") => "select-all",""", """        k if ctrl && k.eq_ignore_ascii_case("a") => "select-all",
        k if ctrl && k.eq_ignore_ascii_case("z") => "undo",
        k if ctrl && k.eq_ignore_ascii_case("y") => "redo",
        k if ctrl && k.eq_ignore_ascii_case("x") => "cut",
        k if ctrl && k.eq_ignore_ascii_case("c") => "copy",
        k if ctrl && k.eq_ignore_ascii_case("v") => "paste",
        k if !ctrl && !alt && k.eq_ignore_ascii_case("q") => "enqueue",""")
rep("""    hook!(on_rename, |ui, p, name: SharedString| {""", """    hook!(on_save_tags, |ui, p| {
        let e = crate::core::TagEdit {
            artist: ui.get_tag_artist().into(), title: ui.get_tag_title().into(), album: ui.get_tag_album().into(),
            trackno: ui.get_tag_track().into(), genre: ui.get_tag_genre().into(), year: ui.get_tag_year().into(),
        };
        let r = p.borrow_mut().save_tags(&e);
        match r {
            Ok(()) => { ui.set_show_props(false); sync(&ui, &p.borrow()); }
            Err(msg) => ui.set_tag_error(format!("Could not save: {}", msg).into()),
        }
    });
    hook!(on_rename, |ui, p, name: SharedString| {""")
rep("""    let sp: Shared = Rc::new(RefCell::new(Player::new()));""", """    let sp: Shared = Rc::new(RefCell::new(Player::new()));
    // Resume what was playing last time (not during a screenshot check).
    sp.borrow_mut().load_session(shot.is_none());""")
rep("""    ui.run().expect("run");
    sp.borrow_mut().stop();""", """    ui.run().expect("run");
    if !is_shot { sp.borrow().save_session(); }
    sp.borrow_mut().stop();""")
rep("""    let shot_timer = slint::Timer::default();""", """    let is_shot = shot.is_some();
    let shot_timer = slint::Timer::default();""")
open(p, "w", encoding="utf8").write(s)
print("ok")
