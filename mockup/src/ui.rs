//! The window's content: state, layout, painting and input. No Win32 calls here (win.rs owns the
//! window); everything is in logical px and drawn with mdshared's `Painter` into a `Bitmap`.

use crate::host::{self, PlayState};
use crate::layout::history::History;
use crate::layout::{Dir, Layout, Node, Slot, Solved, SolvedKind, Splitter, TabHit};
use crate::playlist::{self, Playlist};
use crate::theme::{self, ACCENT, BAR, BG, HOVER, LINE, MUTED, PRESS, Skin, TEXT};
use crate::{ctxmenu, host::CtxRow, style};
use mdshared_text::Bitmap;
use mdshared_ui::gfx::{Face, Gfx, Painter, Rect, Rgb, mix};
use mdshared_ui::glyph;
use mdshared_ui::menu::{Item, Menu};
use mdshared_ui::theme::Palette;

#[path = "../../ui-rs/src/ui/edit.rs"]
mod edit;

/// MOCKUP: foobar2000's own elements (D-039) cannot be hosted here, so the layout menu `edit.rs`
/// builds offers none of them: an empty catalogue, and the names as the real `ui/dui.rs` gives
/// them.
mod dui {
    use crate::real::host::DuiElement;
    use crate::real::layout::{Slot, Tab};

    #[derive(Default)]
    pub struct Hosted;

    impl Hosted {
        pub fn catalog(&mut self) -> &[DuiElement] {
            &[]
        }
        pub fn catalog_read(&self) -> Option<&[DuiElement]> {
            None
        }
        /// Nothing is saved for an instance (D-106), so a new one has nothing to forget.
        pub fn new_instance(&mut self, _: &str) {}
    }

    pub fn slot_id(guid: &str) -> String {
        format!("dui.{guid}")
    }

    /// Only asked of ids `slot_id` made from a catalogue, which here is empty.
    pub fn guid_of(element: &str) -> Option<&str> {
        element.strip_prefix("dui.")
    }

    pub fn slot_title(_: &Hosted, slot: &Slot) -> String {
        slot.title().to_string()
    }

    /// The name a tab shows (D-103), as the real one gives it.
    pub fn tab_title(h: &Hosted, tab: &Tab) -> String {
        if let Some(n) = &tab.name {
            return n.clone();
        }
        tab.first_element()
            .map_or_else(String::new, |e| slot_title(h, &Slot::new(e)))
    }
}
/// MOCKUP: the Album art and Now playing panes' settings (D-076) are the real app's: the layout
/// menu `edit.rs` builds adds no rows for them here and runs none of their commands.
mod panes {
    pub fn is_pane_cmd(_: u32) -> bool {
        false
    }
}

impl App {
    /// No hosted elements, so none that shows the backdrop or not (D-268).
    fn backdrop_choice(&self, _: &str) -> Option<(bool, bool)> {
        None
    }

    fn toggle_backdrop(&mut self, _: &str) {}

    fn pane_command(&mut self, _: u32) {}

    fn pane_menu_nodes(&self, _: &str) -> Vec<crate::ctxmenu::Node> {
        Vec::new()
    }
}
use edit::{BannerBtn, EditDrag};

/// MOCKUP: saved layouts, the layout file and the panes' menu (D-070 to D-072) are the real
/// `ui/layouts.rs`'s, which needs foobar2000's configuration and its dialog: here the banner asks
/// nothing, the Layouts button opens nothing and no command is one of theirs.
mod layouts {
    #[derive(Default)]
    pub struct Layouts {
        pub note: Option<String>,
    }

    impl super::App {
        pub(super) fn layouts_forget(&mut self) {}
        /// No saved layouts and no hosted instances: nothing to forget (D-106).
        pub(super) fn dui_prune(&mut self) {}
        /// The banner's name field is the real one's: "Rename tab" asks nothing here (D-103).
        pub(super) fn ask_tab_name(&mut self, _path: Vec<usize>, _i: usize) {}
        pub(super) fn layouts_accept_label(&self) -> Option<&'static str> {
            None
        }
        pub(super) fn open_layouts_menu(&mut self) {}
        pub(super) fn layouts_accept(&mut self) {}
        pub(super) fn layouts_cancel(&mut self) -> bool {
            false
        }
        pub(super) fn layouts_command(&mut self, _id: u32) -> bool {
            false
        }
        pub(super) fn name_press(&mut self, _x: f32, _y: f32, _mods: super::Mods) -> bool {
            false
        }
        pub(super) fn layouts_line(&self) -> Option<String> {
            self.lays.note.clone()
        }
    }
}

impl App {
    // Component-only form. The shared layout menu omits this entry here.
    const COLUMN_EDITOR: bool = false;
    fn open_columns(&mut self, _: Option<usize>) {}

    /// MOCKUP: the layout menu's Group by (D-059) groups the mockup's playlist; nothing is saved
    /// (the real one is `ui/plhead.rs`'s, which this fork does not take).
    pub fn set_grouping(&mut self, g: crate::playlist::view::Grouping) {
        if self.playlist.set_grouping(g) {
            self.reload_playlist();
            self.dirty = true;
        }
    }

    /// MOCKUP: the layout menu's "Hide tabs with one playlist" (D-132) only keeps its tick, as
    /// there is no tab strip to hide (the real one is `ui/pltabs.rs`'s).
    pub fn set_hide_single_tab(&mut self, on: bool) {
        self.playlists.hide_single = on;
        self.dirty = true;
    }
}

/// MOCKUP: what the shared `edit.rs` reads of the component's playlist tabs (D-037, D-132).
struct Playlists {
    hide_single: bool,
}

impl Playlists {
    fn hides_single(&self) -> bool {
        self.hide_single
    }
}

pub const STATUS_PLAYING: &str =
    "%codec% | %bitrate% kbps | %samplerate% Hz | %channels% | %playback_time%[ / %length%]";
pub const STATUS_STOPPED: &str = "Playback stopped.";
const TITLE_SCRIPT: &str = "[%artist% - ]%title%";

const TOOL_H: f32 = 46.0;
const SEEK_H: f32 = 30.0;
const STATUS_H: f32 = 26.0;
const BTN: f32 = 34.0;
/// Narrowest window: the toolbar (buttons, order, volume with its text, menu button) must fit.
pub const MIN_W: f32 = 660.0;
pub const MIN_H: f32 = 260.0;

/// What the UI asks of foobar2000. Collected during input handling and run by win.rs after the
/// app state is released, because the host may call back into the UI synchronously.
#[derive(Clone, Debug)]
pub enum Action {
    Pb(i32),
    Seek(f64),
    Volume(f32),
    Order(i32),
    Cmd(i32),
    /// Select and focus an item of the active playlist.
    PlSelect(usize),
    /// Play an item of the active playlist.
    PlPlay(usize),
    /// Make `count` items from `first` the selection, as a right press does (D-020).
    PlCtxSelect(usize, usize),
    /// Build the playlist's menu and show it at a logical point: the full one when `full`, opened
    /// by the keyboard when `keyboard`.
    CtxOpen {
        x: f32,
        y: f32,
        full: bool,
        keyboard: bool,
    },
    /// Run command `id` of the menu of generation `generation`.
    CtxRun {
        generation: u32,
        id: u32,
    },
    /// Release the menu of generation `generation` (closed without a choice).
    CtxClose(u32),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    None,
    Button(usize),
    Order,
    Volume,
    Seek,
    Menu,
    /// The playlist view (which row it is on is found from the pointer when it matters).
    Playlist,
    /// A menu bar title: the component's, matched by the shared `edit.rs`; the mockup has no
    /// menu bar, so it is never made here.
    #[allow(dead_code)]
    Title(usize),
    /// A caption button of the component's title bar, matched by the shared `edit.rs`; the
    /// mockup draws none, so it is never made here.
    #[allow(dead_code)]
    Cap(mdshared_ui::chrome::WinButton),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Order(i32),
    EditLayout,
    Preferences,
    SwitchDefault,
    Exit,
}

/// The modifier keys held at a key press (win.rs reads them with `GetKeyState`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

impl Mods {
    pub const NONE: Mods = Mods {
        shift: false,
        ctrl: false,
        alt: false,
    };
}

/// What the pointer over the window asks the system cursor to be (win.rs sets it on
/// `WM_SETCURSOR`); the splitter resize cursors are the only ones the layout adds.
///
/// MOCKUP: the shared `cursor::Cursor` in place of mdplay's three-value enum, so the playlist's
/// column edges can ask for one too; win.rs maps it to the system's `IDC_*`.
pub use mdshared_ui::cursor::Cursor;

/// A splitter being dragged: where in the tree the split is, and how far from the divider the
/// pointer grabbed it, so the divider does not jump under the pointer. `moved` says the drag found
/// a new place for it, which is what makes it worth saving.
struct SplitDrag {
    path: Vec<usize>,
    index: usize,
    dir: Dir,
    grab: f32,
    moved: bool,
    /// The tree's text when the drag began, kept while editing so the drag can be undone.
    before: Option<String>,
}

const BUTTONS: [(i32, &str); 6] = [
    (host::PB_STOP, "Stop"),
    (host::PB_PLAY, "Play"),
    (host::PB_PAUSE, "Pause"),
    (host::PB_PREV, "Previous"),
    (host::PB_NEXT, "Next"),
    (host::PB_RANDOM, "Random"),
];

#[derive(Default, Clone, PartialEq)]
struct State {
    play: PlayState,
    position: f64,
    length: f64,
    volume: f32,
    order_names: Vec<String>,
    order_active: i32,
}

struct Lay {
    buttons: [Rect; 6],
    order: Rect,
    volume: Rect,
    volume_text: Rect,
    menu: Rect,
    seek: Rect,
    time_l: Rect,
    time_r: Rect,
    main: Rect,
    status: Rect,
}

fn layout(w: f32, h: f32) -> Lay {
    // MOCKUP: everything below the menu bar row (extras::MENUBAR_H).
    let top = crate::extras::MENUBAR_H;
    let mut buttons = [Rect::default(); 6];
    let by = top + (TOOL_H - BTN) / 2.0;
    for (i, b) in buttons.iter_mut().enumerate() {
        *b = Rect::new(10.0 + i as f32 * (BTN + 2.0), by, BTN, BTN);
    }
    let order = Rect::new(
        buttons[5].right() + 16.0,
        top + (TOOL_H - 28.0) / 2.0,
        150.0,
        28.0,
    );
    // MOCKUP: the knob is a 38 px circle where the 120 px slider was.
    let volume = Rect::new(
        order.right() + 18.0,
        top + (TOOL_H - 38.0) / 2.0,
        38.0,
        38.0,
    );
    let volume_text = Rect::new(
        volume.right() + 8.0,
        top + (TOOL_H - 28.0) / 2.0,
        62.0,
        28.0,
    );
    let menu = Rect::new(w - 10.0 - BTN, by, BTN, BTN);
    let seek_y = top + TOOL_H;
    let time_l = Rect::new(14.0, seek_y, 58.0, SEEK_H);
    let time_r = Rect::new(w - 14.0 - 58.0, seek_y, 58.0, SEEK_H);
    let seek = Rect::new(
        time_l.right() + 4.0,
        seek_y,
        (time_r.x - time_l.right() - 8.0).max(10.0),
        SEEK_H,
    );
    let status = Rect::new(0.0, h - STATUS_H, w, STATUS_H);
    let main = Rect::new(
        0.0,
        top + TOOL_H + SEEK_H,
        w,
        (status.y - top - TOOL_H - SEEK_H).max(0.0),
    );
    Lay {
        buttons,
        order,
        volume,
        volume_text,
        menu,
        seek,
        time_l,
        time_r,
        main,
        status,
    }
}

/// Slider position (0..1) of a dB value: a square-root curve, so the quiet end is not crammed
/// into the first pixels of the track. -100 dB (foobar2000's mute) is the left end, 0 dB the right.
fn vol_to_t(db: f32) -> f32 {
    1.0 - (-db.clamp(-100.0, 0.0) / 100.0).sqrt()
}
fn t_to_vol(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        -100.0
    } else {
        -100.0 * (1.0 - t) * (1.0 - t)
    }
}

/// `m:ss`, or `h:mm:ss` from an hour up. Negative, NaN and infinite times read as 0:00.
pub fn fmt_time(secs: f64) -> String {
    let s = if secs.is_finite() {
        secs.max(0.0) as u64
    } else {
        0
    };
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// A time from the host that can be drawn: finite and not negative, else 0.
fn finite_time(secs: f64) -> f64 {
    if secs.is_finite() { secs.max(0.0) } else { 0.0 }
}

/// How far along the track is, 0..1; 0 when the length is zero or unknown.
fn seek_fraction(pos: f64, len: f64) -> f32 {
    if len.is_finite() && len > 0.0 {
        (finite_time(pos) / len).clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}

/// The time a seekbar position `t` (0..1) stands for; None when the length is zero or unknown.
fn seek_target(t: f64, len: f64) -> Option<f64> {
    (len.is_finite() && len > 0.0).then(|| t.clamp(0.0, 1.0) * len)
}

/// The text beside the volume slider.
fn volume_text(db: f32) -> String {
    if db <= -99.9 {
        "mute".to_string()
    } else if db > -0.05 {
        "0 dB".to_string()
    } else {
        format!("{db:.1} dB")
    }
}

/// The volume after `notches` wheel notches (2 dB each, up is louder), kept within -100..0.
fn wheel_volume(db: f32, notches: f32) -> f32 {
    (db + notches * 2.0).clamp(-100.0, 0.0)
}

/// What the playback order dropdown shows: the active order's name, or a prompt when the index
/// names none (nothing read yet, or an order that has gone).
fn order_label(names: &[String], active: i32) -> &str {
    usize::try_from(active)
        .ok()
        .and_then(|i| names.get(i))
        .map_or("Playback order", String::as_str)
}

/// The window title: the track's title formatted by foobar2000 while one plays or is paused;
/// "mdplay" when stopped or when the title came out empty.
fn window_title(track: Option<String>) -> String {
    match track {
        Some(t) if !t.is_empty() => format!("{t} [mdplay]"),
        _ => "mdplay".to_string(),
    }
}

/// Whether the seekbar and the time need a tick of their own: only while a track is playing (not
/// paused) in a window that can be seen. Every other change arrives as a foobar2000 event.
pub fn wants_tick(play: PlayState, visible: bool) -> bool {
    visible && play.playing && !play.paused
}

pub struct App {
    gfx: Gfx,
    bmp: Bitmap,
    pub scale: f32,
    w: f32,
    h: f32,
    pal: Palette,
    /// MOCKUP: the look `playlist::paint` reads (D-024); classic, the palette above, so the mockup
    /// draws what it drew before.
    skin: Skin,
    st: State,
    hover: Hit,
    pressed: Hit,
    seek_drag: Option<f64>,
    vol_drag: bool,
    /// The layout put between the toolbar and the status bar (D-014).
    lay: Layout,
    split_drag: Option<SplitDrag>,
    hover_split: Option<Splitter>,
    /// The tab under the pointer, drawn brighter than the others (D-015).
    hover_tab: Option<TabHit>,
    /// The playlist element in the layout slot named `playlist` (D-016).
    playlist: Playlist,
    /// MOCKUP: no playlists' tab strip, only its menu choice (`Playlists` above).
    playlists: Playlists,
    /// Whether the list keys go to the playlist: set by clicking or scrolling it, so a key press
    /// elsewhere keeps going to foobar2000's own shortcuts.
    playlist_keys: bool,
    menu: Option<Menu<Choice>>,
    /// The playlist's right-click menu, when one is open (D-020); at most one of `menu` and
    /// `ctx` is open.
    ctx: Option<ctxmenu::Cascade>,
    /// The generation of the menu `ctx` shows, and of the one the shim still keeps.
    ctx_gen: u32,
    /// A right press in the playlist whose release asks for the menu.
    right_armed: bool,
    /// Layout Editing Mode (D-022) and what it holds; all of it is dropped when it is left.
    editing: bool,
    /// MOCKUP: the pointer's last place in logical px, as the component keeps it, so a layout
    /// change under a still pointer finds the chip it is over again (D-055).
    last_pointer: (f32, f32),
    history: History,
    /// An element cut from the tree, waiting for a Paste.
    clipboard: Option<String>,
    clip_backdrop: Option<bool>,
    /// MOCKUP: no hosted elements (`dui` above).
    dui: dui::Hosted,
    /// The layout menu and the element it was opened on, apart from the playlist's `ctx`.
    edit_menu: Option<(ctxmenu::Cascade, String)>,
    /// The tab the layout menu was opened on (D-103), kept by the shared `edit.rs`.
    edit_tab: Option<(Vec<usize>, usize)>,
    edit_drag: Option<EditDrag>,
    confirm_reset: bool,
    edit_hover: Option<BannerBtn>,
    /// The element whose name chip the pointer is over while editing; that chip is drawn full.
    edit_chip_hover: Option<String>,
    edit_playlist_width: f32,
    edit_press: Option<BannerBtn>,
    lays: layouts::Layouts,
    status_override: Option<String>,
    status: String,
    pub title: String,
    pub pending: Vec<Action>,
    pub dirty: bool,
    /// MOCKUP: the new shared pieces and their state (extras.rs).
    pub ex: crate::extras::Extras,
    /// MOCKUP: Shift held at the last wheel message (win.rs sets it), for sideways scrolling.
    pub wheel_shift: bool,
}

impl App {
    /// MOCKUP: the component's playlist tabs and manager (D-037) are not in the mockup; the
    /// shared `edit.rs` ends a moving tab and a rename on entering Layout Editing Mode, so there
    /// is never one to end here.
    fn pls_cancel(&mut self) -> bool {
        false
    }
    fn rename_cancel(&mut self) -> bool {
        false
    }
    /// MOCKUP: the component's row drag (D-036) is not in the mockup; the shared `edit.rs` ends
    /// one on entering Layout Editing Mode, so there is never one to end here.
    fn row_drag_cancel(&mut self) -> bool {
        false
    }
    /// MOCKUP: no playlists' tab strip (D-037), so no active tab to keep in sight.
    fn reveal_active_tab(&mut self) {}
    /// MOCKUP: a file drag over the view (D-051) is the component's too; the shared `edit.rs`
    /// drops its marker when Layout Editing Mode is entered.
    fn files_drag_leave(&mut self) {}

    /// The window's places; the shared `edit.rs` asks for them by this name (the component's has a
    /// menu bar in them, the mockup's has none).
    fn geom(&self) -> Lay {
        layout(self.w, self.h)
    }

    pub fn new(scale: f32, w_px: u32, h_px: u32) -> App {
        let mut app = App {
            gfx: {
                let mut gfx = Gfx::new();
                // Keep mdplay's Swash glyphs across the toolkit's Windows default change.
                gfx.set_directwrite(false);
                gfx
            },
            bmp: Bitmap::new(1, 1),
            scale,
            w: 0.0,
            h: 0.0,
            pal: theme::palette(),
            skin: Skin::classic(),
            st: State::default(),
            hover: Hit::None,
            pressed: Hit::None,
            seek_drag: None,
            vol_drag: false,
            lay: Layout::parse_or_default(&host::layout_get()),
            split_drag: None,
            hover_split: None,
            hover_tab: None,
            playlist: Playlist::default(),
            playlists: Playlists { hide_single: true },
            playlist_keys: false,
            menu: None,
            ctx: None,
            ctx_gen: 0,
            right_armed: false,
            editing: false,
            last_pointer: edit::NO_POINTER,
            history: History::new(),
            clipboard: None,
            clip_backdrop: None,
            dui: dui::Hosted,
            edit_menu: None,
            edit_tab: None,
            edit_drag: None,
            confirm_reset: false,
            edit_hover: None,
            edit_chip_hover: None,
            edit_playlist_width: 0.0,
            edit_press: None,
            lays: layouts::Layouts::default(),
            status_override: None,
            status: STATUS_STOPPED.into(),
            title: "mdplay".into(),
            pending: Vec::new(),
            dirty: true,
            ex: crate::extras::Extras::new(host::volume_get()),
            wheel_shift: false,
        };
        app.resize(w_px, h_px, scale);
        app.refresh();
        app
    }

    pub fn resize(&mut self, w_px: u32, h_px: u32, scale: f32) {
        let (w_px, h_px) = (w_px.max(1), h_px.max(1));
        // A menu's levels were placed for the old size and scale; under a scale change their
        // logical coordinates no longer mean the same pixels (D-020).
        self.close_context();
        self.edit_menu = None;
        let rescaled = self.scale != scale;
        if rescaled {
            // The pointer stays at its device pixel while the logical place it means moves.
            let k = self.scale / scale;
            self.last_pointer = (self.last_pointer.0 * k, self.last_pointer.1 * k);
        }
        self.scale = scale;
        // A DPI change makes the next load ask for covers at the new pixel size; the thumbnails
        // already held draw scaled meanwhile (D-021 §4.4).
        self.playlist.set_scale(scale);
        self.w = w_px as f32 / scale;
        self.h = h_px as f32 / scale;
        if self.bmp.width != w_px || self.bmp.height != h_px {
            self.bmp = Bitmap::new(w_px, h_px);
        }
        // A new size or DPI moves the slot's edges and changes how many rows fit: the window the
        // view keeps no longer matches it, so it is read again here rather than left blank.
        self.reload_playlist();
        // A new size or scale moves the panes and their chips under a still pointer.
        self.edit_chip_refresh();
        self.dirty = true;
    }

    // MOCKUP: it has no modal Look form or command palette.
    fn edit_pointer_modal(&self) -> bool {
        false
    }

    pub fn bitmap(&self) -> &Bitmap {
        &self.bmp
    }

    /// The playback state as last read; win.rs uses it to decide whether the timer runs.
    pub fn play_state(&self) -> PlayState {
        self.st.play
    }

    /// The area the layout tree fills: between the seekbar row and the status bar.
    fn main_rect(&self) -> Rect {
        let m = layout(self.w, self.h).main;
        if self.editing {
            // The banner takes the top of it while the layout is being edited.
            let b = edit::BANNER_H.min(m.h);
            Rect::new(m.x, m.y + b, m.w, m.h - b)
        } else {
            m
        }
    }

    /// Replaces the tree, as a saved or edited layout will. Hover and drag belonged to the old
    /// tree and are forgotten. Nothing is saved: this is what reads a stored tree and what the
    /// shots swap trees with.
    pub fn set_layout(&mut self, tree: Layout) {
        self.lay = tree;
        self.split_drag = None;
        self.hover_split = None;
        self.hover_tab = None;
        // The panes moved under a pointer that did not: the chip it is over is found again.
        self.edit_chip_refresh();
        // The tree that just arrived may show the playlist where it was not shown before.
        self.reload_playlist();
        self.dirty = true;
    }

    /// Writes the tree to foobar2000's configuration. Only a finished change calls this: a divider
    /// drag that ended somewhere new, or a tab that was chosen; never a pointer move (D-015).
    fn save_layout(&self) {
        host::layout_set(&self.lay.to_text());
    }

    fn splitter_at(&self, x: f32, y: f32) -> Option<Splitter> {
        self.lay.solve(self.main_rect()).splitter_at(x, y)
    }

    /// The tab under a point, if any.
    fn tab_at(&self, x: f32, y: f32) -> Option<TabHit> {
        self.lay.solve(self.main_rect()).tab_at(x, y)
    }

    /// Chooses a tab: the tree's active index moves, the window repaints and the new tree is saved.
    /// A click on the tab that already shows changes nothing and writes nothing.
    fn activate_tab(&mut self, hit: &TabHit) {
        if self.lay.set_active(&hit.path, hit.index) {
            self.dirty = true;
            self.hover_tab = Some(hit.clone());
            // The slot that just came to the front may be the playlist, which was not drawn a
            // moment ago: its rows are read now rather than on the next foobar2000 event.
            if self.reload_playlist() {
                self.dirty = true;
            }
            self.save_layout();
        }
    }

    /// The area the playlist view is drawn in: the slot named `playlist`, if the layout has one.
    pub(crate) fn playlist_rect(&self) -> Option<Rect> {
        self.edit_element(playlist::ELEMENT).map(|(r, band)| {
            if band {
                crate::layout::dock::slot_body(r)
            } else {
                r
            }
        })
    }

    /// Reads the playlist rows the view shows now; true when something drawn changed.
    fn reload_playlist(&mut self) -> bool {
        let rect = self.playlist_rect();
        if self.ex.sections_mode
            && let Some(r) = rect
        {
            self.ex.sections.set_rect(r);
        }
        let bar_held = self.playlist.scrollbar_held();
        let changed = self.playlist.load(rect);
        if bar_held && !self.playlist.scrollbar_held() {
            self.pressed = Hit::None;
        }
        changed
    }

    /// What the cursor should be where the pointer is: a splitter says how it moves (win.rs
    /// sets it on `WM_SETCURSOR`, so a still pointer costs nothing).
    pub fn cursor(&self) -> Cursor {
        let dir = self
            .split_drag
            .as_ref()
            .map(|d| d.dir)
            .or_else(|| self.hover_split.as_ref().map(|s| s.dir));
        let split = dir.map(|d| match d {
            Dir::H => Cursor::ResizeEw,
            Dir::V => Cursor::ResizeNs,
        });
        // MOCKUP: the held thing first, then what the pointer is over.
        let knob = self.ex.knob.dragging().then_some(Cursor::ResizeNs);
        let list = (self.ex.sections_mode && self.hover == Hit::Playlist)
            .then(|| self.ex.sections.cursor())
            .flatten();
        mdshared_ui::cursor::pick([knob, split, list])
    }

    /// The status bar text: foobar2000's override while it has one, else ours.
    fn status_text(&self) -> &str {
        self.status_override.as_deref().unwrap_or(&self.status)
    }

    pub fn set_status_override(&mut self, text: Option<String>) {
        self.status_override = text;
        self.dirty = true;
    }

    /// Re-reads everything from foobar2000 (called on events and on the timer). Sets `dirty` when
    /// something visible changed.
    pub fn refresh(&mut self) {
        let play = host::pb_state();
        let order_active = host::order_get();
        // The order list rarely changes; re-read it only when it is empty or the active order moved.
        let order_names = if self.st.order_names.is_empty()
            || self.menu.is_none() && self.st.order_active != order_active
        {
            host::order_names()
        } else {
            self.st.order_names.clone()
        };
        let mut st = State {
            play,
            position: if play.playing {
                finite_time(host::pb_position())
            } else {
                0.0
            },
            length: if play.playing {
                finite_time(host::pb_length())
            } else {
                0.0
            },
            volume: host::volume_get(),
            order_names,
            order_active,
        };
        if self.seek_drag.is_some() {
            st.position = self.st.position;
        }
        if st != self.st {
            self.st = st;
            self.dirty = true;
        }
        // MOCKUP: the knob and the seek bar follow foobar2000's state.
        self.ex.sync_volume(self.st.volume);
        self.ex
            .sync_seek(self.seek_drag.unwrap_or(self.st.position));
        let status = if play.playing {
            host::format_playing(STATUS_PLAYING).unwrap_or_default()
        } else {
            STATUS_STOPPED.to_string()
        };
        if status != self.status {
            self.status = status;
            self.dirty = true;
        }
        self.title = window_title(
            play.playing
                .then(|| host::format_playing(TITLE_SCRIPT))
                .flatten(),
        );
        if self.reload_playlist() {
            self.dirty = true;
        }
    }

    /// foobar2000's events: re-read everything. A change to the active playlist's items also drops
    /// the formatted cells and the groups, so edited metadata shows; a selection or focus change
    /// keeps them; the groups being ready re-reads the groups alone. `value` is the event's own:
    /// for a playlist change, 1 says only the items' info changed (a tag or statistics write), and
    /// the open right-click menu stays then, as a native one would (D-020).
    pub fn event(&mut self, kind: i32, value: f64) {
        let mut art_dirty = false;
        if self.ctx.is_some() {
            match kind {
                // The menu describes a selection that is gone: its commands would act on another.
                host::EV_SELECTION => self.close_context(),
                host::EV_PLAYLIST if value != host::EV_PLAYLIST_INFO => self.close_context(),
                _ => {}
            }
        }
        match kind {
            host::EV_PLAYLIST => {
                if value != host::EV_PLAYLIST_INFO {
                    self.dirty |= self.playlist.discard_group_map();
                }
                if value != host::EV_PLAYLIST_INFO && self.playlist.scrollbar_cancel_hold() {
                    self.pressed = Hit::None;
                    self.dirty = true;
                }
                self.playlist.invalidate();
            }
            // Selection and focus moved; the rows on screen are re-read, not re-formatted.
            host::EV_SELECTION if value != host::EV_SELECTION_FOCUS => {
                self.dirty |= self.playlist.selection_changed();
            }
            // A build off the main thread finished: the groups are read, the cells are kept.
            host::EV_GROUPS => self.playlist.groups_changed(),
            // Art jobs finished: install what is ready. Nothing is asked for here; a lost event
            // costs one load, not a thumbnail (D-021 §4.4).
            host::EV_ART => art_dirty = self.playlist.art_finished(self.playlist_rect()),
            _ => {}
        }
        self.refresh();
        if art_dirty {
            self.dirty = true;
        }
    }

    // ---- painting ----

    pub fn paint(&mut self) {
        let lay = layout(self.w, self.h);
        let pal = self.pal;
        let skin = self.skin;
        let st = self.st.clone();
        let (hover, pressed) = (self.hover, self.pressed);
        let seek_pos = self.seek_drag.unwrap_or(st.position);
        let status = self.status_text().to_string();
        let (w, h) = (self.w, self.h);
        let kind = self.menu_kind();
        let edit_view = self.edit_view();
        let main = self.main_rect();
        // MOCKUP: one clock for the frame; the new pieces draw in mdplay's palette, or with the
        // cover's accent when that is on (View > Accent from album art).
        let now = std::time::Instant::now();
        self.ex.begin_frame(now);
        let xpal = self.ex.palette(&pal);
        let top = crate::extras::MENUBAR_H;
        let playing_item = usize::try_from(host::pl_playing()).ok();
        let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);

        p.fill(Rect::new(0.0, 0.0, w, h), BG);
        // MOCKUP: the bars' ground, lit from above with View > Depth (style.rs).
        style::fill_bar(&mut p, Rect::new(0.0, 0.0, w, top + TOOL_H + SEEK_H));
        p.fill(
            Rect::new(
                0.0,
                top + TOOL_H + SEEK_H - 1.0 / self.scale,
                w,
                1.0 / self.scale,
            ),
            LINE,
        );
        self.ex.paint_menubar(&mut p, w, true);

        // Transport buttons.
        for (i, r) in lay.buttons.iter().enumerate() {
            let state = hit_state(hover, pressed, Hit::Button(i));
            if state > 0 {
                // MOCKUP: the style's radius, raised or pressed in with depth.
                style::button(&mut p, *r, state == 2);
            }
            let on = (i == 1 && st.play.playing && !st.play.paused) || (i == 2 && st.play.paused);
            let enabled = match i {
                0 | 2 => st.play.playing,
                _ => true,
            };
            let col = if on {
                ACCENT
            } else if enabled {
                TEXT
            } else {
                mix(TEXT, BAR, 0.65)
            };
            transport_icon(&mut p, i, r.cx(), r.cy(), col);
        }

        // Playback order dropdown.
        let state = hit_state(hover, pressed, Hit::Order);
        let open = kind == Some(MenuKind::Order);
        let fill = if open || state == 2 {
            PRESS
        } else if state == 1 {
            HOVER
        } else {
            pal.field
        };
        // MOCKUP: the style's radius, sunk into the bar with depth.
        style::field(&mut p, lay.order, fill, if open { ACCENT } else { LINE });
        let label = order_label(&st.order_names, st.order_active);
        p.text(
            Face::Ui,
            13.0,
            lay.order.x + 10.0,
            lay.order.cy(),
            label,
            TEXT,
            lay.order.w - 36.0,
        );
        p.icon(
            glyph::DOWN,
            14.0,
            lay.order.right() - 15.0,
            lay.order.cy(),
            MUTED,
        );

        // Volume. MOCKUP: the shared knob, turned by a vertical drag, in place of the slider.
        self.ex
            .draw_knob(&mut p, &xpal, lay.volume, hover == Hit::Volume);
        let vtxt = volume_text(st.volume);
        p.text(
            Face::Ui,
            12.0,
            lay.volume_text.x,
            lay.volume_text.cy(),
            &vtxt,
            MUTED,
            lay.volume_text.w,
        );

        // Menu button.
        let state = hit_state(hover, pressed, Hit::Menu);
        let open = kind == Some(MenuKind::Main);
        if state > 0 || open {
            // MOCKUP: the style's radius, raised or pressed in with depth.
            style::button(&mut p, lay.menu, state == 2 || open);
        }
        p.icon(HAMBURGER, 18.0, lay.menu.cx(), lay.menu.cy(), TEXT);

        // Seekbar with times.
        let len = st.length.max(0.0);
        let frac = seek_fraction(seek_pos, len);
        p.text(
            Face::Ui,
            12.0,
            lay.time_l.x,
            lay.time_l.cy(),
            &fmt_time(if st.play.playing { seek_pos } else { 0.0 }),
            MUTED,
            lay.time_l.w,
        );
        if st.play.playing && len > 0.0 {
            p.text_right(
                Face::Ui,
                12.0,
                lay.time_r.right(),
                lay.time_r.cy(),
                &fmt_time(len),
                MUTED,
            );
        }
        let active = hover == Hit::Seek || self.seek_drag.is_some();
        let seekable = st.play.playing && len > 0.0;
        // MOCKUP: the shared seek bar, its chapters cut through the track, instead of mdplay's.
        let _ = frac;
        self.ex.draw_seek(&mut p, &xpal, lay.seek, active, seekable);

        // The layout area: splits, tab stacks and element slots, then the divider a pointer is
        // over (or dragging) drawn brighter on top (D-014).
        let solved = self.lay.solve(main);
        let mut cx = Elements {
            editing: self.editing,
            pl: &self.playlist,
            pal: &pal,
            skin: &skin,
            ex: &mut self.ex,
            xpal: &xpal,
            now,
            playing: playing_item,
        };
        paint_layout(
            &mut p,
            self.lay.root(),
            &solved,
            &mut Vec::new(),
            self.hover_tab.as_ref(),
            &mut cx,
        );
        if let Some(mark) = &self.hover_split
            && let Some(r) = solved.splitter(&mark.path, mark.index)
        {
            p.fill(divider_highlight(mark.dir, r), ACCENT);
        }
        // MOCKUP: with depth, the bars cast a shadow on the panes.
        style::cast(&mut p, 0.0, w, main.y, false);
        style::cast(&mut p, 0.0, w, lay.status.y, true);
        if let Some(v) = &edit_view {
            edit::paint_edit(
                &mut p,
                v,
                &pal,
                0.0,
                style::radius().min(style::menu_look().radius),
            );
        }

        // Status bar.
        style::fill_bar(&mut p, lay.status);
        p.fill(Rect::new(0.0, lay.status.y, w, 1.0 / self.scale), LINE);
        p.text(
            Face::Ui,
            12.0,
            10.0,
            lay.status.cy() + 0.5,
            &status,
            MUTED,
            w - 20.0,
        );

        // Popup menu last, over everything.
        // MOCKUP: the toolbar's menus hang flush from their control and are joined to it
        // (style.rs), in the style's look.
        if let Some(menu) = &mut self.menu {
            let tab = match kind {
                Some(MenuKind::Order) => Some(lay.order),
                Some(MenuKind::Main) => Some(lay.menu),
                _ => None,
            };
            if let Some(t) = tab {
                style::join_under(&mut p, &pal, t);
            }
            menu.set_look(style::menu_look());
            menu.draw(&mut p, &pal, w, h);
            if let Some(t) = tab
                && style::join_over(&mut p, &pal, t, menu.rect())
            {
                if kind == Some(MenuKind::Order) {
                    p.text(Face::Ui, 13.0, t.x + 10.0, t.cy(), label, TEXT, t.w - 36.0);
                    p.icon(glyph::UP, 14.0, t.right() - 15.0, t.cy(), MUTED);
                } else {
                    p.icon(HAMBURGER, 18.0, t.cx(), t.cy(), TEXT);
                }
            }
        }
        // The playlist's menu over that: its levels are stacked beside each other.
        // MOCKUP: mdplay's own cascade (forked in ctxmenu.rs) makes each level in the style's look.
        if let Some(ctx) = &mut self.ctx {
            ctx.draw(&mut p, &pal, Rect::new(0.0, 0.0, w, h));
        }
        if let Some((menu, _)) = &mut self.edit_menu {
            menu.draw(&mut p, &pal, Rect::new(0.0, 0.0, w, h));
        }
        // MOCKUP: the seek bar's tooltip, then the menu bar's cascade, over everything.
        if self.menu.is_none() && self.ctx.is_none() {
            self.ex.draw_seek_tip(&mut p, &pal, lay.seek, w, h);
        }
        self.ex
            .draw_bar_menu(&mut p, &pal, Rect::new(0.0, 0.0, w, h));
        self.ex.end_frame();
        let ms = now.elapsed().as_secs_f64() * 1000.0;
        self.ex.paint_ms = if self.ex.paint_ms == 0.0 {
            ms
        } else {
            self.ex.paint_ms * 0.9 + ms * 0.1
        };
        self.dirty = false;
    }

    /// MOCKUP: the window's frame timer fired: take the audio that "arrived" and move the menu
    /// bar's hover delay on. Asks for a paint only while something moves.
    pub fn frame(&mut self) {
        let now = std::time::Instant::now();
        if self.playlist.scrollbar_tick(self.playlist_rect(), now) {
            self.reload_playlist();
            self.dirty = true;
        }
        if let Some((_, c)) = &mut self.ex.bar
            && c.tick(now)
        {
            self.dirty = true;
        }
        if self
            .ex
            .next_wake(now)
            .is_some_and(|t| t <= now + std::time::Duration::from_millis(2))
        {
            self.dirty = true;
        }
    }

    #[cfg(test)]
    pub(crate) fn scrollbar_deadline_for_test(&self) -> Option<std::time::Instant> {
        self.playlist.scrollbar_deadline()
    }

    /// MOCKUP: when the window must wake for something that moves; None lets it sleep.
    pub fn next_wake(&self) -> Option<std::time::Instant> {
        self.ex
            .next_wake(std::time::Instant::now())
            .into_iter()
            .chain(self.playlist.scrollbar_deadline())
            .min()
    }

    fn menu_kind(&self) -> Option<MenuKind> {
        let m = self.menu.as_ref()?;
        Some(
            if m.items.iter().any(|i| matches!(i.id, Choice::Order(_))) {
                MenuKind::Order
            } else {
                MenuKind::Main
            },
        )
    }

    // ---- input ----

    fn hit(&self, x: f32, y: f32) -> Hit {
        let lay = layout(self.w, self.h);
        if let Some(i) = lay.buttons.iter().position(|r| r.contains(x, y)) {
            return Hit::Button(i);
        }
        if lay.order.contains(x, y) {
            Hit::Order
        } else if lay.volume.contains(x, y) {
            Hit::Volume
        } else if lay.menu.contains(x, y) {
            Hit::Menu
        } else if lay.seek.contains(x, y) {
            Hit::Seek
        } else if self.playlist_rect().is_some_and(|r| r.contains(x, y)) {
            Hit::Playlist
        } else {
            Hit::None
        }
    }

    /// Abandons any drag or press in progress (capture lost, button no longer down).
    pub fn cancel_drag(&mut self) {
        let had_drag = self.edit_drag.is_some()
            || self.split_drag.is_some()
            || self.vol_drag
            || self.seek_drag.is_some()
            || self.playlist.scrollbar_held();
        if self.playlist.scrollbar_held() || self.pressed == Hit::Playlist {
            self.dirty |= self.playlist.scrollbar_cancel();
        }
        self.ex.knob.release();
        // A right button released where no capture brings its up (outside the window) opens
        // nothing later.
        self.right_armed = false;
        if self.edit_drag.take().is_some() || self.edit_press.take().is_some() {
            self.dirty = true;
        }
        if self.vol_drag || self.seek_drag.is_some() || self.pressed != Hit::None {
            self.vol_drag = false;
            self.seek_drag = None;
            self.pressed = Hit::None;
            self.dirty = true;
        }
        // A scrollbar drag ends where it is; the rows it scrolled to stay.

        // A splitter drag that visibly moved the divider keeps the sizes it reached and is saved
        // here: a lost capture (Alt+Tab, another window grabbing the mouse) is not an undo, and a
        // divider that stays where it was dragged is a change the next start must show.
        if let Some(drag) = self.split_drag.take() {
            self.hover_split = None;
            self.dirty = true;
            self.finish_split_drag(drag);
        }
        if had_drag {
            self.edit_chip_refresh();
        }
    }

    /// A divider drag is over: a drag that found a new place for the divider is saved, and while
    /// editing the tree from before it is what Undo brings back.
    fn finish_split_drag(&mut self, drag: SplitDrag) {
        if !drag.moved {
            return;
        }
        match drag.before {
            // A divider dragged back to where it began changed nothing: no undo step, no write.
            Some(before) => {
                if before != self.lay.to_text() {
                    self.history.record(before);
                    self.save_layout();
                }
            }
            None => self.save_layout(),
        }
    }

    /// Drops a divider drag in progress and puts the tree back as it was when the drag began,
    /// recording and saving nothing (Esc, and leaving the mode).
    fn abort_split_drag(&mut self) -> bool {
        let Some(drag) = self.split_drag.take() else {
            return false;
        };
        if let Some(tree) = drag.before.as_deref().and_then(Layout::parse) {
            self.lay = tree;
            self.reload_playlist();
        }
        self.hover_split = None;
        self.dirty = true;
        // The tree went back: the chip under the still pointer may be another one.
        self.edit_chip_refresh();
        true
    }

    /// `left_down`: the message said the left button is held (MK_LBUTTON). A move without it
    /// means the button-up was missed (capture lost), so no drag may continue.
    pub fn mouse_move(&mut self, px: i32, py: i32, left_down: bool) {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        // The last place, so a layout change under a still pointer finds the chip it is over.
        self.last_pointer = (x, y);
        // A move without the left button means a left button-up was missed. While a right press is
        // waiting for its release there is no left press to abandon, and the jitter between the two
        // messages must not cancel the menu the release asks for (D-020).
        if !left_down && !self.right_armed {
            self.cancel_drag();
        }
        // MOCKUP: an open menu bar menu takes the pointer; over the bar it moves between titles.
        if self.ex.bar.is_some() {
            let st = self.bar_state();
            if self.ex.bar_track(x, y, &st) {
                self.dirty = true;
            }
            if let Some((_, c)) = &mut self.ex.bar
                && c.pointer(x, y, std::time::Instant::now())
            {
                self.dirty = true;
            }
            return;
        }
        if self.edit_menu.is_some() {
            self.edit_menu_pointer(x, y);
            return;
        }
        if let Some(ctx) = &mut self.ctx {
            if ctx.pointer(x, y) {
                self.dirty = true;
            }
            return;
        }
        if let Some(menu) = &mut self.menu {
            if menu.pointer(x, y) {
                self.dirty = true;
            }
            return;
        }
        if self.edit_drag.is_some() {
            self.edit_drag_move(x, y);
            return;
        }
        if self.split_drag.is_some() {
            self.drag_splitter(x, y);
            return;
        }
        let lay = layout(self.w, self.h);
        if self.ex.knob.dragging() {
            if self.ex.knob.drag(x, y, false) {
                let db = self.ex.knob_db();
                self.st.volume = db;
                self.pending.push(Action::Volume(db));
                self.dirty = true;
            }
            return;
        }
        // MOCKUP: the playlist built on `sections` takes its own moves (hover, column edges,
        // scrollbar drags).
        if self.ex.sections_mode
            && (self.pressed == Hit::Playlist
                || self.playlist_rect().is_some_and(|r| r.contains(x, y)))
        {
            if self.ex.sections.mouse_move(x, y, left_down) {
                self.dirty = true;
            }
            if self.pressed == Hit::Playlist {
                return;
            }
        }
        if self.seek_drag.is_some() {
            self.seek_drag = self.seek_pos_at(&lay, x);
            self.dirty = true;
            return;
        }
        if self.playlist.scrollbar_held() {
            let out = self.playlist.scrollbar_move(self.playlist_rect(), x, y);
            if out.scrolled {
                self.reload_playlist();
            }
            self.dirty |= out.changed;
            return;
        }
        if self.editing {
            self.edit_hover_update(x, y);
        }
        let h = self.hit(x, y);
        if h == Hit::Playlist && !left_down && !self.ex.sections_mode {
            self.dirty |= self
                .playlist
                .scrollbar_move(self.playlist_rect(), x, y)
                .changed;
        } else {
            self.dirty |= self.playlist.scrollbar_leave();
        }
        // An element is drawn under the divider's grab band too, so a divider can still be taken
        // hold of where the playlist reaches it.
        let split = if (h == Hit::None || h == Hit::Playlist) && self.main_rect().contains(x, y) {
            self.splitter_at(x, y)
        } else {
            None
        };
        let tab = if h == Hit::None && split.is_none() {
            self.tab_at(x, y)
        } else {
            None
        };
        // Repaint only when what is under the pointer actually changed (D-011): moving inside a
        // panel, along the same divider or across the same tab asks for nothing.
        // MOCKUP: the seek bar's tooltip follows the pointer.
        let tip = (h == Hit::Seek && self.st.play.playing).then_some(x);
        if tip != self.ex.seek_hover {
            self.ex.seek_hover = tip;
            self.dirty = true;
        }
        if h != self.hover || split != self.hover_split || tab != self.hover_tab {
            self.hover = h;
            self.hover_split = split;
            self.hover_tab = tab;
            self.dirty = true;
        }
    }

    pub fn mouse_leave(&mut self) {
        self.dirty |= self.playlist.scrollbar_leave();
        self.right_armed = false;
        // The pointer is gone: a layout change now can find no chip under it.
        self.last_pointer = edit::NO_POINTER;
        if self.ex.seek_hover.take().is_some() {
            self.dirty = true;
        }
        if self.ex.sections.mouse_leave() {
            self.dirty = true;
        }
        if self.edit_hover.take().is_some() {
            self.dirty = true;
        }
        if self.edit_chip_hover.take().is_some() {
            self.dirty = true;
        }
        if let Some((menu, _)) = &mut self.edit_menu {
            if menu.leave() {
                self.dirty = true;
            }
            return;
        }
        if let Some(ctx) = &mut self.ctx {
            if ctx.leave() {
                self.dirty = true;
            }
            return;
        }
        if self.hover != Hit::None || self.hover_split.is_some() || self.hover_tab.is_some() {
            self.hover = Hit::None;
            self.hover_split = None;
            self.hover_tab = None;
            self.dirty = true;
        }
    }

    pub fn mouse_down(&mut self, px: i32, py: i32) {
        self.dirty |= self.playlist.scrollbar_cancel();
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        self.last_pointer = (x, y);
        self.right_armed = false;
        // MOCKUP: the menu bar. A press on its own title closes it; outside the menus closes it
        // and does nothing else; inside, the release chooses.
        if let Some((open, c)) = &self.ex.bar {
            let on_title = crate::extras::Extras::titles(None, 0.0)
                .iter()
                .position(|r| r.contains(x, y));
            if on_title == Some(*open) || (on_title.is_none() && !c.contains(x, y)) {
                self.ex.bar = None;
            }
            self.dirty = true;
            return;
        }
        // MOCKUP: the menu bar's titles are hit apart from `Hit` (edit.rs matches every kind).
        if let Some(i) = crate::extras::Extras::titles(None, 0.0)
            .iter()
            .position(|r| r.contains(x, y))
        {
            self.menu = None;
            self.close_context();
            let st = self.bar_state();
            self.ex.open_bar(i, &st);
            self.dirty = true;
            return;
        }
        if self.edit_menu.is_some() {
            self.edit_menu_press(x, y);
            return;
        }
        if let Some(ctx) = &mut self.ctx {
            // A press inside the menu is the menu's; anywhere else it closes the menu and nothing
            // else (as a press outside mdplay's other popups behaves).
            if !ctx.press(x, y) {
                self.close_context();
            }
            self.dirty = true;
            return;
        }
        if let Some(menu) = &mut self.menu {
            menu.pointer(x, y);
            if !menu.contains(x, y) {
                self.close_menu();
            }
            self.dirty = true;
            return;
        }
        if self.editing && self.edit_mouse_down(x, y, Mods::default()) {
            return;
        }
        let lay = layout(self.w, self.h);
        let main = self.main_rect();
        let solved = self.lay.solve(main);
        let splitter = if main.contains(x, y) {
            solved.splitter_at(x, y)
        } else {
            None
        };
        if let Some(sp) = splitter {
            let pointer = match sp.dir {
                Dir::H => x,
                Dir::V => y,
            };
            // The divider's left/top edge is where the child before it ends, which is the
            // origin `set_boundary` sizes from; measuring the grab from the centre would
            // shift the divider by half a pixel as the drag starts.
            let boundary = match sp.dir {
                Dir::H => sp.rect.x,
                Dir::V => sp.rect.y,
            };
            self.split_drag = Some(SplitDrag {
                path: sp.path.clone(),
                index: sp.index,
                dir: sp.dir,
                grab: pointer - boundary,
                moved: false,
                before: self.editing.then(|| self.lay.to_text()),
            });
            self.hover_split = Some(sp);
            self.hover_tab = None;
            self.pressed = Hit::None;
            self.dirty = true;
            return;
        }
        let h = self.hit(x, y);
        if h != Hit::Playlist {
            self.playlist_keys = false;
        }
        if h == Hit::None {
            // A tab takes the press: it shows its own slot from then on (nothing to drag, and
            // the click is complete on the press, as a tab strip behaves elsewhere).
            if let Some(tab) = solved.tab_at(x, y) {
                self.activate_tab(&tab);
                self.pressed = Hit::None;
                return;
            }
        }
        self.pressed = h;
        match h {
            Hit::Playlist if self.ex.sections_mode => {
                self.ex.sections.mouse_down(x, y);
            }
            Hit::Playlist => {
                self.playlist_keys = true;
                if let Some(r) = self.playlist_rect() {
                    let out = self
                        .playlist
                        .scrollbar_press(r, x, y, std::time::Instant::now());
                    if out.scrolled {
                        self.reload_playlist();
                    } else if !out.over
                        && let Some(header) = self.playlist.disclosure_at(r, x, y)
                    {
                        self.pressed = Hit::None;
                        self.playlist.toggle_header(header);
                        self.reload_playlist();
                    } else if !out.over
                        && let Some(row) = self.playlist.row_at(r, x, y)
                    {
                        self.select_row(row);
                    }
                }
            }
            Hit::Volume => {
                self.vol_drag = self.ex.knob.press(lay.volume, x, y);
            }
            Hit::Seek if self.st.play.playing && self.st.play.seekable => {
                self.seek_drag = self.seek_pos_at(&lay, x);
            }
            _ => {}
        }
        self.dirty = true;
    }

    /// A double click: the second press (which selects as any click does), then play the row.
    pub fn double_click(&mut self, px: i32, py: i32) {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        if !self.editing
            && !self.popup_open()
            && self
                .playlist_rect()
                .is_some_and(|r| self.playlist.disclosure_at(r, x, y).is_some())
        {
            return;
        }
        self.mouse_down(px, py);
        if self.editing {
            return;
        }
        if self.pressed != Hit::Playlist {
            // MOCKUP: a double click on the knob puts it back at 0 dB.
            if self.pressed == Hit::Volume && self.ex.knob.reset() {
                let db = self.ex.knob_db();
                self.st.volume = db;
                self.pending.push(Action::Volume(db));
                self.dirty = true;
            }
            return;
        }
        if self.ex.sections_mode {
            if let Some(item) = self.ex.sections.double_click(x, y) {
                self.pending.push(Action::PlPlay(item));
            }
            self.dirty = true;
            return;
        }
        let Some(r) = self.playlist_rect() else {
            return;
        };
        // The scrollbar is not a row: a double click on it scrolls, it does not play.
        if self.playlist.on_scrollbar(r, x, y) {
            return;
        }
        if let Some(row) = self.playlist.row_at(r, x, y) {
            // The press above already selected it; this is the second click's own act.
            self.pending.push(Action::PlPlay(row));
            self.dirty = true;
        }
    }

    /// Selects one playlist row here and now, and asks foobar2000 to match.
    fn select_row(&mut self, row: usize) {
        self.playlist.mark_selected(row);
        self.pending.push(Action::PlSelect(row));
        self.dirty = true;
    }

    pub fn mouse_up(&mut self, px: i32, py: i32) {
        self.last_pointer = (px as f32 / self.scale, py as f32 / self.scale);
        self.release(px, py);
        self.edit_chip_refresh();
    }

    fn release(&mut self, px: i32, py: i32) {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        // MOCKUP: a release inside the menu bar's menus chooses.
        if self.ex.bar.as_ref().is_some_and(|(_, c)| c.contains(x, y)) {
            let o = self.ex.bar.as_mut().map(|(_, c)| c.click(x, y));
            if let Some(cmd) = o.and_then(|o| self.ex.bar_outcome(o)) {
                self.run_bar(cmd);
            }
            self.dirty = true;
            return;
        }
        if self.ex.knob.release() {
            self.vol_drag = false;
            self.pressed = Hit::None;
            self.dirty = true;
            return;
        }
        if self.ex.sections_mode && self.pressed == Hit::Playlist {
            self.ex.sections.mouse_up(x, y);
            self.pressed = Hit::None;
            self.dirty = true;
            return;
        }
        if self.edit_menu.is_some() {
            self.edit_menu_release(x, y);
            return;
        }
        if self.ctx.is_some() {
            // A click chooses, as a right-button release does in a native menu.
            let pick = self.ctx.as_mut().map(|c| c.release(x, y));
            match pick {
                Some(ctxmenu::Pick::Run(id)) => self.choose_context(id),
                Some(ctxmenu::Pick::Changed) => self.dirty = true,
                _ => {}
            }
            return;
        }
        if self.menu.is_some() {
            if let Some(menu) = &mut self.menu {
                menu.pointer(x, y);
            }
            if let Some(c) = self
                .menu
                .as_ref()
                .filter(|m| m.contains(x, y))
                .and_then(|m| m.chosen())
            {
                self.close_menu();
                self.choose(c);
            }
            return;
        }
        if let Some(drag) = self.split_drag.take() {
            self.hover_split = self.splitter_at(x, y);
            self.hover_tab = None;
            self.dirty = true;
            // The tree is written when the drag ends, and only when it ended somewhere new.
            self.finish_split_drag(drag);
            return;
        }
        if self.editing && self.edit_mouse_up(x, y) {
            return;
        }
        if (self.playlist.scrollbar_held() || self.pressed == Hit::Playlist)
            && self.playlist.scrollbar_release(self.playlist_rect(), x, y)
        {
            self.pressed = Hit::None;
            self.dirty = true;
            return;
        }
        let pressed = std::mem::replace(&mut self.pressed, Hit::None);
        self.vol_drag = false;
        if let Some(pos) = self.seek_drag.take() {
            self.pending.push(Action::Seek(pos));
            self.st.position = pos;
        } else if pressed != Hit::None && pressed == self.hit(x, y) {
            let lay = layout(self.w, self.h);
            match pressed {
                Hit::Button(i) => self.pending.push(Action::Pb(BUTTONS[i].0)),
                Hit::Order => self.open_order_menu(&lay),
                Hit::Menu => self.open_main_menu(&lay),
                _ => {}
            }
        }
        self.dirty = true;
    }

    /// Moves the dragged divider to the pointer, keeping both neighbours at their minimums.
    /// Nothing is asked for a repaint while the pointer stays clamped against one.
    fn drag_splitter(&mut self, x: f32, y: f32) {
        let Some(drag) = self.split_drag.as_ref() else {
            return;
        };
        let (path, index, dir, grab) = (drag.path.clone(), drag.index, drag.dir, drag.grab);
        let solved = self.lay.solve(self.main_rect());
        let Some(node) = solved.find(&path) else {
            return;
        };
        let SolvedKind::Split { children, .. } = &node.kind else {
            return;
        };
        let Some(a) = children.get(index) else {
            return;
        };
        if children.get(index + 1).is_none() {
            return;
        }
        let pointer = match dir {
            Dir::H => x,
            Dir::V => y,
        };
        let start = match dir {
            Dir::H => a.rect.x,
            Dir::V => a.rect.y,
        };
        let avail: f32 = children
            .iter()
            .map(|c| match dir {
                Dir::H => c.rect.w,
                Dir::V => c.rect.h,
            })
            .sum();
        let Some(split) = self.lay.split_mut(&path) else {
            return;
        };
        // a's new extent in px; `b` is whatever the pair leaves.
        if split.set_boundary(index, pointer - grab - start, avail)
            && let Some(drag) = self.split_drag.as_mut()
        {
            drag.moved = true;
            self.dirty = true;
            // The playlist's slot may have changed size: a divider drag queues no action, so
            // nothing else reads the rows it now shows (or clamps its scroll) until an event.
            self.reload_playlist();
        }
    }

    pub fn wheel(&mut self, px: i32, py: i32, notches: f32) {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        if let Some((_, c)) = &mut self.ex.bar {
            if c.wheel(x, y, notches) {
                self.dirty = true;
            }
            return;
        }
        if self.ex.sections_mode
            && self.menu.is_none()
            && self.ctx.is_none()
            && self.playlist_rect().is_some_and(|r| r.contains(x, y))
        {
            if self
                .ex
                .sections
                .wheel(x, y, notches, self.wheel_shift, false)
            {
                self.dirty = true;
            }
            return;
        }
        if let Some((menu, _)) = &mut self.edit_menu {
            if menu.wheel(x, y, notches) {
                self.dirty = true;
            }
            return;
        }
        if let Some(ctx) = &mut self.ctx {
            if ctx.wheel(x, y, notches) {
                self.dirty = true;
            }
            return;
        }
        if self.menu.is_some() {
            if let Some(m) = &mut self.menu
                && m.scrolls()
                && m.scroll_by(-notches * 32.0)
            {
                self.dirty = true;
            }
            return;
        }
        if self.hit(x, y) == Hit::Volume {
            let db = wheel_volume(self.st.volume, notches);
            self.st.volume = db;
            self.pending.push(Action::Volume(db));
            self.dirty = true;
        } else if let Some(r) = self.playlist_rect()
            && r.contains(x, y)
        {
            // The wheel scrolls the rows; a notch moves three of them.
            self.playlist.interrupt_track_repeat();
            if self.playlist.scroll_by(-notches * playlist::WHEEL_ROWS, r) {
                self.playlist_keys = true;
                self.reload_playlist();
                self.dirty = true;
            }
        }
    }

    /// A key press the window did not get from the menu: returns true if consumed here. `mods`
    /// is the modifier state at the press; the list keys take only a bare key, so Shift, Ctrl
    /// and Alt combinations stay foobar2000's shortcuts.
    pub fn key_down(&mut self, vk: u32, mods: Mods) -> bool {
        const VK_ESCAPE: u32 = 0x1B;
        const VK_RETURN: u32 = 0x0D;
        const VK_UP: u32 = 0x26;
        const VK_DOWN: u32 = 0x28;
        // MOCKUP: the menu bar's keys; F10 opens it as Windows menu bars do.
        if self.ex.bar.is_some() {
            let key = match vk {
                VK_ESCAPE => Some(mdshared_ui::keys::KeyName::Escape),
                VK_RETURN => Some(mdshared_ui::keys::KeyName::Enter),
                VK_UP => Some(mdshared_ui::keys::KeyName::Up),
                VK_DOWN => Some(mdshared_ui::keys::KeyName::Down),
                0x25 => Some(mdshared_ui::keys::KeyName::Left),
                0x27 => Some(mdshared_ui::keys::KeyName::Right),
                _ => None,
            };
            if let Some(k) = key {
                let o = self.ex.bar.as_mut().map(|(_, c)| c.key(&k));
                if let Some(cmd) = o.and_then(|o| self.ex.bar_outcome(o)) {
                    self.run_bar(cmd);
                }
                self.dirty = true;
            }
            return true;
        }
        if vk == 0x79 && mods == Mods::NONE && !self.popup_open() {
            let st = self.bar_state();
            self.ex.open_bar(0, &st);
            self.dirty = true;
            return true;
        }
        if self.edit_menu.is_some() {
            return self.edit_menu_key(vk, mods);
        }
        if self.ctx.is_some() {
            let pick = self
                .ctx
                .as_mut()
                .map(|c| c.key(vk, mods))
                .unwrap_or(ctxmenu::Pick::Pass);
            return match pick {
                ctxmenu::Pick::Run(id) => {
                    self.choose_context(id);
                    true
                }
                ctxmenu::Pick::Close => {
                    self.close_context();
                    true
                }
                ctxmenu::Pick::Pass => {
                    self.close_context();
                    false
                }
                // A key it did not use moves nothing else, but asks for the repaint the menu may
                // need (a highlight moved, the underlines appeared).
                ctxmenu::Pick::None | ctxmenu::Pick::Changed => {
                    self.dirty = true;
                    true
                }
            };
        }
        if let Some(menu) = &mut self.menu {
            match vk {
                VK_ESCAPE => self.close_menu(),
                VK_UP => menu.step(false),
                VK_DOWN => menu.step(true),
                VK_RETURN => {
                    if let Some(c) = menu.chosen() {
                        self.close_menu();
                        self.choose(c);
                    }
                }
                // Modifier keys alone (Shift, Ctrl, Alt and their L/R variants) change nothing.
                0x10 | 0x11 | 0x12 | 0xA0..=0xA5 => return true,
                _ => {
                    // Not a menu key (Alt+F4, a shortcut...): close the popup and let it through.
                    self.close_menu();
                    return false;
                }
            }
            self.dirty = true;
            return true;
        }
        if self.editing {
            // The list keys are off while editing; the mode's own keys are consumed here.
            return self.edit_key(vk, mods);
        }
        if mods != Mods::NONE {
            return false;
        }
        self.list_keys(vk)
    }

    /// The list keys, when the playlist is what the keyboard is pointed at. Arrow, page, Home and
    /// End move the focus and select, Enter plays: all of it through foobar2000's own playlist, so
    /// its default action runs. Returns whether the key was consumed.
    fn list_keys(&mut self, vk: u32) -> bool {
        const VK_RETURN: u32 = 0x0D;
        const VK_PRIOR: u32 = 0x21;
        const VK_NEXT: u32 = 0x22;
        const VK_END: u32 = 0x23;
        const VK_HOME: u32 = 0x24;
        const VK_UP: u32 = 0x26;
        const VK_DOWN: u32 = 0x28;
        if !self.playlist_keys || self.playlist.count() == 0 {
            return false;
        }
        let Some(r) = self.playlist_rect() else {
            return false;
        };
        let at = self.playlist.focus().unwrap_or(0);
        let page = playlist::page(r);
        let target = match vk {
            VK_UP => self.playlist.page_item(at, 1, false),
            VK_DOWN => self.playlist.page_item(at, 1, true),
            VK_PRIOR => self.playlist.page_item(at, page, false),
            VK_NEXT => self.playlist.page_item(at, page, true),
            VK_HOME => self.playlist.edge_item(false),
            VK_END => self.playlist.edge_item(true),
            VK_RETURN => {
                self.pending.push(Action::PlPlay(at));
                self.dirty = true;
                return true;
            }
            _ => return false,
        }
        .unwrap_or(at);
        self.playlist.interrupt_track_repeat();
        let moved = self.playlist.focus() != Some(target);
        if moved {
            self.select_row(target);
        }
        if self.playlist.reveal(r) {
            self.dirty = true;
            // A key that only scrolls back to the focus queues nothing, so no refresh follows:
            // read the selection for the rows it brought into view here.
            if !moved {
                self.reload_playlist();
            }
        }
        true
    }

    fn close_menu(&mut self) {
        self.menu = None;
        self.pressed = Hit::None;
        self.dirty = true;
    }

    /// The window is going: the art jobs the view was waiting for are forgotten here, and the
    /// shim's own cancel_all goes with it in win::destroy (D-021).
    pub fn art_cancel(&mut self) {
        self.playlist.art_cancel();
    }

    // ---- the playlist's right-click menu (D-020) ----

    /// Whether one of mdplay's popups is open (win.rs's repeat rule asks).
    pub fn popup_open(&self) -> bool {
        self.menu.is_some() || self.ctx.is_some() || self.edit_menu.is_some()
    }

    /// The level and row win.rs arms the hover timer for, if any.
    pub fn dwell_key(&self) -> Option<(usize, usize)> {
        self.edit_menu
            .as_ref()
            .map(|(c, _)| c)
            .or(self.ctx.as_ref())
            .and_then(|c| c.dwell_key())
    }

    /// The hover timer fired: the submenu of the row rested on opens.
    pub fn dwell_elapsed(&mut self) {
        let opened = match &mut self.edit_menu {
            Some((c, _)) => c.dwell_elapsed(),
            None => self.ctx.as_mut().is_some_and(|c| c.dwell_elapsed()),
        };
        if opened {
            self.dirty = true;
        }
    }

    /// A right press: the selection it makes, and the arming whose release asks for the menu.
    pub fn right_down(&mut self, px: i32, py: i32) {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        // A press on the order dropdown or the main menu closes it, as it does for mdplay's other
        // popups.
        if self.menu.is_some() {
            self.close_menu();
            return;
        }
        if self.editing {
            self.edit_right_down(x, y);
            return;
        }
        if self.ctx.is_some() {
            let inside = self.ctx.as_mut().is_some_and(|c| c.press(x, y));
            if inside {
                self.dirty = true;
                return;
            }
            // The press missed every level. It closes the menu here; the playlist press below is
            // what opens the new one at this row when the button comes up (D-020).
            self.close_context();
        }
        // A drag in progress owns the pointer.
        if self.pressed != Hit::None
            || self.vol_drag
            || self.seek_drag.is_some()
            || self.split_drag.is_some()
            || self.playlist.scrollbar_held()
        {
            return;
        }
        let Some(r) = self.playlist_rect() else {
            return;
        };
        if !r.contains(x, y) || self.playlist.on_scrollbar(r, x, y) {
            return;
        }
        self.playlist_keys = true;
        self.right_armed = true;
        self.dirty = true;
        match self.playlist.row_kind_at(r, x, y) {
            Some(playlist::rows::Row::Item(i)) => {
                // foobar2000's selection is about to become this row: show it at once.
                if !self.playlist.is_selected(i) {
                    self.playlist.mark_selected(i);
                }
                self.pending.push(Action::PlCtxSelect(i, 1));
            }
            Some(playlist::rows::Row::Header(_) | playlist::rows::Row::Sub(_)) => {
                // A header means its album, as Default UI's list treats it.
                let (start, len) = self.playlist.header_at(r, x, y).unwrap_or((0, 0));
                self.pending.push(Action::PlCtxSelect(start, len));
            }
            // Below the rows, and on a blank pad row, nothing is selected and foobar2000's menu
            // for that is shown.
            None | Some(playlist::rows::Row::Pad(_)) => {
                self.pending.push(Action::PlCtxSelect(0, 0))
            }
        }
    }

    /// A right release: the menu choice, or the request for a menu at the playlist.
    pub fn right_up(&mut self, px: i32, py: i32, shift: bool) {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        self.last_pointer = (x, y);
        if self.editing {
            self.edit_right_up(x, y);
            self.edit_chip_refresh();
            return;
        }
        let armed = std::mem::replace(&mut self.right_armed, false);
        if self.ctx.is_some() {
            let pick = self.ctx.as_mut().map(|c| c.release(x, y));
            match pick {
                Some(ctxmenu::Pick::Run(id)) => self.choose_context(id),
                Some(ctxmenu::Pick::Changed) => self.dirty = true,
                _ => {}
            }
            return;
        }
        if !armed {
            return;
        }
        if let Some(r) = self.playlist_rect()
            && r.contains(x, y)
            && !self.playlist.on_scrollbar(r, x, y)
        {
            self.pending.push(Action::CtxOpen {
                x,
                y,
                full: shift,
                keyboard: false,
            });
            self.dirty = true;
        }
    }

    /// `WM_CONTEXTMENU` from the keyboard: the menu at the focused row, scrolled into view.
    pub fn context_key(&mut self, full: bool) {
        if self.popup_open()
            || self.editing
            || !self.playlist_keys
            || self.playlist.count() == 0
            || self.playlist.focus().is_none()
        {
            return;
        }
        let Some(r) = self.playlist_rect() else {
            return;
        };
        // What `list_keys` does for a key: the rows it brings into view are read here.
        if self.playlist.reveal(r) {
            self.dirty = true;
        }
        let Some(row) = self
            .playlist
            .focus()
            .and_then(|i| self.playlist.item_rect(r, i))
        else {
            return;
        };
        self.pending.push(Action::CtxOpen {
            x: row.cx(),
            y: row.cy(),
            full,
            keyboard: true,
        });
        self.dirty = true;
    }

    /// `WM_CONTEXTMENU` with a point in the client area, in client pixels.
    pub fn context_at(&mut self, px: i32, py: i32, shift: bool) {
        if self.popup_open() {
            return;
        }
        self.right_down(px, py);
        self.right_up(px, py, shift);
    }

    /// Shows the menu the shim built for generation `generation`, at a logical point. False when the rows
    /// are not a menu, or it is empty: the caller releases `generation`.
    pub fn show_context_menu(
        &mut self,
        generation: u32,
        rows: Vec<CtxRow>,
        x: f32,
        y: f32,
        keyboard: bool,
    ) -> bool {
        let Some(root) = ctxmenu::tree(&rows) else {
            return false;
        };
        let Some(cascade) = ctxmenu::Cascade::new(root, x, y, keyboard) else {
            return false;
        };
        self.ctx = Some(cascade);
        self.ctx_gen = generation;
        self.menu = None;
        self.dirty = true;
        true
    }

    /// Closes the menu and releases the one the shim keeps.
    pub fn close_context(&mut self) {
        if self.ctx.take().is_some() {
            self.pending.push(Action::CtxClose(self.ctx_gen));
            self.dirty = true;
        }
        self.right_armed = false;
    }

    /// Runs a command of the open menu: only the run is queued, since a close before it would
    /// release the menu the run needs.
    fn choose_context(&mut self, id: u32) {
        self.ctx = None;
        self.pending.push(Action::CtxRun {
            generation: self.ctx_gen,
            id,
        });
        self.dirty = true;
    }

    fn cancel_scrollbar(&mut self) {
        if self.playlist.scrollbar_held() {
            self.pressed = Hit::None;
        }
        self.dirty |= self.playlist.scrollbar_cancel();
    }

    /// Deactivation ends the playlist scrollbar hold and dismisses the playlist and edit menus.
    pub fn close_popups_on_deactivate(&mut self) {
        self.cancel_scrollbar();
        self.close_context();
        self.close_edit_menu();
    }

    /// Runs the queued actions against the host the way win.rs's `run_actions` does, for the tests
    /// and the shot runner, which have no window. The real one keeps the app unborrowed and holds
    /// no capture; here there is neither. Toolbar actions are left to the caller.
    #[cfg(test)]
    pub fn apply_actions(&mut self) {
        loop {
            let acts = std::mem::take(&mut self.pending);
            if acts.is_empty() {
                break;
            }
            for act in &acts {
                match act {
                    Action::PlSelect(i) => host::pl_select(*i),
                    Action::PlPlay(i) => host::pl_play(*i),
                    Action::PlCtxSelect(f, n) => host::pl_context_select(*f, *n),
                    Action::CtxOpen {
                        x,
                        y,
                        full,
                        keyboard,
                    } => {
                        if let Some((generation, rows)) = host::ctx_build(*full)
                            && !self.show_context_menu(generation, rows, *x, *y, *keyboard)
                        {
                            host::ctx_close(generation);
                        }
                    }
                    Action::CtxRun { generation, id } => {
                        host::ctx_run(*generation, *id);
                    }
                    Action::CtxClose(generation) => host::ctx_close(*generation),
                    _ => {}
                }
            }
            self.refresh();
        }
    }

    /// The typed character (`WM_CHAR`), which is what the layout typed. True when the menu used it.
    pub fn char_in(&mut self, ch: char) -> bool {
        if self.edit_menu.is_some() {
            return self.edit_menu_char(ch);
        }
        if self.ctx.is_none() {
            return false;
        }
        let pick = self
            .ctx
            .as_mut()
            .map(|c| c.char_in(ch))
            .unwrap_or(ctxmenu::Pick::None);
        match pick {
            ctxmenu::Pick::Run(id) => {
                self.choose_context(id);
                true
            }
            ctxmenu::Pick::Close => {
                self.close_context();
                true
            }
            ctxmenu::Pick::Pass => false,
            ctxmenu::Pick::None | ctxmenu::Pick::Changed => {
                self.dirty = true;
                true
            }
        }
    }

    fn choose(&mut self, c: Choice) {
        self.pending.push(match c {
            Choice::EditLayout => {
                self.toggle_edit();
                return;
            }
            Choice::Order(i) => Action::Order(i),
            Choice::Preferences => Action::Cmd(host::CMD_PREFERENCES),
            Choice::SwitchDefault => Action::Cmd(host::CMD_SWITCH_DEFAULT_UI),
            Choice::Exit => Action::Cmd(host::CMD_EXIT),
        });
    }

    fn open_order_menu(&mut self, lay: &Lay) {
        self.st.order_names = host::order_names();
        self.st.order_active = host::order_get();
        let items = self
            .st
            .order_names
            .iter()
            .enumerate()
            .map(|(i, n)| {
                // One order of several: the toolkit's radio dot, not a check, as ui-rs's (D-090).
                Item::new(Choice::Order(i as i32), n.clone())
                    .radio(i as i32 == self.st.order_active)
            })
            .collect::<Vec<_>>();
        // MOCKUP: flush under the field, so the two are drawn as one piece.
        self.menu = Some(
            Menu::new_marked(items, lay.order.x, lay.order.bottom(), false)
                .with_look(style::menu_look()),
        );
    }

    fn open_main_menu(&mut self, lay: &Lay) {
        let items = vec![
            Item::new(Choice::EditLayout, "Edit layout").checked(self.editing),
            Item::new(Choice::Preferences, "Preferences..."),
            Item::new(Choice::SwitchDefault, "Switch to Default UI..."),
            Item::new(Choice::Exit, "Exit").sep().icon(glyph::POWER),
        ];
        // MOCKUP: flush under the button, so the two are drawn as one piece.
        self.menu = Some(
            Menu::new(items, lay.menu.right(), lay.menu.bottom(), true)
                .with_look(style::menu_look()),
        );
    }

    fn set_volume_from(&mut self, lay: &Lay, x: f32) {
        let track = lay.volume.inset(8.0);
        let t = ((x - track.x) / track.w.max(1.0)).clamp(0.0, 1.0);
        let db = t_to_vol(t);
        if (db - self.st.volume).abs() > 0.05 {
            self.st.volume = db;
            self.pending.push(Action::Volume(db));
            self.dirty = true;
        }
    }

    /// MOCKUP: the time under `x` as the shared seek bar maps it (its thumb's travel).
    fn seek_pos_at(&self, lay: &Lay, x: f32) -> Option<f64> {
        self.ex.seek.time_at(lay.seek, x)
    }

    /// MOCKUP: a sideways wheel (`WM_MOUSEHWHEEL`): only the sections playlist scrolls sideways.
    pub fn hwheel(&mut self, px: i32, py: i32, notches: f32) {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        if self.ex.sections_mode
            && self.ex.bar.is_none()
            && self.playlist_rect().is_some_and(|r| r.contains(x, y))
            && self.ex.sections.wheel(x, y, notches, false, true)
        {
            self.dirty = true;
        }
    }

    /// MOCKUP: what the menu bar's menus show checked and enabled.
    fn bar_state(&self) -> crate::extras::BarState {
        crate::extras::BarState {
            playing: self.st.play.playing,
            paused: self.st.play.paused,
            order: self.st.order_active,
            orders: self.st.order_names.clone(),
            editing: self.editing,
            sections: self.ex.sections_mode,
            cover_accent: self.ex.cover_accent,
            zones: self.ex.zones,
            style: crate::style::current(),
            depth: crate::style::depth(),
        }
    }

    /// MOCKUP: a menu bar command.
    fn run_bar(&mut self, cmd: crate::extras::Cmd) {
        use crate::extras::Cmd;
        match cmd {
            Cmd::Pb(c) => self.pending.push(Action::Pb(c)),
            Cmd::Order(i) => self.pending.push(Action::Order(i)),
            Cmd::EditLayout => self.toggle_edit(),
            Cmd::SectionsList(on) => self.ex.sections_mode = on,
            Cmd::CoverAccent => self.ex.cover_accent = !self.ex.cover_accent,
            Cmd::Zones => self.ex.zones = !self.ex.zones,
            Cmd::Style(k) => {
                if let Some(s) = crate::style::ALL.get(k as usize) {
                    crate::style::set(*s);
                }
            }
            Cmd::Depth => crate::style::set_depth(!crate::style::depth()),
            Cmd::Preferences => self.pending.push(Action::Cmd(host::CMD_PREFERENCES)),
            Cmd::Exit => self.pending.push(Action::Cmd(host::CMD_EXIT)),
            Cmd::Nothing => {}
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod edit_release_tests {
    use super::*;

    #[test]
    fn mockup_playlist_rows_move_below_the_chip_without_resetting_scroll() {
        crate::shim::install();
        host::fake::reset();
        host::fake::with(|h| h.pl.resize(2_000, "Track".into()));
        let mut a = App::new(1.0, 1100, 700);
        a.ex.sections_mode = false;
        let before = a.playlist_rect().unwrap();
        assert!(a.playlist.scroll_by(20.25, before));
        let scroll = a.playlist.scroll();
        a.enter_edit();
        let raw = a
            .lay
            .element_rect(a.main_rect(), playlist::ELEMENT)
            .unwrap();
        let body = a.playlist_rect().unwrap();
        assert_eq!(body.y, raw.y + crate::layout::dock::CHIP_BAND);
        // The rows still take no press while editing (D-022).
        a.mouse_down((body.x + 40.0) as i32, body.y as i32 + 1);
        assert!(
            !a.pending
                .iter()
                .any(|act| matches!(act, Action::PlSelect(_)))
        );
        a.leave_edit();
        assert_eq!(a.playlist_rect(), Some(before));
        assert_eq!(a.playlist.scroll(), scroll);
    }

    #[test]
    fn mockup_releases_refresh_chip_hover_for_volume_seek_and_scrollbar() {
        for drag in ["volume", "seek", "scrollbar"] {
            crate::shim::install();
            host::fake::reset();
            host::fake::play(20.0, 120.0, false);
            host::fake::with(|h| h.pl.resize(2_000, "Track".into()));
            let mut a = App::new(1.0, 1100, 700);
            let lay = layout(a.w, a.h);
            let r = match drag {
                "volume" => lay.volume,
                "seek" => lay.seek,
                _ => a.playlist_rect().expect("playlist"),
            };
            let (x, y) = if drag == "scrollbar" {
                (r.right() - 4.0, r.y + 5.0)
            } else {
                (r.cx(), r.cy())
            };
            a.mouse_down(x as i32, y as i32);
            assert!(
                match drag {
                    "volume" => a.vol_drag && a.ex.knob.dragging(),
                    "seek" => a.seek_drag.is_some(),
                    _ => a.playlist.is_dragging(),
                },
                "{drag} started"
            );
            a.enter_edit();
            let (chip, _) = a
                .edit_handles()
                .into_iter()
                .find(|(h, _)| h.element == "album-art")
                .expect("Album art chip");
            let (x, y) = (chip.rect.cx() as i32, chip.rect.cy() as i32);
            a.mouse_move(x, y, true);
            assert!(a.edit_chip_hover.is_none(), "{drag} still held");
            a.mouse_up(x, y);
            assert!(!a.vol_drag && a.seek_drag.is_none() && !a.playlist.is_dragging());
            assert!(!a.ex.knob.dragging());
            assert_eq!(a.edit_chip_hover.as_deref(), Some("album-art"), "{drag}");
        }
    }
}

#[derive(PartialEq, Clone, Copy, Debug)]
enum MenuKind {
    Order,
    Main,
}

/// 0 idle, 1 hover, 2 pressed.
fn hit_state(hover: Hit, pressed: Hit, which: Hit) -> u8 {
    if pressed == which && hover == which {
        2
    } else if hover == which && pressed == Hit::None {
        1
    } else {
        0
    }
}

const HAMBURGER: &str = "M2.5 4h11M2.5 8h11M2.5 12h11";
const SHUFFLE: &str = "M1.5 4.5h2.2c3.2 0 4 7 7.2 7H14M1.5 11.5h2.2c1.1 0 1.9-.9 2.6-2M9.2 6.4c.5-1 1.5-1.9 2.6-1.9H14M12 2.5l2 2-2 2M12 9.5l2 2-2 2";

fn transport_icon(p: &mut Painter, i: usize, cx: f32, cy: f32, c: Rgb) {
    match i {
        0 => p.rbox(Rect::new(cx - 5.0, cy - 5.0, 10.0, 10.0), 1.5, c),
        1 => p.polygon(
            &[(cx - 4.0, cy - 7.0), (cx - 4.0, cy + 7.0), (cx + 7.0, cy)],
            c,
        ),
        2 => {
            p.rbox(Rect::new(cx - 6.0, cy - 6.5, 4.0, 13.0), 1.2, c);
            p.rbox(Rect::new(cx + 2.0, cy - 6.5, 4.0, 13.0), 1.2, c);
        }
        3 => {
            p.rbox(Rect::new(cx - 7.0, cy - 6.0, 2.5, 12.0), 1.0, c);
            p.polygon(
                &[(cx + 7.0, cy - 6.5), (cx + 7.0, cy + 6.5), (cx - 3.5, cy)],
                c,
            );
        }
        4 => {
            p.rbox(Rect::new(cx + 4.5, cy - 6.0, 2.5, 12.0), 1.0, c);
            p.polygon(
                &[(cx - 7.0, cy - 6.5), (cx - 7.0, cy + 6.5), (cx + 3.5, cy)],
                c,
            );
        }
        _ => p.icon(SHUFFLE, 20.0, cx, cy, c),
    }
}

fn slider(p: &mut Painter, r: Rect, t: f32, active: bool) {
    let track = r.inset(8.0);
    let g = Rect::new(track.x, r.cy() - 2.0, track.w, 4.0);
    p.rbox(g, 2.0, LINE);
    let f = Rect::new(g.x, g.y, g.w * t, g.h);
    p.rbox(f, 2.0, ACCENT);
    let kx = track.x + track.w * t;
    let kr = if active { 7.0 } else { 6.0 };
    p.rbox(
        Rect::new(kx - kr, r.cy() - kr, kr * 2.0, kr * 2.0),
        kr,
        if active { TEXT } else { mix(TEXT, BG, 0.15) },
    );
}

fn seek_bar(p: &mut Painter, r: Rect, t: f32, active: bool, enabled: bool) {
    let track = r.inset(6.0);
    let g = Rect::new(track.x, r.cy() - 2.0, track.w, 4.0);
    p.rbox(g, 2.0, LINE);
    if !enabled {
        return;
    }
    p.rbox(Rect::new(g.x, g.y, (g.w * t).max(0.0), g.h), 2.0, ACCENT);
    if active {
        let kx = track.x + track.w * t;
        p.rbox(Rect::new(kx - 6.0, r.cy() - 6.0, 12.0, 12.0), 6.0, TEXT);
    }
}

/// The layout area, node by node: a slot is its element (the playlist draws its rows; the rest are
/// placeholders until Phases 4–5), a tab stack is its strip over the active slot, and a split
/// draws its children and a hairline divider in each gap. `path` is where in the tree the node
/// being drawn sits, so a hovered tab can be the one under the pointer.
#[allow(clippy::too_many_arguments)]
fn paint_layout(
    p: &mut Painter,
    node: &Node,
    s: &Solved,
    path: &mut Vec<usize>,
    hover_tab: Option<&TabHit>,
    cx: &mut Elements,
) {
    match (node, &s.kind) {
        (Node::Slot(slot), SolvedKind::Slot) => {
            let body = if cx.editing {
                crate::layout::dock::slot_body(s.rect)
            } else {
                s.rect
            };
            if body != s.rect {
                p.fill(
                    Rect::new(s.rect.x, s.rect.y, s.rect.w, body.y - s.rect.y),
                    cx.pal.bar,
                );
                let clip = p.clip(body);
                element(p, Some(slot), body, cx);
                p.restore(clip);
            } else {
                element(p, Some(slot), body, cx);
            }
        }
        (
            Node::Tabs(t),
            SolvedKind::Tabs {
                strip,
                tabs,
                active,
                inner,
                ..
            },
        ) => {
            // MOCKUP: lit from above with depth, the active tab's top edge caught.
            crate::style::fill_strip(p, *strip);
            // Tabs run past a narrow strip; everything drawn for it stays inside.
            let clip = p.clip(*strip);
            let hovered = hover_tab
                .filter(|h| h.path.as_slice() == path.as_slice())
                .map(|h| h.index);
            for (i, (tab, r)) in t.children.iter().zip(tabs.iter()).enumerate() {
                let on = i == *active;
                if on {
                    crate::style::active_tab(p, *r);
                    p.fill(Rect::new(r.x, r.bottom() - 2.0, r.w, 2.0), ACCENT);
                } else if hovered == Some(i) {
                    p.fill(*r, HOVER);
                } else if i > 0 {
                    let hair = p.px();
                    p.fill(Rect::new(r.x, r.y + 7.0, hair, (r.h - 14.0).max(0.0)), LINE);
                }
                p.text(
                    Face::Ui,
                    12.0,
                    r.x + 10.0,
                    r.cy(),
                    // MOCKUP: no hosted elements, so a default `Hosted` names the same.
                    &crate::ui::dui::tab_title(&dui::Hosted, tab),
                    if on || hovered == Some(i) {
                        TEXT
                    } else {
                        MUTED
                    },
                    (r.w - 14.0).max(0.0),
                );
            }
            p.restore(clip);
            let hair = p.px();
            p.fill(
                Rect::new(strip.x, strip.bottom() - hair, strip.w, hair),
                LINE,
            );
            // The active tab's own node, an element or a sub-layout (D-100).
            if let Some(tab) = t.children.get(*active) {
                path.push(*active);
                paint_layout(p, &tab.node, inner, path, hover_tab, cx);
                path.pop();
            }
        }
        (
            Node::Split(sp),
            SolvedKind::Split {
                splitters,
                children,
                ..
            },
        ) => {
            for (i, (child, solved)) in sp.children.iter().zip(children.iter()).enumerate() {
                path.push(i);
                paint_layout(p, child, solved, path, hover_tab, cx);
                path.pop();
            }
            for r in splitters {
                p.fill(*r, LINE);
            }
        }
        _ => {}
    }
}

/// One element's area: the playlist draws its rows, everything else is the placeholder panel with
/// the element's name until the real element exists.
///
/// MOCKUP: the slots the default layout names get the new pieces: the playlist can be the one
/// built on `sections`, and album art, now playing and spectrum are drawn; the console stays a
/// placeholder.
fn element(p: &mut Painter, slot: Option<&Slot>, r: Rect, cx: &mut Elements) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    match slot.map(|s| s.element.as_str()) {
        Some(playlist::ELEMENT) if cx.ex.sections_mode => {
            cx.ex.sections.paint(p, r, cx.xpal, cx.now, cx.playing)
        }
        Some(playlist::ELEMENT) => {
            // A fresh animator: the mockup draws at rest.
            cx.pl
                .paint_moving(p, r, cx.skin, &mut mdshared_ui::anim::Animator::new())
        }
        Some("album-art") => cx.ex.paint_art(p, cx.xpal, r),
        Some("now-playing") => cx.ex.paint_now_playing(p, cx.xpal, r),
        Some("spectrum") => cx.ex.paint_spectrum(p, cx.xpal, r, cx.now),
        Some(_) => panel(p, r, slot.map_or("", |s| s.title())),
        None => panel(p, r, ""),
    }
}

/// MOCKUP: what the elements are drawn from.
struct Elements<'a> {
    editing: bool,
    pl: &'a Playlist,
    pal: &'a Palette,
    skin: &'a Skin,
    ex: &'a mut crate::extras::Extras,
    xpal: &'a Palette,
    now: std::time::Instant,
    playing: Option<usize>,
}

/// One element's placeholder until the element itself exists: its name centred in a panel.
fn panel(p: &mut Painter, r: Rect, title: &str) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    p.frame(r, 0.0, BAR, LINE);
    p.text_center(Face::Ui, 13.0, r, title, MUTED);
}

/// A divider grown to the 3 logical px it is drawn at while hovered or dragged.
fn divider_highlight(dir: Dir, r: Rect) -> Rect {
    const HL: f32 = 3.0;
    match dir {
        Dir::H => Rect::new(r.cx() - HL / 2.0, r.y, HL, r.h),
        Dir::V => Rect::new(r.x, r.cy() - HL / 2.0, r.w, HL),
    }
}
