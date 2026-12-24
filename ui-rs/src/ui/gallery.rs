//! A visible Artwork and lyrics pane owns one extraction at a time. A separate
//! decode slot keeps Next responsive even during an online lookup.
use super::*;
use crate::{
    artwork::{self, Album, Photo, Service},
    network::{self, Work},
};
use mdshared_text::image::Image;
use mdshared_ui::{anim::Clock, controls::button, picture::Picture, press::Armed};
use std::{cell::RefCell, path::PathBuf, sync::Arc, time::Duration};

const TOGGLE: u32 = 0x5180;
const PAUSE: u32 = TOGGLE + 1;
pub(super) const NEXT: u32 = TOGGLE + 2;
const PREV: u32 = TOGGLE + 3;
const SAVE: u32 = TOGGLE + 4;
const REPLACE: u32 = TOGGLE + 5;

struct Frame {
    bytes: Arc<Vec<u8>>,
    pic: RefCell<Picture>,
    w: u32,
    h: u32,
    target: Option<(PathBuf, bool)>,
}
impl Frame {
    fn draw(&self, p: &mut Painter, r: Rect, opacity: f32) {
        let scale = (r.w / self.w as f32).min(r.h / self.h as f32);
        let (w, h) = (self.w as f32 * scale, self.h as f32 * scale);
        self.pic.borrow_mut().draw(
            p,
            Rect::new(r.cx() - w / 2., r.cy() - h / 2., w, h),
            0.,
            opacity,
        );
    }
}
type Pixels = (Vec<u8>, u32, u32, u64);
#[derive(Default)]
struct Decoded {
    bytes: Arc<Vec<u8>>,
    pixels: Option<Pixels>,
    target: Option<(PathBuf, bool)>,
}
#[derive(Default)]
pub(super) struct Gallery {
    identity: Option<String>,
    services: [bool; 3],
    album: Album,
    file: Option<PathBuf>,
    step: usize,
    original: Option<host::Original>,
    lookup: Option<Work<Vec<Photo>>>,
    photos: Vec<Photo>,
    decoding: Option<Work<Decoded>>,
    current: Option<Frame>,
    previous: Option<Frame>,
    serial: u64,
    paused: bool,
    pub due: Option<Instant>,
    pub off: bool,
    pub armed: Armed<()>,
    pub hover: bool,
    menu: Option<(Arc<Vec<u8>>, PathBuf, bool, u64)>,
    saving: Option<Work<(u64, PathBuf, bool, bool)>>,
    pub notice: &'static str,
}
fn button_rect(r: Rect) -> Rect {
    Rect::new(r.right() - 90., r.bottom() - 32., 80., 28.)
}
fn deadline(now: Instant, old: Option<Instant>, running: bool, count: usize) -> Option<Instant> {
    (running && count >= 2).then(|| old.unwrap_or(now + Duration::from_secs(10)))
}

impl Gallery {
    fn index(&self) -> Option<usize> {
        let frame = self.current.as_ref()?;
        self.photos
            .iter()
            .position(|p| Arc::ptr_eq(&p.original, &frame.bytes))
    }
    fn decode(&mut self, index: usize) {
        let Some(photo) = self.photos.get(index) else {
            return;
        };
        self.previous = None;
        let bytes = photo.original.clone();
        let file = self.file.clone().filter(|_| photo.front);
        self.due = None;
        self.decoding = Work::start(move |_| {
            let pixels = crate::art::artwork(&bytes, 1024);
            let target = file
                .and_then(|f| artwork::destination(&f, &bytes))
                .map(|p| {
                    let exists = p.is_file();
                    (p, exists)
                });
            Decoded {
                bytes,
                pixels,
                target,
            }
        });
    }
    fn advance(&mut self, back: bool) {
        if self.photos.len() < 2 || self.decoding.is_some() {
            return;
        }
        let i = self.index().unwrap_or_default();
        let n = self.photos.len();
        self.decode((i + if back { n - 1 } else { 1 }) % n)
    }
    fn install(&mut self, decoded: Decoded) {
        self.decoding = None;
        let Some((rgba, w, h, _)) = decoded.pixels else {
            return;
        };
        let Some(img) = Image::new(w, h, rgba) else {
            return;
        };
        self.previous = self.current.replace(Frame {
            bytes: decoded.bytes,
            pic: RefCell::new(Picture::new(img)),
            w,
            h,
            target: decoded.target,
        });
        self.serial = self.serial.wrapping_add(1);
        self.notice = "";
    }
    fn pump(&mut self) {
        if let Some((serial, path, saved, exists)) = self.saving.as_ref().and_then(Work::take) {
            self.saving = None;
            if let Some((target, known)) = self.current.as_mut().and_then(|f| f.target.as_mut())
                && *target == path
            {
                *known = exists;
                if self.serial == serial {
                    self.notice = if saved {
                        "Saved to album folder"
                    } else {
                        "Could not save"
                    };
                }
            }
        }
        if let Some(decoded) = self.decoding.as_ref().and_then(Work::take) {
            self.install(decoded)
        }
        // The fake can complete synchronously. In production each pending
        // request resumes here on EV_ART or EV_LYRICS, never on a timer.
        loop {
            if let Some(job) = &self.lookup {
                let Some(photos) = job.take() else { break };
                self.lookup = None;
                let old = self.index();
                for photo in photos {
                    photo.insert(&mut self.photos)
                }
                if self.index().is_none() && !self.photos.is_empty() && self.decoding.is_none() {
                    self.decode(old.unwrap_or(0));
                }
            }
            if self.decoding.is_some() {
                if let Some(decoded) = self.decoding.as_ref().and_then(Work::take) {
                    self.install(decoded)
                } else {
                    break;
                }
            }
            if let Some(req) = &mut self.original {
                let Some(bytes) = req.take() else { break };
                self.original = None;
                if !bytes.is_empty() {
                    let kind = host::ArtKind::ALL[self.step - 1];
                    self.lookup = Work::start(move |_| {
                        Photo::new(bytes, "Track", kind == host::ArtKind::Artist)
                            .map(|mut photo| {
                                photo.front = kind == host::ArtKind::Front;
                                photo
                            })
                            .into_iter()
                            .collect()
                    });
                }
                continue;
            }
            let i = self.step;
            if let Some(kind) = host::ArtKind::ALL.get(i) {
                self.step += 1;
                self.original = host::Original::request(*kind);
            } else if let Some(service) = Service::ALL.get(i - 4).copied() {
                self.step += 1;
                if self.services[i - 4] {
                    let album = self.album.clone();
                    self.lookup = Work::start(move |live| artwork::online(service, &album, live));
                }
            } else {
                break;
            }
        }
    }
    fn schedule(&mut self, now: Instant, running: bool) {
        self.due = deadline(
            now,
            self.due,
            running && !self.paused && self.decoding.is_none() && self.current.is_some(),
            self.photos.len(),
        );
    }
    pub fn paint(&self, p: &mut Painter, r: Rect, pal: &Palette, m: &mut Moved, dim: bool) {
        if let Some(current) = &self.current {
            let alpha = if dim { 0.17 } else { 1. };
            let mut t = 1.;
            if let Some(prev) = &self.previous {
                t = m
                    .anim
                    .value_from(("artwork", self.serial), 0.0_f32, 1., m.mo.page);
                if t < 1. {
                    prev.draw(p, r, alpha * (1. - t))
                }
            }
            current.draw(p, r, alpha * t);
        }
        button::draw(
            p,
            pal,
            button_rect(r),
            "Lyrics",
            if self.off {
                button::Kind::Secondary
            } else {
                button::Kind::Primary
            },
            button::Look {
                hovered: self.hover,
                pressed: self.armed.is_armed(),
                ..Default::default()
            },
        );
        if !dim && !self.notice.is_empty() {
            note(p, r, pal, self.notice)
        }
    }
    pub fn nodes(&mut self) -> Vec<ctxmenu::Node> {
        use super::vismenu::{cmd, sub};
        let mut toggle = cmd("Show lyrics", !self.off, TOGGLE, false);
        toggle.sep_before = !self.off;
        let mut rows = vec![
            toggle,
            cmd("Pause slideshow", self.paused, PAUSE, false),
            cmd("Next picture", false, NEXT, false),
            cmd("Previous picture", false, PREV, false),
        ];
        for row in &mut rows[1..] {
            row.enabled = self.photos.len() > 1 && self.decoding.is_none()
        }
        self.menu = self.current.as_ref().and_then(|f| {
            let (p, exists) = f.target.clone()?;
            Some((f.bytes.clone(), p, exists, self.serial))
        });
        let label = "Save to album folder";
        let mut save = cmd(label, false, SAVE, false);
        save.enabled = self.menu.is_some() && self.saving.is_none();
        if save.enabled
            && let Some((_, p, true, _)) = &self.menu
        {
            let mut replace = cmd(
                &format!(
                    "Replace {}?",
                    p.file_name().unwrap_or_default().to_string_lossy()
                ),
                false,
                REPLACE,
                false,
            );
            replace.danger = true;
            save = sub(label, vec![replace], true);
        }
        rows.push(save);
        if let Some(i) = self.index() {
            let mut source = cmd(
                &format!(
                    "{}  ·  {} of {}",
                    self.photos[i].source,
                    i + 1,
                    self.photos.len()
                ),
                false,
                0,
                false,
            );
            source.enabled = false;
            rows.push(source)
        }
        rows
    }
}
pub(super) fn note(p: &mut Painter, r: Rect, pal: &Palette, text: &str) {
    let area = Rect::new(
        r.x + (r.w - 100. - 190.).max(0.) / 2.,
        r.bottom() - 32.,
        (r.w - 100.).clamp(0., 190.),
        28.,
    );
    p.rbox(area, 8., pal.page);
    p.text_center(Face::Ui, 12., area, text, pal.muted);
}

impl App {
    pub(super) fn gallery_retire(&mut self) {
        let g = &mut self.panes.gallery;
        if g.identity.is_some() {
            *g = Gallery {
                off: g.off,
                paused: g.paused,
                ..Default::default()
            };
        }
    }
    pub(super) fn gallery_sync(&mut self, visible: bool) {
        let id = self.panes.playing.identity();
        let g = &mut self.panes.gallery;
        g.off = !self.look.show_lyrics;
        if !visible {
            self.gallery_retire();
            return;
        }
        let id = id.unwrap_or_default();
        if g.identity.as_deref() != Some(id) || g.services != self.look.artwork {
            let artist = host::format_playing("[$meta(album artist)]")
                .filter(|a| !a.trim().is_empty())
                .or_else(|| host::format_playing("[$meta(artist)]"))
                .unwrap_or_default();
            let title = host::format_playing("[$meta(album)]").unwrap_or_default();
            *g = Gallery {
                identity: Some(id.to_owned()),
                album: Album { artist, title },
                services: self.look.artwork,
                file: host::playing_path().and_then(|p| artwork::local_file(&p)),
                off: g.off,
                paused: g.paused,
                ..Default::default()
            };
            g.pump();
            self.dirty = true
        }
        g.schedule(self.moving.clock.now(), !self.st.play.paused);
    }
    pub(super) fn gallery_answer(&mut self) {
        let g = &mut self.panes.gallery;
        if g.identity.is_some() {
            g.pump();
            g.schedule(
                self.moving.clock.now(),
                self.st.play.playing && !self.st.play.paused,
            );
            self.dirty = true;
        }
    }
    pub(super) fn gallery_frame(&mut self, now: Instant) {
        if self
            .panes
            .gallery
            .due
            .is_some_and(|d| d <= now + self.moving.slack)
        {
            self.panes.gallery.advance(false);
            self.gallery_answer()
        }
    }
    pub(super) fn gallery_hit(&self, x: f32, y: f32) -> bool {
        self.lay.contains(lyrics::ELEMENT)
            && !self.editing
            && !self.popup_open()
            && !self.modal_form_open()
            && self
                .pane_rect(lyrics::ELEMENT)
                .is_some_and(|r| r.contains(x, y) && button_rect(r).contains(x, y))
    }
    pub(super) fn gallery_toggle(&mut self) {
        self.look.show_lyrics = !self.look.show_lyrics;
        self.save_look_edit();
        self.lyrics_sync(false);
        self.dirty = true;
    }
    pub(super) fn gallery_command(&mut self, id: u32) -> bool {
        let g = &mut self.panes.gallery;
        match id {
            TOGGLE => self.gallery_toggle(),
            PAUSE => g.paused = !g.paused,
            NEXT | PREV => g.advance(id == PREV),
            SAVE | REPLACE => {
                if let Some((bytes, path, replace, serial)) = g.menu.take()
                    && replace == (id == REPLACE)
                    && let Some(file) = g.file.clone()
                {
                    g.saving = Work::start(move |_| {
                        let saved = artwork::destination(&file, &bytes).as_ref() == Some(&path)
                            && network::write(&path, &bytes, replace).is_ok();
                        let exists = path.is_file();
                        (serial, path, saved, exists)
                    });
                    if g.saving.is_none() {
                        g.notice = "Could not save"
                    }
                }
            }
            _ => return false,
        }
        self.gallery_answer();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{art::fixtures, host::fake, look::Look};
    fn app() -> App {
        fake::reset();
        fake::play(0., 120., false);
        fake::with(|h| {
            h.np_art = Some(fixtures::RGB.to_vec());
            h.np_art_kinds.insert(1, fixtures::WIDE.to_vec());
        });
        let mut a = App::new(1., 900, 600);
        a.set_layout(Layout::parse("(mdplay-layout 1 (slot lyrics))").unwrap());
        fake::with(|h| assert!(h.originals.is_empty() && h.agents.is_empty()));
        a.event(host::EV_READY, 0.);
        a.event(host::EV_LYRICS, 0.);
        a
    }
    #[test]
    fn opt_in_only_in_profile() {
        let mut a = app();
        assert_eq!(a.look.artwork, [false; 3]);
        fake::with(|h| {
            assert_eq!(h.originals, [0, 1, 2, 3]);
            assert!(h.agents.is_empty())
        });
        a.look.artwork = [true; 3];
        a.look.show_lyrics = false;
        let stored = a.look.to_text();
        assert_eq!(Look::parse(&stored).artwork, [true; 3]);
        assert!(!Look::parse(&stored).show_lyrics);
        assert_eq!(
            Look::preset_from_text(&stored, &Look::default())
                .unwrap()
                .artwork,
            [false; 3]
        );
        assert_eq!(
            Look::preset_from_text(&Look::default().preset_text(), &a.look)
                .unwrap()
                .artwork,
            [true; 3]
        );
        assert!(!a.look.preset_text().contains("deezer"));
    }
    #[test]
    fn ten_seconds_only_while_visible_and_playing() {
        let mut a = app();
        let now = a.moving.clock.now();
        assert_eq!(a.panes.gallery.due, Some(now + Duration::from_secs(10)));
        assert_eq!(a.panes.gallery.index(), Some(0));
        a.moving.clock.advance_ms(10000);
        a.frame_due();
        assert_eq!(a.panes.gallery.index(), Some(1));
        a.gallery_command(PREV);
        assert_eq!(a.panes.gallery.index(), Some(0));
        a.gallery_command(PAUSE);
        assert!(a.panes.gallery.due.is_none());
        a.gallery_command(PAUSE);
        a.st.play.paused = true;
        a.lyrics_sync(false);
        assert!(a.panes.gallery.due.is_none());
        a.st.play.paused = false;
        a.lyrics_sync(false);
        assert!(a.panes.gallery.due.is_some());
        a.set_window_hidden(true);
        assert!(a.panes.gallery.due.is_none());
        a.set_window_hidden(false);
        assert!(a.panes.gallery.due.is_some());
        a.set_layout(Layout::parse("(mdplay-layout 1 (slot playlist))").unwrap());
        assert!(a.panes.gallery.due.is_none());
        a.set_layout(Layout::parse("(mdplay-layout 1 (slot lyrics))").unwrap());
        fake::reset();
        a.event(host::EV_STOP, 0.);
        assert!(a.panes.gallery.due.is_none() && a.panes.gallery.current.is_none());
        assert!(deadline(now, None, true, 1).is_none());
    }
    #[test]
    fn retired_art_and_press_cannot_follow_a_new_track() {
        let mut a = app();
        let r = button_rect(a.pane_rect(lyrics::ELEMENT).unwrap());
        let (x, y) = (r.cx() as i32, r.cy() as i32);
        a.mouse_down(x, y);
        assert!(a.panes.gallery.armed.is_armed());
        a.cancel_drag();
        a.mouse_up(x, y);
        assert!(a.look.show_lyrics);
        a.mouse_down(x, y);
        assert!(a.panes.gallery.armed.is_armed());
        a.focus_changed(false);
        a.mouse_up(x, y);
        assert!(a.look.show_lyrics);
        a.mouse_down(x, y);
        a.mouse_up(x, y);
        assert!(!a.look.show_lyrics);
        fake::with(|h| {
            h.art_pending = true;
            h.np_texts.insert(panes::KEY_SCRIPT.into(), "new".into());
        });
        a.event(host::EV_NEW_TRACK, 0.);
        assert!(a.panes.gallery.current.is_none());
        assert!(a.panes.gallery.original.is_some());
    }

    #[test]
    fn gallery_save_requires_the_named_picture_and_a_second_choice() {
        use crate::{art::fixtures, host::fake};
        let dir = std::env::temp_dir().join(format!("mdplay-save-image-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let track = dir.join("test.flac");
        let target = dir.join("cover.jpg");
        std::fs::write(&track, []).unwrap();
        std::fs::write(&target, b"old").unwrap();
        fake::reset();
        fake::play(0., 90., false);
        fake::with(|h| {
            h.playing_path = track.to_string_lossy().into_owned();
            h.np_art = Some(fixtures::RGB.to_vec());
            h.np_art_kinds.insert(1, fixtures::WIDE.to_vec());
        });
        let mut a = App::new(1., 900, 600);
        a.set_layout(Layout::parse("(mdplay-layout 1 (slot lyrics))").unwrap());
        a.event(host::EV_READY, 0.);
        let rows = a.panes.gallery.nodes();
        let ctxmenu::Entry::Sub(level) = &rows[4].kind else {
            panic!("missing confirmation")
        };
        assert_eq!(level.nodes[0].label, "Replace cover.jpg?");
        a.gallery_command(SAVE);
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        a.panes.gallery.nodes();
        a.gallery_command(NEXT);
        a.gallery_command(REPLACE);
        assert_eq!(std::fs::read(&target).unwrap(), fixtures::RGB);
        assert!(!a.panes.gallery.nodes()[4].enabled);
        a.gallery_command(REPLACE);
        assert_eq!(std::fs::read(&target).unwrap(), fixtures::RGB);
        a.gallery_command(PREV);
        a.panes.gallery.nodes();
        std::fs::write(&target, b"old").unwrap();
        a.event(host::EV_NEW_TRACK, 0.);
        a.gallery_command(REPLACE);
        assert_eq!(std::fs::read(&target).unwrap(), b"old");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn original_poll_has_no_pixel_buffer() {
        fake::reset();
        fake::with(|h| h.art_pending = true);
        let mut r = host::Original::request(host::ArtKind::Front).unwrap();
        assert!(r.take().is_none());
        assert_eq!(fake::with(|h| h.original_caps.clone()), [0]);
    }
    #[test]
    fn retry_eviction_and_failure_once_each() {
        for code in [-1, -4] {
            fake::reset();
            fake::with(|h| h.original_errors = vec![code, code]);
            let mut g = Gallery::default();
            g.pump();
            assert_eq!(fake::with(|h| h.originals.clone()), [0, 0, 1, 2, 3]);
        }
    }
    #[test]
    fn menu_saves_the_front_across_an_advance() {
        let dir = std::env::temp_dir().join(format!("mdplay-frozen-front-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("track.flac");
        std::fs::write(&file, []).unwrap();
        let mut a = app();
        let g = &mut a.panes.gallery;
        g.file = Some(file);
        g.decode(0);
        g.pump();
        assert!(g.nodes()[4].enabled);
        a.gallery_command(NEXT);
        a.gallery_command(SAVE);
        assert_eq!(std::fs::read(dir.join("cover.jpg")).unwrap(), fixtures::RGB);
        assert!(!a.panes.gallery.nodes()[4].enabled);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
