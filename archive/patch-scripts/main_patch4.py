import sys
p = "src/main.rs"
s = open(p, encoding="utf8").read()


def rep(a, b):
    global s
    if a not in s:
        sys.exit("missing: " + a[:60])
    s = s.replace(a, b, 1)


# Rows -> album groups.
a = s.index("    let tracks = p.tracks();\n    let rows: Vec<Row>")
b = s.index("    let tabs: Vec<Tab>")
s = s[:a] + """    sync_groups(ui, p);
""" + s[b:]
rep("""    let tabs: Vec<Tab> = p.lists.iter().enumerate().map(|(i, l)| Tab { name: l.name.clone().into(), active: i == p.active }).collect();
    ui.set_tabs(ModelRc::new(VecModel::from(tabs)));""", """    let tabs: Vec<Tab> = p.lists.iter().enumerate().map(|(i, l)| {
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
    ui.set_group(p.group);""")

rep("""thread_local! {
    static COVER_FOR""", """/// Total file size of a playlist, cached by its paths.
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
    static COVER_FOR""")

# Now-playing card details.
rep("""    match t {
        Some(t) => {
            ui.set_panel_title(t.title.clone().into());""", """    if changed {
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
            ui.set_panel_title(t.title.clone().into());""")
rep("""            ui.set_panel_title("Nothing playing".into());""", """            ui.set_panel_title("Nothing playing".into());
            for f in [AppWindow::set_panel_artist_caps, AppWindow::set_panel_album, AppWindow::set_panel_length, AppWindow::set_info_plays, AppWindow::set_info_rg, AppWindow::set_info_source] { f(ui, SharedString::new()); }""")
rep("""            ui.set_panel_info(info.join(" · ").into());""", """            info.retain(|x| !x.contains(':') || x.len() > 6);
            ui.set_panel_info(t.path.display().to_string().into());
            let _ = info;""")

# Scrolling with album groups.
a = s.index("fn reveal_focus(")
b = s.index("fn audio_filter(")
s = s[:a] + """fn reveal_focus(ui: &AppWindow, p: &Player) {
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

""" + s[b:]

rep(""""dark" => p.dark = !p.dark,""", """"dark" => p.dark = !p.dark,
            "group" => { p.group = !p.group; ui.set_list_scroll(0.0); }
            "vis" => ui.set_show_vis(!ui.get_show_vis()),
            "about" => p.message = Some(format!("Tunebox {}: a lightweight music player.", env!("CARGO_PKG_VERSION"))),""")

# Ticker also fills covers.
rep("""            if changed { sync(&ui, &p); if p.cursor_follows { reveal_focus(&ui, &p); } } else { sync_status(&ui, &p); }""",
    """            if changed { sync(&ui, &p); if p.cursor_follows { reveal_focus(&ui, &p); } } else { sync_status(&ui, &p); }
            fill_covers(&ui, &p);""")

# Visualizer now sits under the playlist; add the side meter.
rep("""            if !ui.get_show_panel() || ui.get_panel_tab() != 0 { return; }""", """            if !ui.get_show_vis() { return; }""")
rep("""        let pk = Rc::new(std::cell::Cell::new(0.0f32));""", """        let pk = Rc::new(std::cell::Cell::new(0.0f32));
        let spk = Rc::new(std::cell::Cell::new(0.0f32));""")
rep("""            let (fresh, peak) = if live {
                let s = p.dsp.recent(1024);
                (dsp::spectrum(&s, p.dsp.rate.load(std::sync::atomic::Ordering::Relaxed), 24), dsp::peak(&s))
            } else { (vec![0.0; 24], 0.0) };""", """            let (fresh, peak, side) = if live {
                let s = p.dsp.recent(1024);
                (dsp::spectrum(&s, p.dsp.rate.load(std::sync::atomic::Ordering::Relaxed), 48), dsp::peak(&s), dsp::peak(&p.dsp.recent_side(1024)))
            } else { (vec![0.0; 48], 0.0, 0.0) };
            spk.set(if side > spk.get() { side } else { (spk.get() - 0.03).max(side) });
            ui.set_side_peak(spk.get());""")
rep("""vec![0.0; 24]));""", """vec![0.0; 48]));""")
open(p, "w", encoding="utf8").write(s)
print("ok")
