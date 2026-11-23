import sys
p = sys.argv[1]
s = open(p, encoding="utf8").read()


def rep(a, b):
    global s
    if a not in s:
        sys.exit("missing: " + a[:60])
    s = s.replace(a, b, 1)


rep("mod core;\nmod opusfile;", "mod core;\nmod dsp;\nmod opusfile;\nmod tools;")
rep("""            dur: t.secs.map(fmt_time).unwrap_or_else(|| "?".into()).into(),""", """            dur: t.secs.map(fmt_time).unwrap_or_else(|| "?".into()).into(),
            genre: t.genre.clone().into(),
            date: t.year.clone().into(),
            plays: { let c = p.play_count(&t.path).0; if c > 0 { c.to_string().into() } else { SharedString::new() } },""")
rep("""    sync_panel(ui, p);
    sync_status(ui, p);
}""", """    ui.set_dark(p.dark);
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
}""")
rep(""""rename-pl" => { ui.set_rename_text(p.lists[p.active].name.clone().into()); ui.set_renaming(true); }""",
""""rename-pl" => {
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
            "col-genre" => p.show_genre = !p.show_genre,
            "col-date" => p.show_date = !p.show_date,
            "col-plays" => p.show_plays = !p.show_plays,
            "eq" => { sync_eq(ui, &p); ui.set_show_eq(true); }
            "close-eq" => ui.set_show_eq(false),
            "prefs" => ui.set_show_prefs(true),
            "close-prefs" => ui.set_show_prefs(false),
            "pause-or-play" => { if p.current.is_some() { p.pause(); } else { p.play(); } }""")
rep(""""panel" => ui.set_show_panel(!ui.get_show_panel()),""", """"panel" => p.show_panel = !p.show_panel,""")
rep("""    hook!(on_rename, |ui, p, name: SharedString| {
        p.borrow_mut().rename(name.as_str());
        ui.set_renaming(false);
        sync(&ui, &p.borrow());
    });""", """    hook!(on_input_accepted, |ui, p, text: SharedString| {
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
    });""")
rep("""    wire(&ui, &sp);
    sync(&ui, &sp.borrow());""", """    wire(&ui, &sp);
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
        let bars: Rc<RefCell<Vec<f32>>> = Rc::new(RefCell::new(vec![0.0; 24]));
        let pk = Rc::new(std::cell::Cell::new(0.0f32));
        vis.start(slint::TimerMode::Repeated, Duration::from_millis(33), move || {
            let Some(ui) = w.upgrade() else { return };
            if !ui.get_show_panel() || ui.get_panel_tab() != 0 { return; }
            let p = sp.borrow();
            let live = p.current.is_some() && !p.paused;
            let (fresh, peak) = if live {
                let s = p.dsp.recent(1024);
                (dsp::spectrum(&s, p.dsp.rate.load(std::sync::atomic::Ordering::Relaxed), 24), dsp::peak(&s))
            } else { (vec![0.0; 24], 0.0) };
            let mut b = bars.borrow_mut();
            // Rise at once, fall slowly.
            for (o, n) in b.iter_mut().zip(fresh) { *o = if n > *o { n } else { (*o - 0.04).max(n) }; }
            pk.set(if peak > pk.get() { peak } else { (pk.get() - 0.03).max(peak) });
            ui.set_spectrum(ModelRc::new(VecModel::from(b.clone())));
            ui.set_peak(pk.get());
        });
    }""")
open(p, "w", encoding="utf8").write(s)
print("ok")
