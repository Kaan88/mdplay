#![windows_subsystem = "windows"]

mod core;
mod dsp;
mod opusfile;
mod tools;

use crate::core::{fmt_time, Player};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

slint::include_modules!();

type Shared = Rc<RefCell<Player>>;

const ROW_H: f32 = 20.0;

/// Push the whole player state into the window.
fn sync(ui: &AppWindow, p: &Player) {
    sync_groups(ui, p);
    let tabs: Vec<Tab> = p.lists.iter().enumerate().map(|(i, l)| {
        let secs: f64 = l.tracks.iter().filter_map(|t| t.secs).map(|s| s as f64).sum();
        Tab {
            name: l.name.clone().into(), active: i == p.active,
            items: l.tracks.len().to_string().into(),
            duration: fmt_time(secs as _).into(),
            size: playlist_size(l),
        }
    }).collect();
    let tm = ui.get_tabs();
    match tm.as_any().downcast_ref::<VecModel<Tab>>() {
        Some(vm) => { if (0..vm.row_count()).map(|k| vm.row_data(k).unwrap()).collect::<Vec<_>>() != tabs { vm.set_vec(tabs); } }
        None => ui.set_tabs(ModelRc::new(VecModel::from(tabs))),
    }
    ui.set_tab_names(ModelRc::new(VecModel::from(p.lists.iter().map(|l| SharedString::from(l.name.as_str())).collect::<Vec<_>>())));
    ui.set_active_tab(p.active as i32);
    ui.set_group(p.group);
    ui.set_playlist_name(p.lists[p.active].name.clone().into());
    ui.set_order(p.order as i32);
    ui.set_stop_after(p.stop_after);
    ui.set_follow_cursor(p.follow_cursor);
    ui.set_cursor_follows(p.cursor_follows);
    ui.set_muted(p.muted);
    ui.set_volume(p.volume);
    ui.set_volume_text(p.volume_text().into());
    if ui.get_search_text().as_str() != p.filter { ui.set_search_text(p.filter.clone().into()); }
    ui.set_rg_mode(p.rg_mode as i32);
    ui.set_queue_len(p.queue.len() as i32);
    ui.set_dark(p.dark);
    ui.set_show_panel(p.show_panel);
    ui.set_show_genre(p.show_genre);
    ui.set_show_date(p.show_date);
    ui.set_show_plays(p.show_plays);
    ui.set_resume(p.resume);
    ui.set_rg_preamp(p.rg_preamp);
    ui.set_norg_preamp(p.norg_preamp);
    ui.set_rename_pattern(p.rename_pattern.clone().into());
    ui.set_folders(ModelRc::new(VecModel::from(p.folders.iter().map(|f| SharedString::from(f.display().to_string())).collect::<Vec<_>>())));
    ui.set_window_title(match p.playing() {
        Some(t) => format!("{} - {}  [Tunebox]", t.artist, t.title).into(),
        None => "Tunebox".into(),
    });
    sync_panel(ui, p);
    sync_status(ui, p);
}

fn sync_eq(ui: &AppWindow, p: &Player) {
    ui.set_eq_on(p.dsp.enabled.load(std::sync::atomic::Ordering::Relaxed));
    ui.set_eq_preamp(p.dsp.preamp());
    ui.set_eq_values(ModelRc::new(VecModel::from(p.dsp.gains().to_vec())));
}

thread_local! {
    static EXPANDED: RefCell<std::collections::BTreeSet<String>> = RefCell::default();
    static LIB_ROWS: RefCell<Vec<LibRow>> = RefCell::default();
    static TASK_BUSY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static INPUT_FOR: RefCell<&'static str> = const { RefCell::new("") };
}

/// Album list: artists, with the albums of expanded artists below them.
fn sync_library(ui: &AppWindow, p: &Player) {
    let filter = ui.get_lib_filter().to_string();
    let tree = tools::album_tree(&p.library, filter.trim());
    let mut rows = Vec::new();
    EXPANDED.with(|e| {
        let e = e.borrow();
        for n in &tree {
            let open = e.contains(&n.artist.to_lowercase()) || !filter.trim().is_empty();
            rows.push(LibRow { label: n.artist.clone().into(), depth: 0, expanded: open, count: n.albums.len().to_string().into(), artist: n.artist.clone().into(), album: SharedString::new() });
            if open {
                for a in &n.albums {
                    rows.push(LibRow { label: a.clone().into(), depth: 1, expanded: false, count: SharedString::new(), artist: n.artist.clone().into(), album: a.clone().into() });
                }
            }
        }
    });
    LIB_ROWS.with(|r| *r.borrow_mut() = rows.clone());
    ui.set_lib_rows(ModelRc::new(VecModel::from(rows)));
    if !TASK_BUSY.with(|b| b.get()) {
        ui.set_lib_status(if p.folders.is_empty() { "No music folders yet: add one to build the library.".into() } else { format!("{} tracks in {} folder(s)", p.library.len(), p.folders.len()).into() });
    }
}

/// Run a slow job on another thread; progress and the result come back to the window thread.
fn background<R: Send + 'static>(ui: &AppWindow, sp: &Shared, label: &'static str,
    job: impl FnOnce(&dyn Fn(usize, usize)) -> R + Send + 'static,
    done: impl FnOnce(&AppWindow, &Shared, R) + 'static) {
    if TASK_BUSY.with(|b| b.replace(true)) {
        sp.borrow_mut().message = Some("Another task is still running.".into());
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel::<R>();
    let w2 = ui.as_weak();
    std::thread::spawn(move || {
        let report = move |i: usize, n: usize| {
            let msg = format!("{}: {} of {}", label, i + 1, n);
            let _ = w2.upgrade_in_event_loop(move |ui| { ui.set_status(msg.clone().into()); ui.set_lib_status(msg.into()); });
        };
        let r = job(&report);
        let _ = tx.send(r);
    });
    // Poll for the result on the window thread (the Player isn't Send).
    let sp = sp.clone();
    let w = ui.as_weak();
    let done = RefCell::new(Some(done));
    let t = Rc::new(slint::Timer::default());
    let t2 = Rc::downgrade(&t);
    t.start(slint::TimerMode::Repeated, Duration::from_millis(200), move || {
        if let Ok(r) = rx.try_recv() {
            TASK_BUSY.with(|b| b.set(false));
            if let (Some(ui), Some(f)) = (w.upgrade(), done.borrow_mut().take()) { f(&ui, &sp, r); }
            if let Some(t) = t2.upgrade() { t.stop(); }
        }
    });
    std::mem::forget(t);
}

/// Total file size of a playlist, cached by its paths.
fn playlist_size(l: &crate::core::Playlist) -> SharedString {
    thread_local! { static SIZES: RefCell<std::collections::HashMap<PathBuf, u64>> = RefCell::default(); }
    SIZES.with(|c| {
        let mut c = c.borrow_mut();
        let mut total = 0u64;
        for t in &l.tracks {
            total += *c.entry(t.path.clone()).or_insert_with(|| std::fs::metadata(&t.path).map(|m| m.len()).unwrap_or(0));
        }
        let mb = total as f64 / 1_048_576.0;
        if mb >= 1024.0 { format!("{:.2} GB", mb / 1024.0) } else if mb >= 10.0 { format!("{:.0} MB", mb) } else if total > 0 { format!("{:.1} MB", mb) } else { "0 B".into() }
    }).into()
}

thread_local! {
    /// Album covers by the first file of the album (None: has no picture).
    static GROUP_COVERS: RefCell<std::collections::HashMap<PathBuf, Option<slint::Image>>> = RefCell::default();
    /// Group models kept between syncs so rows update in place (double-click needs stable rows).
    static GROUP_MODELS: RefCell<Vec<(String, PathBuf, Rc<VecModel<TrackRow>>)>> = RefCell::default();
    /// Rows above each group start (for scrolling to the focused row): (first view row, track count, has header).
    static GROUP_LAYOUT: RefCell<Vec<(usize, usize, bool)>> = RefCell::default();
}

fn load_cover(path: &PathBuf, size: u32) -> Option<slint::Image> {
    crate::core::cover_bytes(path).and_then(|b| image::load_from_memory(&b).ok()).map(|im| {
        let im = im.thumbnail(size, size).to_rgba8();
        let buf = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::clone_from_slice(im.as_raw(), im.width(), im.height());
        slint::Image::from_rgba8(buf)
    })
}

/// Build the playlist as album groups: "Artist - [year] Album" headers with the album's cover.
fn sync_groups(ui: &AppWindow, p: &Player) {
    let tracks = p.tracks();
    let mut groups: Vec<(String, PathBuf, Vec<TrackRow>)> = Vec::new();
    let mut last_key: Option<String> = None;
    for (row, &i) in p.view.iter().enumerate() {
        let t = &tracks[i];
        let playing = p.play_list == p.active && p.current == Some(i);
        let q = p.queue_marks(i);
        let qtext = if q.is_empty() { String::new() } else { format!("[{}]", q.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(",")) };
        let r = TrackRow {
            index: row as i32,
            mark: if playing { if p.paused { "❚❚".into() } else { "▶".into() } } else { qtext.into() },
            artist: if p.group || t.album.is_empty() { t.artist.clone().into() } else { format!("{} - {}", t.artist, t.album).into() },
            num: t.trackno.map(|n| format!("{:02}", n)).unwrap_or_default().into(),
            title: t.title.clone().into(),
            dur: t.secs.map(fmt_time).unwrap_or_else(|| "?".into()).into(),
            genre: t.genre.clone().into(),
            date: t.year.clone().into(),
            plays: { let c = p.play_count(&t.path).0; if c > 0 { c.to_string().into() } else { SharedString::new() } },
            rg: if t.rg_track.is_some() || t.rg_album.is_some() { "✓".into() } else { SharedString::new() },
            selected: p.selected.contains(&i),
            focused: p.focus == Some(i),
            playing,
        };
        let key = if p.group {
            let artist = if t.artist.is_empty() { "?" } else { t.artist.as_str() };
            let album = if t.album.is_empty() { "?" } else { t.album.as_str() };
            if t.year.is_empty() { format!("{} - {}", artist, album) } else { format!("{} - [{}] {}", artist, t.year, album) }
        } else { String::new() };
        if last_key.as_ref() != Some(&key) || groups.is_empty() {
            groups.push((key.clone(), t.path.clone(), Vec::new()));
            last_key = Some(key);
        }
        groups.last_mut().unwrap().2.push(r);
    }
    GROUP_LAYOUT.with(|l| {
        let mut start = 0;
        *l.borrow_mut() = groups.iter().map(|g| { let e = (start, g.2.len(), !g.0.is_empty()); start += g.2.len(); e }).collect();
    });
    let model = ui.get_groups();
    let outer = match model.as_any().downcast_ref::<VecModel<Group>>() {
        Some(_) => model.clone(),
        None => { let m = ModelRc::new(VecModel::<Group>::default()); ui.set_groups(m.clone()); m }
    };
    let vm = outer.as_any().downcast_ref::<VecModel<Group>>().unwrap();
    GROUP_MODELS.with(|gm| {
        let mut gm = gm.borrow_mut();
        let same = gm.len() == groups.len() && gm.iter().zip(&groups).all(|(a, b)| a.0 == b.0 && a.1 == b.1 && a.2.row_count() == b.2.len());
        if same {
            for (old, new) in gm.iter().zip(groups) {
                for (k, r) in new.2.into_iter().enumerate() { if old.2.row_data(k).as_ref() != Some(&r) { old.2.set_row_data(k, r); } }
            }
            return;
        }
        let mut list = Vec::new();
        *gm = groups.into_iter().map(|(title, first, rows)| {
            let m = Rc::new(VecModel::from(rows));
            let cover = if p.group { GROUP_COVERS.with(|c| c.borrow().get(&first).cloned().flatten()) } else { None };
            list.push(Group { title: title.clone().into(), has_cover: cover.is_some(), cover: cover.unwrap_or_default(), tracks: ModelRc::from(m.clone()) });
            (title, first, m)
        }).collect();
        vm.set_vec(list);
    });
}

/// Load a few missing album covers per call (called from the ticker so the window stays responsive).
fn fill_covers(ui: &AppWindow, p: &Player) {
    if !p.group { return; }
    let mut budget = 6;
    GROUP_MODELS.with(|gm| {
        let gm = gm.borrow();
        let groups = ui.get_groups();
        for (k, (_, first, _)) in gm.iter().enumerate() {
            if budget == 0 { break; }
            let known = GROUP_COVERS.with(|c| c.borrow().contains_key(first));
            if known { continue; }
            budget -= 1;
            let img = load_cover(first, 300);
            GROUP_COVERS.with(|c| c.borrow_mut().insert(first.clone(), img.clone()));
            if let (Some(img), Some(mut g)) = (img, groups.row_data(k)) {
                g.cover = img;
                g.has_cover = true;
                groups.set_row_data(k, g);
            }
        }
    });
}

thread_local! {
    static COVER_FOR: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
}

/// Side panel: cover picture and details of the playing (else focused) track.
fn sync_panel(ui: &AppWindow, p: &Player) {
    let t = p.panel_track().cloned();
    let path = t.as_ref().map(|t| t.path.clone());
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
    if changed {
        let mut rate = String::from("-");
        let mut br = String::from("-");
        let mut fmt = String::from("-");
        if let Some(t) = &t {
            let ext = t.path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default();
            fmt = ext;
            if let Ok(tf) = lofty::read_from_path(&t.path) {
                use lofty::prelude::*;
                let pr = tf.properties();
                if let Some(r) = pr.sample_rate() { rate = format!("{} Hz", r); }
                if let Some(b) = pr.bit_depth() { rate = format!("{} / {} bit", rate, b); }
                if let Some(b) = pr.audio_bitrate() { br = format!("{} kbps", b); }
                if let Some(c) = pr.channels() { fmt = format!("{} / {}", fmt, match c { 1 => "mono".to_string(), 2 => "stereo".to_string(), n => format!("{} ch", n) }); }
            }
        }
        ui.set_info_rate(rate.into());
        ui.set_info_bitrate(br.into());
        ui.set_info_format(fmt.into());
    }
    ui.set_side_props(p.properties_text().unwrap_or_else(|| "Select a track to see its properties.".into()).into());
    match t {
        Some(t) => {
            ui.set_panel_artist_caps(t.artist.to_uppercase().into());
            ui.set_panel_album(t.album.clone().into());
            ui.set_panel_length(t.secs.map(fmt_time).unwrap_or_default().into());
            ui.set_info_plays(p.play_count(&t.path).0.to_string().into());
            ui.set_info_rg(match t.rg_track.or(t.rg_album) { Some((g, _)) => format!("{:+.2} dB", g), None => "-".into() }.into());
            ui.set_info_source("Local file".into());
            ui.set_panel_title(t.title.clone().into());
            ui.set_panel_artist(if t.album.is_empty() { t.artist.clone().into() } else { format!("{}
{}", t.artist, t.album).into() });
            let mut info = Vec::new();
            if !t.year.is_empty() { info.push(t.year.clone()); }
            if !t.genre.is_empty() { info.push(t.genre.clone()); }
            if let Some(s) = t.secs { info.push(fmt_time(s)); }
            let (c, _) = p.play_count(&t.path);
            if c > 0 { info.push(format!("played {} time{}", c, if c == 1 { "" } else { "s" })); }
            info.retain(|x| !x.contains(':') || x.len() > 6);
            ui.set_panel_info(t.path.display().to_string().into());
            let _ = info;
        }
        None => {
            ui.set_panel_title("Nothing playing".into());
            for f in [AppWindow::set_panel_artist_caps, AppWindow::set_panel_album, AppWindow::set_panel_length, AppWindow::set_info_plays, AppWindow::set_info_rg, AppWindow::set_info_source] { f(ui, SharedString::new()); }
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
}

fn sync_status(ui: &AppWindow, p: &Player) {
    ui.set_status(p.status_text().into());
    ui.set_time_text(p.time_text().into());
    ui.set_position(p.fraction());
    ui.set_playing(p.current.is_some());
    ui.set_paused(p.paused);
}

/// Scroll the list so the focused row is visible.
fn reveal_focus(ui: &AppWindow, p: &Player) {
    let Some(row) = p.focus_row() else { return };
    let rh = ROW_H;
    let cover = ui.get_cover_col();
    let mut top = 0.0f32;
    GROUP_LAYOUT.with(|l| {
        for &(start, n, header) in l.borrow().iter() {
            let body = if header { (n as f32 * rh).max(cover) } else { n as f32 * rh };
            let head = if header { 26.0 } else { 0.0 };
            if row < start + n { top += head + (row - start) as f32 * rh; return; }
            top += head + body;
        }
    });
    let view_h = (ui.window().size().height as f32 / ui.window().scale_factor() - 120.0 - if ui.get_show_vis() { 170.0 } else { 0.0 }).max(rh);
    let scroll = -ui.get_list_scroll();
    if top < scroll { ui.set_list_scroll(-top); }
    else if top + rh > scroll + view_h { ui.set_list_scroll(-(top + rh - view_h)); }
}

fn audio_filter(d: rfd::FileDialog) -> rfd::FileDialog {
    d.add_filter("Audio", &["mp3", "flac", "wav", "ogg", "m4a", "aac", "opus"]).add_filter("All files", &["*"])
}

fn on_action(ui: &AppWindow, sp: &Shared, id: &str) {
    let mut reveal = false;
    {
        let mut p = sp.borrow_mut();
        p.message = None;
        match id {
            "add-files" => { if let Some(f) = audio_filter(rfd::FileDialog::new().set_title("Add files")).pick_files() { p.add_paths(f); } }
            "add-folder" => { if let Some(d) = rfd::FileDialog::new().set_title("Add folder").pick_folder() { p.add_paths(vec![d]); } }
            "new-pl" => p.new_playlist(),
            "load-pl" => {
                if let Some(f) = rfd::FileDialog::new().set_title("Load playlist").add_filter("Playlists", &["m3u", "m3u8"]).pick_file() { p.load_m3u(&f); }
            }
            "save-pl" => {
                let name = p.lists[p.active].name.clone();
                if let Some(f) = rfd::FileDialog::new().set_title("Save playlist").set_file_name(format!("{}.m3u8", name)).add_filter("M3U8 playlist", &["m3u8"]).save_file() {
                    if !p.save_m3u(&f) { p.message = Some("Could not write that playlist file.".into()); }
                }
            }
            "rename-pl" => {
                INPUT_FOR.with(|f| *f.borrow_mut() = "rename-pl");
                ui.set_input_title("Rename playlist".into());
                ui.set_input_text(p.lists[p.active].name.clone().into());
                ui.set_input_open(true);
            }
            "rename-files" => {
                if p.selected_list().is_empty() { p.message = Some("Select the tracks to rename first.".into()); }
                else {
                    INPUT_FOR.with(|f| *f.borrow_mut() = "rename-files");
                    ui.set_input_title("New file names (%artist% %album% %title% %tracknumber% %date% %genre%)".into());
                    ui.set_input_text(p.rename_pattern.clone().into());
                    ui.set_input_open(true);
                }
            }
            "move-files" => {
                let sel = p.selected_list();
                if sel.is_empty() { p.message = Some("Select the tracks to move first.".into()); }
                else if let Some(dir) = rfd::FileDialog::new().set_title("Move files to").pick_folder() {
                    let paths: Vec<PathBuf> = sel.iter().map(|t| t.path.clone()).collect();
                    p.release_if_playing(&paths);
                    let (mut ok, mut bad) = (0, 0);
                    for t in &sel { match tools::move_to(&t.path, &dir) { Ok(n) => { p.replace_path(&t.path, &n); ok += 1; } Err(_) => bad += 1 } }
                    p.rebuild_view();
                    p.message = Some(format!("Moved {} file(s){}", ok, if bad > 0 { format!(", {} failed", bad) } else { String::new() }));
                }
            }
            "delete-files" => {
                let sel = p.selected_list();
                if !sel.is_empty() {
                    let go = rfd::MessageDialog::new().set_title("Delete files").set_description(format!("Move {} file(s) to the Recycle Bin?", sel.len()))
                        .set_buttons(rfd::MessageButtons::YesNo).show();
                    if go == rfd::MessageDialogResult::Yes {
                        let paths: Vec<PathBuf> = sel.iter().map(|t| t.path.clone()).collect();
                        p.release_if_playing(&paths);
                        let gone: Vec<PathBuf> = paths.into_iter().filter(|x| trash::delete(x).is_ok()).collect();
                        p.message = Some(format!("Moved {} file(s) to the Recycle Bin", gone.len()));
                        p.forget_paths(&gone);
                    }
                }
            }
            "convert" => {
                let sel = p.selected_list();
                if sel.is_empty() { p.message = Some("Select the tracks to convert first.".into()); }
                else if let Some(dir) = rfd::FileDialog::new().set_title("Convert to WAV: output folder").pick_folder() {
                    drop(p);
                    background(ui, sp, "Converting", move |rep| {
                        let mut ok = 0;
                        for (i, t) in sel.iter().enumerate() { rep(i, sel.len()); if tools::convert_to_wav(t, &dir).is_ok() { ok += 1; } }
                        (ok, sel.len())
                    }, |ui, sp, (ok, n)| { sp.borrow_mut().message = Some(format!("Converted {} of {} file(s) to WAV", ok, n)); sync(ui, &sp.borrow()); });
                    let p = sp.borrow(); sync(ui, &p); return;
                }
            }
            "rg-scan" => {
                let sel = p.selected_list();
                if sel.is_empty() { p.message = Some("Select the tracks to scan first.".into()); }
                else {
                    drop(p);
                    background(ui, sp, "Scanning ReplayGain", move |rep| tools::scan_replaygain(&sel, |i, n| rep(i, n)), |ui, sp, res| {
                        let mut p = sp.borrow_mut();
                        let mut ok = 0;
                        for r in &res { if tools::write_replaygain(r).is_ok() { ok += 1; p.reload_file(&r.path); } }
                        p.message = Some(format!("ReplayGain written to {} of {} file(s)", ok, res.len()));
                        p.apply_gain();
                        drop(p);
                        sync(ui, &sp.borrow());
                    });
                    let p = sp.borrow(); sync(ui, &p); return;
                }
            }
            "lib-add-folder" => {
                if let Some(d) = rfd::FileDialog::new().set_title("Add music folder").pick_folder() {
                    if !p.folders.contains(&d) { p.folders.push(d); }
                    drop(p);
                    on_action(ui, sp, "lib-rescan");
                    return;
                }
            }
            "lib-rescan" => {
                let folders = p.folders.clone();
                let known = p.library.clone();
                drop(p);
                background(ui, sp, "Scanning library", move |rep| tools::scan_library(&folders, &known, |i, n| rep(i, n)), |ui, sp, lib| {
                    tools::save_library(&lib);
                    sp.borrow_mut().library = lib;
                    let p = sp.borrow();
                    sync_library(ui, &p);
                    sync(ui, &p);
                });
                let p = sp.borrow(); sync(ui, &p); sync_library(ui, &p); return;
            }
            "show-panel" => p.show_panel = true,
            "dark" => p.dark = !p.dark,
            "group" => { p.group = !p.group; ui.set_list_scroll(0.0); }
            "vis" => ui.set_show_vis(!ui.get_show_vis()),
            "about" => p.message = Some(format!("Tunebox {}: a lightweight music player.", env!("CARGO_PKG_VERSION"))),
            "col-genre" => p.show_genre = !p.show_genre,
            "col-date" => p.show_date = !p.show_date,
            "col-plays" => p.show_plays = !p.show_plays,
            "eq" => { sync_eq(ui, &p); ui.set_show_eq(true); }
            "close-eq" => ui.set_show_eq(false),
            "prefs" => ui.set_show_prefs(true),
            "close-prefs" => ui.set_show_prefs(false),
            "pause-or-play" => { if p.current.is_some() { p.pause(); } else { p.play(); } }
            "remove-pl" => p.remove_playlist(),
            "clear" => p.clear(),
            "exit" => { let _ = slint::quit_event_loop(); }
            "remove" => p.remove_selected(),
            "crop" => p.crop(),
            "dupes" => p.remove_dupes(),
            "dead" => p.remove_dead(),
            "select-all" => p.select_all(),
            "sort-artist" => p.sort_by(1, false),
            "sort-title" => p.sort_by(3, false),
            "sort-path" => p.sort_by(5, false),
            "randomize" => p.randomize(),
            "props" => open_props(ui, &p),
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
            "panel" => p.show_panel = !p.show_panel,
            "close-props" => ui.set_show_props(false),
            "open-folder" => {
                if let Some(path) = p.focused_path() {
                    let _ = std::process::Command::new("explorer").arg(format!("/select,{}", path.display())).spawn();
                }
            }
            "play" => { p.play(); reveal = true; }
            "play-focused" => { p.play_focused(); reveal = true; }
            "pause" => p.pause(),
            "stop" => p.stop(),
            "next" => { p.next(); reveal = true; }
            "prev" => { p.prev(); reveal = true; }
            "random" => { p.random(); reveal = true; }
            "seek-fwd" => p.seek_by(10.0),
            "seek-back" => p.seek_by(-10.0),
            "stop-after" => p.stop_after = !p.stop_after,
            "follow" => p.follow_cursor = !p.follow_cursor,
            "cursor" => p.cursor_follows = !p.cursor_follows,
            "mute" => p.toggle_mute(),
            _ => {}
        }
    }
    let p = sp.borrow();
    sync(ui, &p);
    if reveal { reveal_focus(ui, &p); }
}

fn on_key(ui: &AppWindow, sp: &Shared, key: &str, ctrl: bool, alt: bool) -> bool {
    let action = match key {
        "delete" => "remove",
        "enter" if alt => "props",
        "enter" => "play-focused",
        "space" => "pause",
        "left" if ctrl => "seek-back",
        "right" if ctrl => "seek-fwd",
        "up" if alt => "move-up",
        "down" if alt => "move-down",
        "up" | "down" => {
            sp.borrow_mut().move_focus(if key == "up" { -1 } else { 1 });
            let p = sp.borrow();
            sync(ui, &p);
            reveal_focus(ui, &p);
            return true;
        }
        k if ctrl && k.eq_ignore_ascii_case("a") => "select-all",
        k if ctrl && k.eq_ignore_ascii_case("z") => "undo",
        k if ctrl && k.eq_ignore_ascii_case("y") => "redo",
        k if ctrl && k.eq_ignore_ascii_case("x") => "cut",
        k if ctrl && k.eq_ignore_ascii_case("c") => "copy",
        k if ctrl && k.eq_ignore_ascii_case("v") => "paste",
        k if !ctrl && !alt && k.eq_ignore_ascii_case("q") => "enqueue",
        k if ctrl && k.eq_ignore_ascii_case("n") => "new-pl",
        k if ctrl && k.eq_ignore_ascii_case("o") => "add-files",
        k if ctrl && k.eq_ignore_ascii_case("s") => "save-pl",
        _ => return false,
    };
    on_action(ui, sp, action);
    true
}

fn wire(ui: &AppWindow, sp: &Shared) {
    macro_rules! hook {
        ($setter:ident, |$ui:ident, $p:ident $(, $arg:ident : $t:ty)*| $body:expr) => {{
            let w = ui.as_weak();
            let sp = sp.clone();
            ui.$setter(move |$($arg: $t),*| { let $ui = w.unwrap(); let $p = &sp; $body });
        }};
    }
    hook!(on_action, |ui, p, id: SharedString| on_action(&ui, p, id.as_str()));
    hook!(on_key, |ui, p, k: SharedString, ctrl: bool, alt: bool, _shift: bool| on_key(&ui, p, k.as_str(), ctrl, alt));
    hook!(on_row_clicked, |ui, p, row: i32, ctrl: bool, shift: bool| {
        p.borrow_mut().click_row(row.max(0) as usize, ctrl, shift);
        sync(&ui, &p.borrow());
    });
    hook!(on_row_double, |ui, p, row: i32| {
        { let mut pl = p.borrow_mut(); pl.click_row(row.max(0) as usize, false, false); pl.message = None; pl.play_focused(); }
        sync(&ui, &p.borrow());
    });
    hook!(on_header, |ui, p, col: i32| { p.borrow_mut().header_click(col); sync(&ui, &p.borrow()); });
    hook!(on_tab_clicked, |ui, p, i: i32| {
        p.borrow_mut().switch_to(i.max(0) as usize);
        ui.set_list_scroll(0.0);
        sync(&ui, &p.borrow());
    });
    hook!(on_seek, |ui, p, f: f32| { p.borrow_mut().seek_fraction(f); sync_status(&ui, &p.borrow()); });
    hook!(on_volume_changed, |ui, p, v: f32| {
        { let mut pl = p.borrow_mut(); pl.muted = false; pl.set_volume(v); }
        let pl = p.borrow();
        ui.set_volume(pl.volume);
        ui.set_muted(false);
        ui.set_volume_text(pl.volume_text().into());
    });
    hook!(on_order_changed, |ui, p, i: i32| { p.borrow_mut().order = i.clamp(0, 3) as usize; sync(&ui, &p.borrow()); });
    hook!(on_search_edited, |ui, p, t: SharedString| {
        { let mut pl = p.borrow_mut(); pl.filter = t.to_string(); pl.rebuild_view(); }
        ui.set_list_scroll(0.0);
        sync(&ui, &p.borrow());
    });
    hook!(on_save_tags, |ui, p| {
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
    hook!(on_input_accepted, |ui, p, text: SharedString| {
        ui.set_input_open(false);
        let what = INPUT_FOR.with(|f| *f.borrow());
        {
            let mut pl = p.borrow_mut();
            match what {
                "rename-pl" => pl.rename(text.as_str()),
                "rename-files" if !text.trim().is_empty() => {
                    pl.rename_pattern = text.to_string();
                    let sel = pl.selected_list();
                    let paths: Vec<PathBuf> = sel.iter().map(|t| t.path.clone()).collect();
                    pl.release_if_playing(&paths);
                    let (mut ok, mut bad) = (0, 0);
                    for t in &sel { match tools::rename_by_pattern(t, text.as_str()) { Ok(n) => { pl.replace_path(&t.path, &n); ok += 1; } Err(_) => bad += 1 } }
                    pl.rebuild_view();
                    pl.message = Some(format!("Renamed {} file(s){}", ok, if bad > 0 { format!(", {} failed", bad) } else { String::new() }));
                }
                _ => {}
            }
        }
        sync(&ui, &p.borrow());
    });
    hook!(on_lib_clicked, |ui, p, i: i32| {
        let row = LIB_ROWS.with(|r| r.borrow().get(i.max(0) as usize).cloned());
        if let Some(r) = row {
            if r.depth == 0 {
                EXPANDED.with(|e| { let mut e = e.borrow_mut(); let k = r.artist.to_lowercase(); if !e.remove(&k) { e.insert(k); } });
                sync_library(&ui, &p.borrow());
            }
            let idx = LIB_ROWS.with(|rows| rows.borrow().iter().position(|x| x.artist == r.artist && x.album == r.album)).map(|x| x as i32).unwrap_or(-1);
            ui.set_lib_focus(idx);
        }
    });
    hook!(on_lib_double, |ui, p, i: i32| {
        let row = LIB_ROWS.with(|r| r.borrow().get(i.max(0) as usize).cloned());
        if let Some(r) = row {
            let mut pl = p.borrow_mut();
            let album = if r.depth == 1 { Some(r.album.to_string()) } else { None };
            let tracks = tools::tracks_of(&pl.library, r.artist.as_str(), album.as_deref());
            pl.send_to_playlist(tracks, "Library Selection");
            pl.message = None;
            pl.play();
        }
        ui.set_list_scroll(0.0);
        sync(&ui, &p.borrow());
    });
    hook!(on_lib_filter_edited, |ui, p, _t: SharedString| { ui.set_lib_focus(-1); sync_library(&ui, &p.borrow()); });
    hook!(on_eq_changed, |ui, p, band: i32, v: f32| {
        let pl = p.borrow();
        pl.dsp.set_gain(band.max(0) as usize, (v * 2.0).round() / 2.0);
        if !pl.dsp.enabled.load(std::sync::atomic::Ordering::Relaxed) { pl.dsp.set_enabled(true); ui.set_eq_on(true); }
    });
    hook!(on_eq_preamp_changed, |_ui, p, v: f32| { p.borrow().dsp.set_preamp((v * 2.0).round() / 2.0); });
    hook!(on_eq_preset, |ui, p, i: i32| {
        if let Some((_, g)) = dsp::PRESETS.get(i.max(0) as usize) {
            let pl = p.borrow();
            for (b, v) in g.iter().enumerate() { pl.dsp.set_gain(b, *v); }
            pl.dsp.set_enabled(true);
            sync_eq(&ui, &pl);
        }
    });
    hook!(on_pref_changed, |ui, p, key: SharedString, v: f32| {
        {
            let mut pl = p.borrow_mut();
            match key.as_str() {
                "eq-on" => pl.dsp.set_enabled(v != 0.0),
                "resume" => pl.resume = v != 0.0,
                "dark" => pl.dark = v != 0.0,
                "rg-preamp" => { pl.rg_preamp = v; pl.apply_gain(); }
                "norg-preamp" => { pl.norg_preamp = v; pl.apply_gain(); }
                _ => {}
            }
        }
        sync(&ui, &p.borrow());
    });
    hook!(on_folder_remove, |ui, p, i: i32| {
        { let mut pl = p.borrow_mut(); let i = i.max(0) as usize; if i < pl.folders.len() { pl.folders.remove(i); } }
        sync(&ui, &p.borrow());
    });
}

fn save_png(buf: &slint::SharedPixelBuffer<slint::Rgba8Pixel>, path: &str) {
    if let Some(parent) = std::path::Path::new(path).parent() { let _ = std::fs::create_dir_all(parent); }
    if let Ok(f) = std::fs::File::create(path) {
        let mut enc = png::Encoder::new(std::io::BufWriter::new(f), buf.width(), buf.height());
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        if let Ok(mut w) = enc.write_header() { let _ = w.write_image_data(buf.as_bytes()); }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let shot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1).cloned());

    let mut backend = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into());
    if shot.is_some() {
        backend = backend.with_winit_window_attributes_hook(|a| {
            use slint::winit_030::winit::window::WindowLevel;
            a.with_active(false).with_window_level(WindowLevel::AlwaysOnBottom)
        });
    }
    backend.select().expect("window backend");

    let ui = AppWindow::new().expect("window");
    ui.window().set_size(slint::LogicalSize::new(1280.0, 800.0));
    let sp: Shared = Rc::new(RefCell::new(Player::new()));
    // Resume what was playing last time (not during a screenshot check).
    sp.borrow_mut().load_session(shot.is_none());
    wire(&ui, &sp);
    ui.set_eq_labels(ModelRc::new(VecModel::from(dsp::EQ_FREQS.iter().map(|f| SharedString::from(if *f >= 1000.0 { format!("{}k", f / 1000.0) } else { format!("{}", f) })).collect::<Vec<_>>())));
    ui.set_eq_presets(ModelRc::new(VecModel::from(dsp::PRESETS.iter().map(|(n, _)| SharedString::from(*n)).collect::<Vec<_>>())));
    sync(&ui, &sp.borrow());
    sync_library(&ui, &sp.borrow());

    // Keyboard media keys (play/pause, next, previous, stop), from anywhere.
    let keys = slint::Timer::default();
    if shot.is_none() {
        let w = ui.as_weak();
        let sp2 = sp.clone();
        let (tx, rx) = std::sync::mpsc::channel::<&'static str>();
        tools::media_keys(move |a| { let _ = tx.send(a); });
        keys.start(slint::TimerMode::Repeated, Duration::from_millis(100), move || {
            while let Ok(a) = rx.try_recv() { if let Some(ui) = w.upgrade() { on_action(&ui, &sp2, a); } }
        });
    }

    // Visualizer: spectrum bars and peak meter, about 30 times a second.
    let vis = slint::Timer::default();
    {
        let w = ui.as_weak();
        let sp = sp.clone();
        let bars: Rc<RefCell<Vec<f32>>> = Rc::new(RefCell::new(vec![0.0; 48]));
        let pk = Rc::new(std::cell::Cell::new(0.0f32));
        let spk = Rc::new(std::cell::Cell::new(0.0f32));
        vis.start(slint::TimerMode::Repeated, Duration::from_millis(33), move || {
            let Some(ui) = w.upgrade() else { return };
            if !ui.get_show_vis() { return; }
            let p = sp.borrow();
            let live = p.current.is_some() && !p.paused;
            let (fresh, peak, side) = if live {
                let s = p.dsp.recent(1024);
                (dsp::spectrum(&s, p.dsp.rate.load(std::sync::atomic::Ordering::Relaxed), 48), dsp::peak(&s), dsp::peak(&p.dsp.recent_side(1024)))
            } else { (vec![0.0; 48], 0.0, 0.0) };
            spk.set(if side > spk.get() { side } else { (spk.get() - 0.03).max(side) });
            ui.set_side_peak(spk.get());
            let mut b = bars.borrow_mut();
            // Rise at once, fall slowly.
            for (o, n) in b.iter_mut().zip(fresh) { *o = if n > *o { n } else { (*o - 0.04).max(n) }; }
            pk.set(if peak > pk.get() { peak } else { (pk.get() - 0.03).max(peak) });
            ui.set_spectrum(ModelRc::new(VecModel::from(b.clone())));
            ui.set_peak(pk.get());
        });
    }

    // Files dropped onto the window are added to the shown playlist.
    {
        use slint::winit_030::{winit::event::WindowEvent, EventResult, WinitWindowAccessor};
        let w = ui.as_weak();
        let sp = sp.clone();
        let dropped: Rc<RefCell<Vec<PathBuf>>> = Rc::default();
        ui.window().on_winit_window_event(move |_, ev| {
            if let WindowEvent::DroppedFile(path) = ev {
                dropped.borrow_mut().push(path.clone());
                // Several files arrive as separate events; add them together a moment later.
                let (w, sp, dropped) = (w.clone(), sp.clone(), dropped.clone());
                slint::Timer::single_shot(Duration::from_millis(50), move || {
                    let files: Vec<PathBuf> = dropped.borrow_mut().drain(..).collect();
                    if files.is_empty() { return; }
                    sp.borrow_mut().add_paths(files);
                    if let Some(ui) = w.upgrade() { sync(&ui, &sp.borrow()); }
                });
            }
            EventResult::Propagate
        });
    }

    // Status, seek bar and auto-advance, four times a second.
    let ticker = slint::Timer::default();
    {
        let w = ui.as_weak();
        let sp = sp.clone();
        ticker.start(slint::TimerMode::Repeated, Duration::from_millis(250), move || {
            let Some(ui) = w.upgrade() else { return };
            let changed = sp.borrow_mut().tick();
            let p = sp.borrow();
            if changed { sync(&ui, &p); if p.cursor_follows { reveal_focus(&ui, &p); } } else { sync_status(&ui, &p); }
            fill_covers(&ui, &p);
        });
    }

    // --screenshot: let it draw for about 120 frames (2 s at 60 Hz), save the window and quit.
    let is_shot = shot.is_some();
    let shot_timer = slint::Timer::default();
    if let Some(path) = shot {
        let w = ui.as_weak();
        shot_timer.start(slint::TimerMode::SingleShot, Duration::from_millis(2000), move || {
            if let Some(ui) = w.upgrade() {
                if let Ok(buf) = ui.window().take_snapshot() { save_png(&buf, &path); }
            }
            let _ = slint::quit_event_loop();
        });
    }

    ui.run().expect("run");
    if !is_shot { sp.borrow().save_session(); }
    sp.borrow_mut().stop();
}
