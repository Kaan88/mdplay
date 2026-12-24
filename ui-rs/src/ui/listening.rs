//! The optional ListenBrainz pane. A visible generation owns a single cancellable worker.
use super::*;
use crate::listening::{Page, Query};
use crate::network::Work;
use mdshared_ui::{controls::button, press::Armed, viewport::Viewport};
use std::cell::Cell;

fn tagged_artist(field: impl Fn(&str) -> String) -> String {
    for tag in ["musicbrainz artist id", "musicbrainz_artistid"] {
        for script in [format!("[$meta_sep({tag},';')]"), format!("[$meta({tag})]")] {
            let values = field(&script);
            if let Some(id) = values
                .split([',', ';', '|'])
                .map(str::trim)
                .find(|s| crate::artwork::uuid(s))
            {
                return id.to_owned();
            }
        }
    }
    String::new()
}
/// Why a Love click did nothing: foo_scrobbler offers the commands only with its own option on.
pub(super) const LOVE_OFF: &str = "Turn on Love in foo_scrobbler's settings";
/// The biography's lines without the space each wraps at: drawn along, it can push a full line
/// over the width, and its last word is then cut.
fn bio_lines<'a>(
    p: &mut Painter,
    bio: &'a str,
    width: f32,
    color: mdshared_ui::gfx::Rgb,
) -> Vec<&'a str> {
    if bio.is_empty() {
        return Vec::new();
    }
    p.paragraph_lines_wrapped(
        Face::Ui,
        13.,
        width,
        bio,
        color,
        mdshared_ui::gfx::Wrap::Anywhere,
    )
    .into_iter()
    .filter_map(|line| bio.get(line.range).map(str::trim_end))
    .collect()
}
pub const ELEMENT: &str = "listenbrainz";
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Control {
    #[default]
    Profile,
    Playing,
    Refresh,
    Category,
    Period,
    Love,
    Article,
}

#[derive(Default)]
pub(super) struct Listening {
    pub(super) access: Option<std::sync::Arc<crate::listening::Access>>,
    access_read: bool,
    pub playing: bool,
    pub category: usize,
    pub period: usize,
    pub page: Page,
    pub love: Option<bool>,
    pub armed: Armed<Control>,
    hover: Option<Control>,
    current: Option<(bool, String, bool, bool, String)>,
    job: Option<Work<Page>>,
    offset: Cell<f64>,
    height: Cell<f64>,
}
impl Listening {
    /// The token, read from the profile the first time something needs it.
    pub(super) fn stored_access(&mut self) -> Option<std::sync::Arc<crate::listening::Access>> {
        if !std::mem::replace(&mut self.access_read, true) {
            self.access = crate::listening::Access::new(&host::token_get());
        }
        self.access.clone()
    }
    pub fn invalidate(&mut self) {
        self.job = None;
        self.current = None;
        self.love = None;
        self.armed.cancel();
        self.hover = None;
        self.offset.set(0.);
    }
    fn controls(&self, r: Rect) -> Vec<(Control, Rect, &'static str, bool)> {
        use Control::*;
        let mut buttons = Vec::new();
        let step = ((r.w - 20.) / 3.).clamp(1., 100.);
        let rect = |i: f32, y: f32, w: f32| {
            Rect::new(r.x + 10. + i * step, r.y + y, (w * step - 4.).max(1.), 26.)
        };
        buttons.push((Profile, rect(0., 10., 1.), "Profile", !self.playing));
        buttons.push((Playing, rect(1., 10., 1.), "Playing", self.playing));
        buttons.push((Refresh, rect(2., 10., 1.), "Refresh", false));
        if self.playing {
            if let Some(loved) = self.love {
                buttons.push((
                    Love,
                    rect(0., 43., 1.),
                    if loved { "Unlove" } else { "Love" },
                    loved,
                ));
            }
            if self.page.link.is_some() {
                buttons.push((Article, rect(1., 43., 2.), "Open Wikipedia", false));
            }
        } else {
            buttons.push((
                Category,
                rect(0., 43., 1.5),
                [
                    "Recent  ›",
                    "Top artists  ›",
                    "Top albums  ›",
                    "Top tracks  ›",
                ][self.category],
                false,
            ));
            if self.category > 0 {
                buttons.push((
                    Period,
                    rect(1.5, 43., 1.5),
                    ["Week  ›", "Month  ›", "Year  ›", "All time  ›"][self.period],
                    false,
                ));
            }
        }
        buttons
    }
    fn area(r: Rect) -> Rect {
        Rect::new(
            r.x + 14.,
            r.y + 80.,
            (r.w - 28.).max(1.),
            (r.h - 88.).max(1.),
        )
    }
    fn viewport(&self, r: Rect) -> Viewport {
        let mut v = Viewport::new((0., self.height.get()), (0., Self::area(r).h.into()));
        v.scroll_to((0., self.offset.get()));
        v
    }
    pub fn paint(&self, p: &mut Painter, r: Rect, skin: &Skin) {
        let pal = &skin.pal;
        let outer = p.clip(r);
        for (id, rect, label, active) in self.controls(r) {
            button::draw(
                p,
                pal,
                rect,
                label,
                if active {
                    button::Kind::Primary
                } else {
                    button::Kind::Secondary
                },
                button::Look {
                    hovered: self.hover == Some(id),
                    pressed: self.armed.is(&id),
                    ..Default::default()
                },
            );
        }
        let area = Self::area(r);
        let clip = p.clip(area);
        let width = (area.w - 8.).max(1.);
        let bio = self
            .page
            .bio
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let wrapped = bio_lines(p, &bio, width, pal.text);
        let height = 36. * f64::from(!self.page.title.is_empty())
            + 25. * self.page.rows.len() as f64
            + 25. * f64::from(!self.page.note.is_empty())
            + 60. * f64::from(self.page.link.is_some())
            + 20. * wrapped.len() as f64;
        self.height.set(height);
        let v = self.viewport(r);
        self.offset.set(v.at().1);
        let mut y = area.y - self.offset.get() as f32;
        let mut line = |s: &str, size: f32, h: f32, strong: bool, color| {
            if !s.is_empty() {
                if y + h > area.y && y < area.y + area.h {
                    p.text(
                        if strong { Face::Semibold } else { Face::Ui },
                        size,
                        area.x,
                        y + h * 0.5,
                        s,
                        color,
                        width,
                    );
                }
                y += h;
            }
        };
        line(&self.page.title, 18., 36., true, pal.text);
        line(&self.page.note, 13., 25., false, pal.muted);
        for text in &self.page.rows {
            let heading = matches!(text.as_str(), "Top tracks" | "Top albums");
            line(
                text,
                13.,
                25.,
                heading,
                if heading { pal.accent } else { pal.text },
            );
        }
        if self.page.link.is_some() {
            line("Wikipedia contributors · excerpt", 13., 30., true, pal.text);
            line(
                "CC BY-SA 4.0 · creativecommons.org/licenses/by-sa/4.0/",
                11.,
                24.,
                false,
                pal.muted,
            );
        }
        for s in wrapped {
            line(s, 13., 20., false, pal.text);
        }
        if let (_, Some((_, thumb))) = v.bars(area) {
            p.rbox_a(thumb, 2., pal.muted, 0.5);
        }
        p.restore(clip);
        p.restore(outer);
    }
}
impl App {
    pub(super) fn listening_sync(&mut self, refresh: bool) {
        if !self.panes.lyrics.ready {
            return;
        }
        if self.panes.window_hidden
            || self.pane_rect(ELEMENT).is_none()
            || self.look_presets.is_some()
        {
            if self.panes.listening.current.is_some() {
                self.panes.listening.invalidate();
            }
            return;
        }
        let playing = self.st.play.playing;
        let state = &mut self.panes.listening;
        let identity = if state.playing && playing {
            self.panes.playing.identity().unwrap_or_default()
        } else {
            ""
        };
        let key = (
            self.look.listenbrainz,
            self.look.listen_user.clone(),
            self.look.biography,
            playing && state.playing,
            identity.into(),
        );
        if !refresh && state.current.as_ref() == Some(&key) {
            return;
        }
        state.invalidate();
        state.current = Some(key);
        self.dirty = true;
        let query = if !self.look.listenbrainz {
            state.page = Page::note("ListenBrainz is off · Enable in Look > Advanced");
            return;
        } else if state.playing {
            if !playing {
                state.page = Page::note("Nothing playing");
                return;
            }
            let field = |s: &str| {
                host::format_playing(s)
                    .unwrap_or_default()
                    .trim()
                    .to_owned()
            };
            if host::extensions() & 2 != 0 {
                state.love = Some(field("[%lfm_love%]") == "1");
            }
            Query::Playing {
                artist: field("[$meta(artist)]"),
                id: tagged_artist(field),
                access: state.stored_access(),
                album: field("[$meta(album)]"),
                title: field("[$meta(title)]"),
                bio: self.look.biography,
            }
        } else {
            if self.look.listen_user.trim().is_empty() {
                state.page = Page::note("Enter a user name in Look > Advanced");
                return;
            }
            Query::Profile(self.look.listen_user.clone(), state.category, state.period)
        };
        state.page = query.local_page();
        if matches!(
            &query,
            Query::Playing {
                bio: false,
                access: None,
                ..
            }
        ) {
            return;
        }
        state.page.note = crate::listening::OFFLINE.into();
        let fallback = state.page.clone();
        state.job = Work::start_or(
            move |live| crate::listening::load(query, refresh, live),
            move || fallback,
        );
        if state.job.is_some() {
            state.page.note = "Loading…".into();
        }
    }
    pub(super) fn listening_answer(&mut self) {
        let state = &mut self.panes.listening;
        if let Some(page) = state.job.as_ref().and_then(Work::take) {
            state.job = None;
            state.page = page;
            self.dirty = true;
        }
    }
    fn listening_at(&self, x: f32, y: f32) -> Option<Control> {
        let r = self.pane_rect(ELEMENT)?;
        if !r.contains(x, y) || self.tab_at(x, y).is_some() {
            return None;
        }
        self.panes
            .listening
            .controls(r)
            .into_iter()
            .find(|(_, b, _, _)| b.contains(x, y))
            .map(|(id, ..)| id)
    }
    pub(super) fn listening_hover(&mut self, x: f32, y: f32) {
        let hit = self.listening_at(x, y);
        self.dirty |= hit != self.panes.listening.hover;
        self.panes.listening.hover = hit;
    }
    pub(super) fn listening_press(&mut self, x: f32, y: f32) -> bool {
        if let Some(id) = self.listening_at(x, y) {
            self.panes.listening.armed.press(id);
            self.dirty = true;
            return true;
        }
        false
    }
    pub(super) fn listening_release(&mut self, x: f32, y: f32) -> bool {
        if !self.panes.listening.armed.is_armed() {
            return false;
        }
        self.dirty = true;
        let hit = self.listening_at(x, y);
        let s = &mut self.panes.listening;
        let Some(id) = s.armed.release(hit.as_ref()) else {
            return true;
        };
        use Control::*;
        match id {
            Profile => s.playing = false,
            Playing => s.playing = true,
            Category => s.category = (s.category + 1) % 4,
            Period => s.period = (s.period + 1) % 4,
            Refresh => {}
            Article => {
                if let Some(url) = s.page.link.clone().filter(|v| crate::listening::article(v)) {
                    self.pending.push(Action::Article(url));
                }
                return true;
            }
            Love => {
                if let Some(loved) = s.love {
                    self.pending
                        .push(Action::TrackCommand(-1, if loved { 7 } else { 6 }));
                }
                return true;
            }
        }
        s.invalidate();
        self.listening_sync(id == Refresh);
        true
    }
    /// What a Rating or Love command came to. A refused Love says why, once, in the pane.
    pub fn track_command_done(&mut self, command: i32, ran: bool) {
        if ran {
            let kind = if command < 6 {
                host::EV_PLAYLIST
            } else {
                host::EV_TRACK_INFO
            };
            self.event(kind, host::EV_PLAYLIST_INFO);
        } else if command >= 6 && self.panes.listening.love.is_some() {
            self.panes.listening.page.note = LOVE_OFF.into();
            self.dirty = true;
        }
    }
    pub(super) fn listening_wheel(&mut self, x: f32, y: f32, notches: f32) -> bool {
        let Some(r) = self.pane_rect(ELEMENT).filter(|r| r.contains(x, y)) else {
            return false;
        };
        let s = &self.panes.listening;
        let mut v = s.viewport(r);
        self.dirty |= v.scroll_by((0., -72. * f64::from(notches)));
        s.offset.set(v.at().1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{host::fake, layout::Layout};
    #[test]
    fn hidden_or_disabled_never_fetches_and_lost_presses_do_not_act() {
        fake::reset();
        let mut a = App::new(1., 900, 620);
        a.set_layout(Layout::parse("(mdplay-layout 1 (slot listenbrainz))").unwrap());
        let before = fake::with(|h| h.jobs);
        a.event(host::EV_READY, 0.);
        assert!(a.panes.listening.page.note.contains("is off"));
        a.look.listenbrainz = true;
        a.listening_sync(false);
        assert!(a.panes.listening.page.note.contains("user name"));
        a.set_window_hidden(true);
        a.look.listen_user = "invented-listener".into();
        a.listening_sync(true);
        assert_eq!(fake::with(|h| h.jobs), before);
        a.open_look();
        a.set_window_hidden(false);
        a.listening_sync(false);
        assert_eq!(fake::with(|h| h.jobs), before);
        a.look.listenbrainz = false;
        a.look_outcome(mdshared_ui::settings::Outcome::Closed);
        assert!(a.panes.listening.page.note.contains("is off"));
        let r = a.pane_rect(ELEMENT).unwrap();
        let hit = a.panes.listening.controls(r)[1].1;
        a.listening_press(hit.cx(), hit.cy());
        a.cancel_drag();
        assert!(!a.listening_release(hit.cx(), hit.cy()));
        assert!(!a.panes.listening.playing);
        assert!(fake::with(|h| h.agents.is_empty()));
    }
    #[test]
    fn playing_changes_retire_the_old_answer_and_commands_require_a_release() {
        fake::reset();
        fake::play(1., 90., false);
        fake::with(|h| h.extensions = 2);
        let mut a = App::new(1., 900, 620);
        a.set_layout(Layout::parse("(mdplay-layout 1 (slot listenbrainz))").unwrap());
        a.panes.listening.playing = true;
        a.look.listenbrainz = true;
        assert!(a.panes.listening.job.is_none());
        a.event(host::EV_READY, 0.);
        a.panes.listening.job = Work::start(|_| Page::note("retired"));
        a.event(host::EV_NEW_TRACK, 0.);
        a.listening_answer();
        assert_ne!(a.panes.listening.page.note, "retired");
        a.panes.listening.page.link = Some("https://en.wikipedia.org/wiki/Invented".into());
        let r = a.pane_rect(ELEMENT).unwrap();
        for (key, area, _, _) in a.panes.listening.controls(r) {
            if !matches!(key, Control::Article | Control::Love) {
                continue;
            }
            a.pending.clear();
            assert!(a.listening_press(area.cx(), area.cy()));
            assert!(a.pending.is_empty());
            assert!(a.listening_release(area.cx(), area.cy()));
            assert!(matches!(
                a.pending.as_slice(),
                [Action::Article(_)] | [Action::TrackCommand(-1, 6)]
            ));
        }
        a.panes.listening.page.link =
            Some("https://en.wikipedia.org.example.org/wiki/Wrong".into());
        let area = a.panes.listening.controls(r).last().unwrap().1;
        a.pending.clear();
        a.listening_press(area.cx(), area.cy());
        a.listening_release(area.cx(), area.cy());
        assert!(a.pending.is_empty());
    }

    #[test]
    fn a_refused_love_says_where_to_turn_it_on() {
        fake::reset();
        let mut a = App::new(1., 900, 620);
        a.track_command_done(3, false);
        a.track_command_done(6, false);
        assert!(a.panes.listening.page.note.is_empty(), "no Love button");
        a.panes.listening.love = Some(false);
        a.dirty = false;
        a.track_command_done(6, false);
        assert_eq!(a.panes.listening.page.note, LOVE_OFF);
        assert!(a.dirty);
    }

    #[test]
    fn a_wrapped_biography_line_fits_without_the_space_it_wraps_at() {
        let mut bmp = Bitmap::new(8, 8);
        let mut gfx = Gfx::new();
        let mut p = Painter::new(&mut bmp, &mut gfx, 1.);
        let bio = "Their popularity and critical standing rose with The Bends in 1995. \
                   Their third album is acclaimed as a landmark record.";
        for width in 120..320 {
            let width = width as f32;
            let lines = bio_lines(&mut p, bio, width, crate::theme::LIGHT_PALETTE.text);
            assert_eq!(lines.join(" "), bio, "nothing lost at {width}");
            for s in lines {
                assert!(
                    p.measure(Face::Ui, 13., s) <= width + 0.01,
                    "{s:?} at {width}"
                );
            }
        }
    }

    #[test]
    fn picard_uses_the_first_valid_value() {
        let first = "00112233-4455-6677-8899-aabbccddeeff";
        let later = "12345678-1234-1234-1234-123456789012";
        let id = tagged_artist(|script| {
            if script.contains("musicbrainz_artistid") {
                format!("bad;{first};{later}")
            } else {
                "bad".into()
            }
        });
        assert_eq!(id, first);
        assert_eq!(tagged_artist(|_| format!("{first}, {later}")), first);
    }

    #[test]
    fn the_token_is_stored_once_read_back_after_a_restart_and_clears() {
        use crate::look::{ID_CLEAR_TOKEN, ID_TOKEN};
        use mdshared_ui::settings::{Outcome, Value};
        host::fake::reset();
        let mut a = App::new(1., 1100, 700);
        a.event(host::EV_READY, 0.);
        assert_eq!(host::fake::with(|h| h.token_reads), 0, "not read at start");
        a.open_look();
        let fake = "OBVIOUSLY-FAKE";
        assert!(
            a.look_form
                .as_ref()
                .unwrap()
                .rows()
                .iter()
                .any(|row| matches!(
                    row,
                    mdshared_ui::settings::Row::Text {
                        id: ID_TOKEN,
                        secret: true,
                        ..
                    }
                ))
        );
        a.look_form
            .as_mut()
            .unwrap()
            .set_value(ID_TOKEN, Value::Text(format!(" {fake} ")));
        a.look_outcome(Outcome::Changed {
            id: ID_TOKEN,
            value: Value::Text(format!(" {fake} ")),
        });
        assert!(a.panes.listening.access.is_none());
        assert!(host::fake::with(|h| h.token.is_empty()));
        a.look_outcome(Outcome::Closed);
        assert!(!a.look.to_text().contains(fake));
        assert!(!a.look.preset_text().contains(fake));
        assert!(!host::look_get().contains(fake));
        let saved = a.panes.listening.access.clone().unwrap();
        assert!(saved.value() == fake);
        a.open_look();
        a.look_outcome(Outcome::Closed);
        assert!(std::sync::Arc::ptr_eq(
            &saved,
            a.panes.listening.access.as_ref().unwrap()
        ));
        assert_eq!(host::fake::with(|h| h.token.clone()), fake);
        let mut a = App::new(1., 1100, 700);
        assert_eq!(a.panes.listening.stored_access().unwrap().value(), fake);
        a.open_look();
        a.look_outcome(Outcome::Action(ID_CLEAR_TOKEN));
        a.look_outcome(Outcome::Closed);
        assert!(a.panes.listening.access.is_none());
        assert!(host::fake::with(|h| h.token.is_empty()));
    }
}
