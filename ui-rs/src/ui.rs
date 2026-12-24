//! The window's content: state, layout, painting and input. No Win32 calls here (win.rs owns the
//! window); everything is in logical px and drawn with mdshared's `Painter` into a `Bitmap`.

use crate::host::{self, PlayState};
use crate::layout::history::History;
use crate::layout::{Dir, Layout, Node, Slot, Solved, SolvedKind, Splitter, TabHit};
use crate::menubar::{self, Bar};
use crate::playlist::{self, Playlist};
use crate::playlists::{self as plists, Playlists};
use crate::theme::{
    self, Depth, Entrance, MenuBar, Reach, SeekBar, Skin, TitleBar, ToolItem, ToolList, Transport,
};
use crate::{ctxmenu, host::CtxRow};
use mdshared_text::Bitmap;
use mdshared_ui::anim::{self, Motion};
use mdshared_ui::gfx::{Face, Gfx, Painter, Rect, Rgb, Shade, mix};
use mdshared_ui::glyph;
use mdshared_ui::menu::{self, Entrance as MenuEntrance, Item, MarkedItem, Menu};
use mdshared_ui::theme::Palette;
use std::time::Instant;

mod bar;
mod caption;
mod cmdpal;
mod columnedit;
mod dui;
mod edit;
mod find;
mod frost;
mod gallery;
mod layouts;
mod listening;
mod lyrics;
mod motion;
mod panes;
mod pledit;
mod plhead;
mod pltabs;
mod popup_shadow;
mod rowdrag;
mod seek;
mod sent;
mod shade;
mod status;
mod tabkeys;
mod tag_edit;
mod tip;
mod toolmenu;
mod vis;
pub(crate) mod vismenu;
pub use caption::NcHit;
use edit::{BannerBtn, EditDrag};
use mdshared_ui::chrome::WinButton;
use motion::{MenuKey, Moving};
pub use pledit::{run_edit, with_own_rows};
pub use plhead::run_sort;
pub use rowdrag::DragOutEnd;

pub const STATUS_PLAYING: &str = crate::look::DEFAULT_STATUS_SCRIPT;
pub const STATUS_STOPPED: &str = "Playback stopped.";
const TITLE_SCRIPT: &str = "[%artist% - ]%title%";
/// The now-playing strip's title and artist, a tab between (L3).
pub(crate) const NP_SCRIPT: &str =
    "$replace(%title%,$char(9), )$char(9)[$replace(%artist%,$char(9), )]";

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
    /// Make `count` items from `first` the selection and focus one of them: Shift with the list
    /// keys or a Shift click, one host call for the whole range (D-052).
    PlRange(usize, usize, usize),
    /// Play an item of the active playlist.
    PlPlay(usize),
    TrackCommand(i32, i32),
    Article(String),
    /// Make `count` items from `first` the selection, as a right press does (D-020).
    PlCtxSelect(usize, usize),
    /// Move the selection to before an item (the item count: the end), as a drop does (D-036).
    PlMove(usize),
    /// Change the selection of `count` items from `first` as Ctrl, Shift or a header press does,
    /// focusing an item of them or leaving the focus (D-085).
    PlSelectMod(usize, usize, host::SelMode, Option<usize>),
    /// Remove the selection (true: crop to it), one undo step (D-085).
    PlRemove(bool),
    /// Copy the selection to the clipboard in foobar2000's item format (true: cut) (D-085).
    PlCopy(bool),
    /// Paste the clipboard's items after the focused item (D-085).
    PlPaste,
    /// The playlist's undo (true: redo) (D-085).
    PlUndo(bool),
    /// Sort the active playlist by a column, descending when true: a click on its header (D-058).
    PlSort(usize, bool),
    /// Write the edited field to the tracks captured by the shim on F2.
    PlFieldCommit(String),
    /// Add dropped files or folders before an item (D-036).
    PlAdd(Vec<String>, usize),
    /// Make a playlist the active one (D-037).
    PlsActivate(usize),
    /// Make a new playlist before a playlist (past the end: at the end) and make it active.
    PlsCreate(usize),
    /// Rename a playlist.
    PlsRename(usize, String),
    /// Remove a playlist, as the user asks for it (the only one stays).
    PlsRemove(usize),
    /// Move a playlist to before another (the count: the end).
    PlsMove(usize, usize),
    /// Copy the active playlist's selection to the end of another playlist.
    PlsSend(usize),
    /// Read what the playlists' menu shows for a playlist (none: the empty part), in the strip
    /// or the manager, and open it at a logical point (D-080).
    PlsMenu(pltabs::PlsMenuAsk),
    /// Save a playlist to a file, foobar2000's dialog (D-080).
    PlsSave(usize),
    /// foobar2000's Save all playlists... and Load playlist... (D-080).
    PlsSaveAll,
    PlsLoad,
    /// Restore the removed playlist with foobar2000's id, or forget them all (D-080).
    PlsRestore(u32),
    PlsRecycledClear,
    /// Show the interface of the lock on a playlist (D-080).
    PlsLockShow(usize),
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
    /// Build main menu `menu` (a menu bar title's, L2) and show it under its title; opened by the
    /// keyboard when `keyboard`.
    BarOpen {
        menu: usize,
        keyboard: bool,
    },
    /// Build every main menu and show the command palette over them (D-038).
    PaletteOpen,
    /// Colour the title bar: the look's scheme changed (D-024).
    Caption {
        dark: bool,
        bar: Rgb,
        text: Rgb,
    },
    /// A caption button of the title bar mdplay draws was clicked (L6).
    Window(WinButton),
    /// The title bar changed hands: mdplay's own (true) or Windows' (L6).
    Frame(bool),
    /// Ask for a look file and open it, or (`true`) save the look to one (D-042).
    LookFile(bool),
    LookPresetsFolder,
    /// Ask for a layout file and import it, or (`true`) export the layout to one (D-070).
    LayoutFile(bool),
    /// Show what plays (D-050): the playlist it plays from becomes the active one and its playing
    /// row is brought into view.
    ShowNowPlaying,
    /// Open foobar2000's own picture viewer (D-120): a double click on a cover.
    ArtView(ArtView),
}

/// The picture a double click opens in foobar2000's viewer (D-120).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ArtView {
    /// The Album art pane's track, at the kind it showed.
    Track(host::ArtTrack, host::ArtKind),
    /// An album's first item, from the playlist's cover column: its front cover.
    Item(usize),
}

impl ArtView {
    /// Asks the shim to open it.
    pub fn open(self) -> bool {
        match self {
            ArtView::Track(which, kind) => host::art_view_track(which, kind),
            ArtView::Item(item) => host::art_view_item(item, host::ArtKind::Front),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    None,
    Button(usize),
    Order,
    Volume,
    Seek,
    Menu,
    /// A menu bar title (L2).
    Title(usize),
    /// A caption button of the title bar mdplay draws (L6).
    Cap(WinButton),
    /// The playlist view (which row it is on is found from the pointer when it matters).
    Playlist,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Order(i32),
    EditLayout,
    /// The panes shown or hidden, and the dividers' lock (D-071, D-072).
    Panes,
    Look,
    Palette,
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
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cursor {
    Text,
    Arrow,
    /// Over a vertical divider: it moves left and right.
    SizeWe,
    /// Over a horizontal divider: it moves up and down.
    SizeNs,
}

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
    /// The title bar mdplay draws; no height under Windows' own (L6).
    caption: Rect,
    /// The toolbar's row, below the menu bar's when that shows.
    tool: Rect,
    buttons: [Rect; 6],
    order: Rect,
    volume: Rect,
    volume_text: Rect,
    menu: Rect,
    seek: Rect,
    time_l: Rect,
    time_r: Rect,
    /// The now-playing strip before the seek bar; empty unless the look puts one there.
    np: Rect,
    /// Where the bars end and the panes begin: under the seek row, or the toolbar when the seek
    /// bar is in it.
    bars_end: f32,
    main: Rect,
    status: Rect,
}

/// What the look puts on the toolbar (L3, D-029).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Tools {
    /// One Play/Pause in Play's place, no Pause.
    toggle: bool,
    seek: SeekBar,
    /// The items, in order (D-045).
    items: ToolList,
}

impl Tools {
    /// mdplay's first toolbar: Play and Pause, the seek bar on its own row.
    #[cfg(test)]
    const CLASSIC: Tools = Tools {
        toggle: false,
        seek: SeekBar::Row,
        items: ToolList::DEFAULT,
    };

    fn of(skin: &Skin) -> Tools {
        Tools {
            toggle: skin.transport == Transport::Toggle,
            seek: skin.seek,
            items: skin.toolbar,
        }
    }
}

/// The seek block in the toolbar is given at least this much before the volume's text, then the
/// volume, then the order field are dropped for it.
const SEEK_BLOCK_MIN: f32 = 160.0;
/// The now-playing strip's width, the prototype's.
const NP_W: f32 = 250.0;

/// Where the toolbar's items go; an empty rectangle is an item not there.
#[derive(Default)]
struct Places {
    buttons: [Rect; 6],
    order: Rect,
    volume: Rect,
    volume_text: Rect,
}

/// Places `items` one after another from `x` (D-045): buttons 2 px apart, 16 between a button and
/// a field, 18 between two fields; the volume's text 8 px after it, when `text`. Returns the right
/// edge of the last (`x` when there is none).
fn place_items(
    items: &[ToolItem],
    x: f32,
    by: f32,
    field_y: f32,
    text: bool,
    at: &mut Places,
) -> f32 {
    let mut end = x;
    let mut prev: Option<bool> = None;
    for t in items {
        let button = t.button().is_some();
        let gap = match prev {
            None => 0.0,
            Some(true) if button => 2.0,
            Some(false) if !button => 18.0,
            Some(_) => 16.0,
        };
        let x = end + gap;
        match t {
            ToolItem::Order => {
                at.order = Rect::new(x, field_y, 150.0, 28.0);
                end = at.order.right();
            }
            ToolItem::Volume => {
                at.volume = Rect::new(x, field_y, 120.0, 28.0);
                end = at.volume.right();
                if text {
                    at.volume_text = Rect::new(end + 8.0, field_y, 62.0, 28.0);
                    end = at.volume_text.right();
                }
            }
            b => {
                if let Some(i) = b.button() {
                    at.buttons[i] = Rect::new(x, by, BTN, BTN);
                    end = at.buttons[i].right();
                }
            }
        }
        prev = Some(button);
    }
    end
}

/// The window's places with no menu bar (the tests' and the shots' fixed geometry).
#[cfg(test)]
fn layout(w: f32, h: f32) -> Lay {
    layout_with(w, h, menubar::Space::NONE, Tools::CLASSIC, 0.0)
}

/// The window's places, the title bar drawn by mdplay taking `caption` at the top (L6) and the
/// menu bar taking `bar`: a row above the toolbar, room at its start.
fn layout_with(w: f32, h: f32, bar: menubar::Space, tools: Tools, caption: f32) -> Lay {
    let top = caption + bar.row;
    let tool = Rect::new(0.0, top, w, TOOL_H);
    let by = top + (TOOL_H - BTN) / 2.0;
    let menu = Rect::new(w - 10.0 - BTN, by, BTN, BTN);
    // Nothing reaches past here: what does not fit is dropped, the volume's text first.
    let limit = menu.x - 8.0;
    let field_y = top + (TOOL_H - 28.0) / 2.0;
    // The items in the toolbar's order (D-045); beside one Play/Pause, Pause has no place.
    // A fixed array, not a Vec: `geom` runs on every pointer move.
    let list = ToolList::new(
        tools
            .items
            .as_slice()
            .iter()
            .copied()
            .filter(|t| !(tools.toggle && *t == ToolItem::Pause)),
    );
    let items = list.as_slice();
    let x0 = 10.0 + bar.inline;
    let mut at = Places::default();
    let mut np = Rect::default();
    let (seek, time_l, time_r);
    let bars_end;
    if tools.seek == SeekBar::Toolbar {
        // The prototype's `.tool .seekblk`, after the first run of buttons (the transport): 12 px
        // after them and 14 px before what follows, whose own 14 px margin makes the gap 28; the
        // times 52 px wide and the bar 8 px from each. The block and the spacer before the menu
        // button share what is left (both `flex: 1`); the spacer gives up its half before
        // anything is dropped.
        let k = items
            .iter()
            .position(|t| t.button().is_none())
            .unwrap_or(items.len());
        let (head, tail) = items.split_at(k);
        let head_end = place_items(head, x0, by, field_y, true, &mut at);
        let start = if head.is_empty() {
            x0
        } else {
            head_end + 2.0 + 12.0
        };
        // What follows the block, as much of it as is kept: the volume's text goes first, then
        // the volume, then the order field.
        let kept = |keep: u8| {
            ToolList::new(tail.iter().copied().filter(|t| match t {
                ToolItem::Volume => keep >= 2,
                ToolItem::Order => keep >= 1,
                _ => true,
            }))
        };
        let fields = |keep: u8| {
            let items = kept(keep);
            if items.is_empty() {
                return 0.0;
            }
            let mut scratch = Places::default();
            28.0 + place_items(items.as_slice(), 0.0, by, field_y, keep >= 3, &mut scratch)
        };
        let mut keep = 3u8;
        while keep > 0 && limit - start - fields(keep) < SEEK_BLOCK_MIN {
            keep -= 1;
        }
        let free = (limit - start - fields(keep)).max(0.0);
        let block = (free / 2.0).max(free.min(SEEK_BLOCK_MIN));
        let sy = top + (TOOL_H - SEEK_H) / 2.0;
        if block >= SEEK_BLOCK_MIN {
            time_l = Rect::new(start, sy, 52.0, SEEK_H);
            time_r = Rect::new(start + block - 52.0, sy, 52.0, SEEK_H);
            seek = Rect::new(
                time_l.right() + 8.0,
                sy,
                time_r.x - time_l.right() - 16.0,
                SEEK_H,
            );
        } else {
            // Too narrow for its times: the bar alone, if there is room for one at all.
            time_l = Rect::default();
            time_r = Rect::default();
            seek = if block >= 24.0 {
                Rect::new(start, sy, block, SEEK_H)
            } else {
                Rect::default()
            };
        }
        // With no room even for the bar, what follows closes up to the buttons (no empty gap).
        let after = if seek.w > 0.0 {
            start + block + 28.0
        } else if head.is_empty() {
            x0
        } else {
            head_end + 16.0
        };
        place_items(
            kept(keep).as_slice(),
            after,
            by,
            field_y,
            keep >= 3,
            &mut at,
        );
        bars_end = top + TOOL_H;
    } else {
        place_items(items, x0, by, field_y, true, &mut at);
        let seek_y = top + TOOL_H;
        let mut left = 14.0;
        if tools.seek == SeekBar::NowPlaying {
            // The prototype's `.npstrip`: 250 px, 6 px before the times; narrower in a narrow
            // window, so the bar keeps at least half.
            let width = NP_W.min(((w - 28.0) / 2.0 - 6.0).max(0.0));
            np = Rect::new(left, seek_y, width, SEEK_H);
            left = np.right() + 6.0;
        }
        time_l = Rect::new(left, seek_y, 58.0, SEEK_H);
        time_r = Rect::new(w - 14.0 - 58.0, seek_y, 58.0, SEEK_H);
        seek = Rect::new(
            time_l.right() + 4.0,
            seek_y,
            (time_r.x - time_l.right() - 8.0).max(10.0),
            SEEK_H,
        );
        bars_end = seek_y + SEEK_H;
    }
    // What reaches past the limit is dropped (a transport pushed there by a long menu bar in the
    // toolbar loses its last buttons; a narrow window the volume's text, then the volume, ...).
    for r in at
        .buttons
        .iter_mut()
        .chain([&mut at.order, &mut at.volume, &mut at.volume_text])
    {
        if r.right() > limit {
            *r = Rect::default();
        }
    }
    let Places {
        buttons,
        order,
        volume,
        volume_text,
    } = at;
    let status = Rect::new(0.0, h - STATUS_H, w, STATUS_H);
    let main = Rect::new(0.0, bars_end, w, (status.y - bars_end).max(0.0));
    Lay {
        caption: Rect::new(0.0, 0.0, w, caption),
        tool,
        buttons,
        order,
        volume,
        volume_text,
        menu,
        seek,
        time_l,
        time_r,
        np,
        bars_end,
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

/// The window title with the look's own script (D-113): mdplay's (`window_title`) while the
/// script is empty, else the script's text as it comes, "mdplay" when stopped or empty.
fn scripted_title(script: &str, playing: bool) -> String {
    if script.is_empty() {
        return window_title(
            playing
                .then(|| host::format_playing(TITLE_SCRIPT))
                .flatten(),
        );
    }
    match playing
        .then(|| host::format_own(script, host::OwnScript::Title))
        .flatten()
    {
        Some(t) if !t.trim().is_empty() => t,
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
    skin: Skin,
    /// The look as saved (D-024), the source of `skin`.
    look: crate::look::Look,
    /// The Look dialog, while it is open.
    look_form: Option<mdshared_ui::settings::Form>,
    column_editor: Option<columnedit::Editor>,
    rating_press: mdshared_ui::press::Armed<(usize, i32)>,
    look_presets: Option<Box<look_presets::PresetDialog>>,
    group_form: Option<groupform::GroupForm>,
    /// Applied to toolkit overlays whose strength mdplay does not set explicitly.
    toolkit_shadow: f32,
    /// A primary press routed to the form, not its host-owned edit menu.
    look_held: bool,
    look_text_menu: Option<lookform::TextMenu>,
    caret: text_caret::Blink,
    /// The press that closed the Look dialog or the command palette, or the click that ran a
    /// palette's command: the rest of that click (its release, a double click) is eaten, so it
    /// does not act on what was under them.
    closing_click: bool,
    /// The pointer's last place in logical px, kept so `cursor` answers the drag cursor on
    /// `WM_SETCURSOR`, which comes before the move that would set it.
    last_pointer: (f32, f32),
    /// The desktop's accent, read when the window is made.
    system_accent: Option<Rgb>,
    /// The playing album's key and the accent its cover gives (none when it has no colourful area).
    cover: Option<(String, Option<Rgb>)>,
    st: State,
    hover: Hit,
    pressed: Hit,
    seek_drag: Option<f64>,
    /// A press on the seek bar jumped the position: the bar glides there until this time, one
    /// `travel` after the press (the prototype's `.seek.glide`, dropped after 167 ms); a drag
    /// that follows, and playback's steps after it, move it directly.
    seek_glide: Option<std::time::Instant>,
    /// The position last taken from foobar2000 and when, while it plays: the bar runs on from
    /// it between reads (D-043).
    pos_base: Option<(f64, std::time::Instant)>,
    /// When the bar's next step is due, from the last paint.
    seek_due: Option<std::time::Instant>,
    /// The bar's step came and is not painted yet: its row alone is, when nothing else changed.
    seek_pending: bool,
    /// A wheel notch moved the volume: the slider glides there.
    vol_glide: bool,
    vol_drag: bool,
    /// The layout put between the toolbar and the status bar (D-014).
    lay: Layout,
    split_drag: Option<SplitDrag>,
    hover_split: Option<Splitter>,
    /// The tab under the pointer, drawn brighter than the others (D-015).
    hover_tab: Option<TabHit>,
    /// The playlist element in the layout slot named `playlist` (D-016).
    playlist: Playlist,
    art_view: Option<(f64, Option<Rect>, f32)>,
    /// Whether the list keys go to the playlist: set by clicking or scrolling it, so a key press
    /// elsewhere keeps going to foobar2000's own shortcuts.
    playlist_keys: bool,
    /// A playing row asked for (show now playing) while the groups were still building: shown again
    /// when they land, and dropped by any scroll of the user's in between (D-050).
    show_playing_pending: bool,
    /// The item Shift extends the selection from: the one last clicked, right-clicked or moved to
    /// without Shift (D-052).
    sel_anchor: Option<usize>,
    /// The item mdplay last asked foobar2000 to focus, so a selection change it did not cause is
    /// told from the reply to its own (D-052).
    md_focus: Option<usize>,
    /// The item the last new-track event was about: the same item announced again (Repeat (track))
    /// is no new track, while a read that already saw it is no reason to skip the follow (D-050).
    last_followed: Option<usize>,
    menu: Option<Menu<Choice>>,
    /// The playlist's right-click menu, when one is open (D-020); at most one of `menu` and
    /// `ctx` is open.
    ctx: Option<ctxmenu::Cascade>,
    /// The generation of the menu `ctx` shows, and of the one the shim still keeps.
    ctx_gen: u32,
    /// foobar2000's main menus' titles (L2, D-028).
    bar: Bar,
    /// The title whose menu `ctx` shows, when it is a main menu rather than the playlist's.
    bar_menu: Option<usize>,
    /// The bar's row height the playlist was last loaded for (`follow_bar_space`).
    bar_row: f32,
    /// The playing track's title and artist for the now-playing strip; empty unless it shows.
    np: (String, String),
    /// A right press in the playlist whose release asks for the menu.
    right_armed: bool,
    /// Layout Editing Mode (D-022) and what it holds; all of it is dropped when it is left.
    editing: bool,
    history: History,
    /// An element cut from the tree, waiting for a Paste.
    clipboard: Option<String>,
    /// Whether the backdrop was chosen to show through it (D-268).
    clip_backdrop: Option<bool>,
    /// The layout menu and the element it was opened on, apart from the playlist's `ctx`.
    edit_menu: Option<(ctxmenu::Cascade, String)>,
    /// The tab the layout menu was opened on (D-103): its stack's path in the whole tree and its
    /// index; `None` off a tab strip, where a tab command names the pane's innermost tab.
    edit_tab: Option<(Vec<usize>, usize)>,
    edit_drag: Option<EditDrag>,
    confirm_reset: bool,
    edit_hover: Option<BannerBtn>,
    /// The element whose name chip the pointer is over while editing.
    edit_chip_hover: Option<String>,
    /// The Playlist chip's measured width while editing: the playlists' tabs start after it.
    edit_playlist_width: f32,
    edit_press: Option<BannerBtn>,
    /// The saved layouts and what the banner asks of them (D-070).
    lays: layouts::Layouts,
    status_override: Option<String>,
    status: status::Status,
    pub title: String,
    /// The notification area icon's tooltip (D-111): read with the title, on events only.
    pub tray_tip: String,
    /// Windows has the window maximized: the maximize button shows Restore (L6).
    maximized: bool,
    /// The window has the keyboard: the backdrop shows only then (L7).
    focused: bool,
    /// The backdrop behind the bars: what the compositor was asked for, the key and the
    /// frosted areas of the last frame (shared `frost`, L7).
    frost: mdshared_ui::frost::Frost,
    /// The compositor honours the alpha of every pixel the window presents: a backdrop was asked
    /// for and taken, focused or not (D-057). Hosted elements' windows are made opaque meanwhile.
    alpha_window: bool,
    /// With the whole window frosted: the panes' areas of the last frame, device px.
    frost_panes: Vec<frost::Area>,
    /// With the whole window frosted: the playlist's pane's areas of the last frame, device px.
    frost_playlist: Vec<frost::Area>,
    /// With Cards and the whole window frosted: the side of a card's corner square, device px.
    frost_corner: usize,
    frost_cards: Vec<frost::Area>,
    /// The keyed colours, and what of the frame the window has (D-263).
    key_cache: std::cell::RefCell<frost::KeyCache>,
    sent: sent::Sent,
    /// The hosted elements the backdrop shows through in the last frame (D-265).
    glass: Vec<dui::Glass>,
    /// The popups' places a menu's footprint was decoded with over them in that frame, if it was.
    glass_cuts: Option<Vec<Rect>>,
    /// Type-to-find's letters so far (Phase 3's inline search).
    find: find::Find,
    /// A press on a playlist row, and the drag it may become (D-036).
    row_drag: Option<rowdrag::RowDrag>,
    /// The playlist a row drag would copy its rows to: another one's tab or manager row (D-037).
    row_drop_pls: Option<usize>,
    /// The last client-pixel position reported by the external drop target.
    files_drag_point: Option<(i32, i32)>,
    /// foobar2000's playlists, for the tab strip and the manager (D-037).
    playlists: Playlists,
    /// What the pointer is over in the strip or the manager.
    pls_hover: Option<pltabs::PlsHit>,
    /// A press on a tab or a manager row, and the move it may become.
    pls_press: Option<pltabs::PlsPress>,
    /// A playlist's name being edited in place.
    rename: Option<pltabs::Rename>,
    /// The open `ctx` is the playlists' own menu: the playlist it was opened on (none for the
    /// empty part), whether in the strip, and the contents menu the shim keeps for it (D-080).
    pls_menu: Option<pltabs::PlsMenu>,
    /// Counts the playlists' menus opened, so each one comes in as a new menu.
    pls_menu_gen: u32,
    /// A right press on the strip or the manager, for its release.
    pls_right: Option<pltabs::PlsHit>,
    /// The toolbar's menu (D-045) when `ctx` shows it: for an item, or the empty toolbar.
    tool_menu: Option<Option<ToolItem>>,
    /// How many toolbar menus have opened (its motion's key).
    tool_menu_gen: u32,
    /// A right press on the toolbar, for its release.
    tool_right: Option<Option<ToolItem>>,
    /// A press on the playlist's column header (D-058): the column it is held on, when it sorts.
    head_press: Option<usize>,
    head_drag: Option<plhead::HeadDrag>,
    columns: playlist::columns::Columns,
    tag_column: Option<String>,
    tag_edit: Option<Box<tag_edit::TagEdit>>,
    /// A right press on the column header, for its release: the column (none: no column there).
    head_right: Option<Option<usize>>,
    /// The column header's menu when `ctx` shows it: the column it was opened for.
    head_menu: Option<Option<usize>>,
    /// How many header menus have opened (its motion's key).
    head_menu_gen: u32,
    /// What the status bar says instead of the playback status after a refused sort, until the
    /// next press or change of the playlist (D-058).
    playlist_note: Option<&'static str>,
    /// The playlist view's own choices, as saved (D-058).
    view: crate::playlist::view::View,
    view_oversized: bool,
    /// A middle press on a playlist, for its release.
    pls_middle: Option<usize>,
    /// The command palette, while it is open (D-038).
    palette: Option<cmdpal::PaletteOpen>,
    /// foobar2000's own elements hosted in the layout (D-039).
    dui: dui::Hosted,
    /// mdplay's own spectrum and peak meter (D-040).
    vis: vis::Vis,
    /// The Album art and Now playing panes (D-076).
    panes: panes::Panes,
    /// A right press on the Album art pane, whose release opens its menu.
    pane_right: bool,
    /// The Album art pane's menu is the one `ctx` shows, and how many have opened.
    pane_menu: bool,
    /// A double click's second press is going through `mouse_down_mods`: the Album art pane's
    /// cycle is not run again for it (D-120).
    art_second_press: bool,
    pane_menu_gen: u32,
    pub pending: Vec<Action>,
    pub dirty: bool,
    /// What moves, and when the next frame is due (L4).
    moving: Moving,
    /// The tooltip: which control's tip waits or shows (D-064).
    tip: mdshared_ui::tooltip::Tooltip<tip::TipKey>,
    /// Which tab strip, if any, the keyboard is on, and whether its ring shows (D-065).
    focus: mdshared_ui::focus::Focus<tabkeys::FocusId>,
    /// A popup was open when the key `key_down` saw last came: a key that closed one does nothing
    /// else of mdplay's own (`key_unclaimed`, D-065).
    popup_at_key: bool,
    /// What the tooltip shown at the last full paint covers, its shadow included: it goes over a
    /// hosted element there (D-267), or the element's window is cut (D-064).
    tip_drawn: Option<Rect>,
    /// What of the popups lies over the hosted elements (D-267).
    shade: shade::Shade,
    /// The bubble drawn, fading in and out by the look's motion (D-130): a control's tip or the
    /// seek bar's time under the pointer.
    tip_fade: mdshared_ui::anim::Transient<tip::TipDrawn>,
    /// The seek bar's time is hidden as a tip is (a key, the wheel, a resize, a new track, the
    /// window losing the focus, a drag lost) until the pointer next moves over the bar (D-133).
    seek_tip_quiet: bool,
}

impl App {
    #[cfg(test)]
    pub fn new(scale: f32, w_px: u32, h_px: u32) -> App {
        Self::with_window(scale, w_px, h_px, crate::look::Look::load(), Gfx::new())
    }

    pub fn with_window(
        scale: f32,
        w_px: u32,
        h_px: u32,
        look: crate::look::Look,
        mut gfx: Gfx,
    ) -> App {
        // Keep mdplay's Swash glyphs across the toolkit's Windows default change.
        gfx.set_directwrite(false);
        let view_text = host::view_get();
        let view_oversized = view_text.len() > crate::playlist::view::MAX_TEXT;
        if view_oversized {
            host::log("mdplay: playlist view exceeds 64 KiB, keeping stored settings unchanged");
        }
        let mut app = App {
            gfx,
            bmp: Bitmap::new(1, 1),
            scale,
            w: 0.0,
            h: 0.0,
            skin: Skin::classic(),
            toolkit_shadow: look.base.shadow.min(1.0),
            look,
            look_form: None,
            column_editor: None,
            rating_press: Default::default(),
            look_presets: None,
            group_form: None,
            look_held: false,
            look_text_menu: None,
            caret: Default::default(),
            closing_click: false,
            last_pointer: edit::NO_POINTER,
            system_accent: system_accent(),
            cover: None,
            st: State::default(),
            hover: Hit::None,
            pressed: Hit::None,
            seek_drag: None,
            seek_glide: None,
            pos_base: None,
            seek_due: None,
            seek_pending: false,
            vol_glide: false,
            vol_drag: false,
            lay: Layout::parse_or_default(&host::layout_get()),
            split_drag: None,
            hover_split: None,
            hover_tab: None,
            tip: mdshared_ui::tooltip::Tooltip::new(),
            focus: mdshared_ui::focus::Focus::new(),
            popup_at_key: false,
            tip_drawn: None,
            shade: shade::Shade::default(),
            tip_fade: mdshared_ui::anim::Transient::new(),
            seek_tip_quiet: false,
            playlist: Playlist::default(),
            art_view: None,
            playlist_keys: false,
            show_playing_pending: false,
            sel_anchor: None,
            md_focus: None,
            last_followed: None,
            menu: None,
            ctx: None,
            ctx_gen: 0,
            bar: Bar::default(),
            bar_menu: None,
            bar_row: 0.0,
            np: Default::default(),
            right_armed: false,
            editing: false,
            history: History::new(),
            clipboard: None,
            clip_backdrop: None,
            edit_menu: None,
            edit_tab: None,
            edit_drag: None,
            confirm_reset: false,
            edit_hover: None,
            edit_chip_hover: None,
            edit_playlist_width: 0.0,
            edit_press: None,
            lays: layouts::Layouts::load(),
            status_override: None,
            status: status::Status::default(),
            title: "mdplay".into(),
            tray_tip: "mdplay".into(),
            pending: Vec::new(),
            dirty: true,
            moving: Moving::new(),
            maximized: false,
            focused: false,
            frost: Default::default(),
            alpha_window: false,
            frost_panes: Vec::new(),
            frost_playlist: Vec::new(),
            frost_corner: 0,
            frost_cards: Vec::new(),
            key_cache: Default::default(),
            sent: Default::default(),
            glass: Vec::new(),
            glass_cuts: None,
            find: Default::default(),
            row_drag: None,
            row_drop_pls: None,
            files_drag_point: None,
            playlists: Playlists::new(),
            pls_hover: None,
            pls_press: None,
            rename: None,
            pls_menu: None,
            pls_menu_gen: 0,
            pls_right: None,
            tool_menu: None,
            tool_menu_gen: 0,
            tool_right: None,
            head_press: None,
            head_drag: None,
            columns: playlist::columns::Columns::parse(&host::columns_get()),
            tag_column: None,
            tag_edit: None,
            head_right: None,
            head_menu: None,
            head_menu_gen: 0,
            playlist_note: view_oversized
                .then_some("Playlist view exceeds 64 KiB. Changes are temporary."),
            view: crate::playlist::view::View::parse(&view_text),
            view_oversized,
            pls_middle: None,
            palette: None,
            dui: dui::Hosted::default(),
            vis: vis::Vis::default(),
            panes: Default::default(),
            pane_right: false,
            pane_menu: false,
            art_second_press: false,
            pane_menu_gen: 0,
        };
        // Grouped as chosen before the first load, so the start builds the groups once (D-058).
        app.playlist
            .set_group_spec(app.view.grouping, app.view.spec());
        app.playlist.set_columns(app.columns.shown());
        // The tab strip over one playlist, as chosen (D-132).
        app.playlists.set_hide_single(app.view.hide_single_tab);
        app.skin = app.look.skin(app.system_accent, None);
        // The look's cover column (D-076), before the first load maps the groups for it.
        app.playlist.set_art_side(f32::from(app.look.art_column));
        app.lay.set_gap(app.skin.depth.split_gap());
        app.read_reduced_motion();
        app.apply_motion();
        // The visualizer's settings are the look's (D-147).
        app.apply_vis_look();
        // Measured at the first paint: a measure here would load the font inside `ui_init`.
        app.bar = Bar::new(&host::mm_titles());
        app.resize(w_px, h_px, scale);
        app.refresh();
        app.read_status_summary();
        app.read_status_flags();
        // The queue's marks, read once here and then on its event only (D-088).
        app.read_queue();
        // foobar2000's UI configuration is mdplay's from the start (D-057): a window started
        // minimized or to the tray paints nothing, and core dialogs ask before any frame.
        app.send_theme();
        app
    }

    pub fn resize(&mut self, w_px: u32, h_px: u32, scale: f32) {
        self.head_cancel();
        self.tag_cancel();
        let (w_px, h_px) = (w_px.max(1), h_px.max(1));
        // What a tip names moved (D-064).
        self.tip_hide();
        // A menu's levels were placed for the old size and scale; under a scale change their
        // logical coordinates no longer mean the same pixels (D-020).
        self.close_context();
        self.edit_menu = None;
        self.edit_tab = None;
        let rescaled = self.scale != scale;
        if rescaled {
            // The pointer stays at its device pixel while the logical place it means moves.
            let k = self.scale / scale;
            self.last_pointer = (self.last_pointer.0 * k, self.last_pointer.1 * k);
        }
        self.scale = scale;
        if rescaled {
            // Measured again below, at the new scale, so the toolbar's titles are never laid out
            // unmeasured once the window has painted.
            self.bar.forget();
        }
        // A DPI change makes the next load ask for covers at the new pixel size; the thumbnails
        // already held draw scaled meanwhile (D-021 §4.4).
        self.playlist.set_scale(scale);
        self.w = w_px as f32 / scale;
        self.h = h_px as f32 / scale;
        if self.bmp.width != w_px || self.bmp.height != h_px {
            self.bmp = Bitmap::new(w_px, h_px);
        }
        // The pixels kept for a closing menu are of the old size; which menu is open stays, so
        // an open one does not enter again.
        self.moving.drawn = self.moving.drawn.map(|(k, _)| (k, Rect::default()));
        self.moving.ghost = None;
        self.moving.top_only = None;
        if rescaled {
            self.measure_bar();
        }
        // A new size or DPI moves the slot's edges and changes how many rows fit: the window the
        // view keeps no longer matches it, so it is read again here rather than left blank.
        self.bar_row = self.bar_space().row;
        self.reload_playlist();
        if self.editing {
            // The strip beside the Playlist chip may now be too narrow for the active tab.
            self.reveal_active_tab();
        }
        // A new size or scale moves the panes and their chips under a still pointer.
        self.edit_chip_refresh();
        self.dirty = true;
        if rescaled {
            self.send_theme();
        }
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
        let m = self.geom().main;
        let m = if self.editing {
            // The banner takes the top of it while the layout is being edited.
            let b = edit::BANNER_H.min(m.h);
            Rect::new(m.x, m.y + b, m.w, m.h - b)
        } else {
            m
        };
        cards_area(self.skin.depth, m)
    }

    /// Replaces the tree, as a saved or edited layout will. Hover and drag belonged to the old
    /// tree and are forgotten. Nothing is saved: this is what reads a stored tree and what the
    /// shots swap trees with.
    pub fn set_layout(&mut self, tree: Layout) {
        let gap = self.lay.gap();
        self.lay = tree;
        self.lay.set_gap(gap);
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

    /// The divider a press or a hover would take: none outside Layout Editing Mode while the
    /// layout's dividers are locked (D-072).
    fn splitter_at(&self, x: f32, y: f32) -> Option<Splitter> {
        if self.dividers_locked() {
            return None;
        }
        self.lay.solve(self.main_rect()).splitter_at(x, y)
    }

    fn dividers_locked(&self) -> bool {
        self.lay.locked() && !self.editing
    }

    /// The tab under a point, if any.
    fn tab_at(&self, x: f32, y: f32) -> Option<TabHit> {
        self.lay.solve(self.main_rect()).tab_at(x, y)
    }

    /// Chooses a tab: the tree's active index moves, the window repaints and the new tree is saved.
    /// A click on the tab that already shows changes nothing and writes nothing.
    fn activate_tab(&mut self, hit: &TabHit) {
        // The hit is the drawn tree's: hidden tabs are not counted in it (D-071).
        if self.lay.set_active_shown(&hit.path, hit.index) {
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
    /// The playlist view's rows: its element, under the playlists' tab strip when that shows.
    pub(crate) fn playlist_rect(&self) -> Option<Rect> {
        self.playlist_areas()
            .map(|(_, rows)| playlist::split_head(rows).1)
    }

    #[cfg(test)]
    pub(crate) fn playlist_scroll_for_test(&self) -> f64 {
        self.playlist.scroll()
    }

    pub fn scrollbar_deadline(&self) -> Option<Instant> {
        self.playlist
            .scrollbar_deadline()
            .into_iter()
            .chain(self.panes.lyrics.bar_deadline())
            .min()
    }

    pub fn scrollbar_tick(&mut self, now: Instant) {
        if self.popup_open() {
            self.cancel_scrollbar();
            return;
        }
        self.dirty |= self.panes.lyrics.drag(None, now);
        let scrolled = self.playlist.scrollbar_tick(self.playlist_rect(), now);
        self.scrollbar_changed(scrolled, scrolled);
    }

    pub fn cancel_scrollbar(&mut self) {
        self.dirty |= self.panes.lyrics.cancel_bar();
        if self.playlist.scrollbar_held() {
            self.pressed = Hit::None;
        }
        self.dirty |= self.playlist.scrollbar_cancel();
    }

    fn scrollbar_changed(&mut self, scrolled: bool, changed: bool) {
        if scrolled {
            self.cancel_show_playing();
            self.reload_playlist();
        }
        self.dirty |= changed;
    }

    /// Reads the playlist rows the view shows now; true when something drawn changed.
    fn reload_playlist(&mut self) -> bool {
        let view = (self.playlist.scroll(), self.playlist_rect(), self.scale);
        if self.art_view.replace(view) != Some(view) {
            self.retry_failed_art();
        }
        let bar_held = self.playlist.scrollbar_held();
        let changed = self.playlist.load(self.playlist_rect());
        if self.tag_edit.is_some() && self.tag_area().is_none() {
            self.tag_cancel();
        }
        if bar_held && !self.playlist.scrollbar_held() {
            self.pressed = Hit::None;
        }
        // The panes' covers at the panes' sizes now (D-076): a resize, a tab, a new tree.
        self.panes_ask();
        // A reload can change the insertion point without a pointer move.
        if self.files_drag_point.is_some() {
            self.files_drag_mark();
        } else {
            self.row_drag_mark();
        }
        changed
    }

    /// foobar2000 asked to show what plays (the ABI's `show_now_playing`, D-050): the playlist it
    /// plays from becomes the active one, then its playing row comes into view. The host calls go
    /// through the queue, with the app unborrowed, as every other one does.
    pub fn show_now_playing(&mut self) {
        self.pending.push(Action::ShowNowPlaying);
    }

    /// Brings the playing row of the playlist read now into view: centred when it was off-screen,
    /// and the view left alone when it was there. What the queued action calls once the playing
    /// playlist is the active one (D-050).
    pub fn show_playing_row(&mut self) {
        self.show_playing_now(false);
    }

    /// Shows the playing row: `force` centres it even when it is already whole in view, which is
    /// what the request answered again once the groups landed needs (the row it was centred on
    /// moved under it). A big playlist whose groups are still being built draws flat rows, so the
    /// request is kept and answered again on EV_GROUPS (D-050).
    fn show_playing_now(&mut self, force: bool) {
        // The view may scroll under a tip (D-064).
        self.tip_hide();
        // A drag, a name being typed or Layout Editing Mode means the user is holding the view: the
        // request is dropped rather than answered under their hands (D-050).
        if self.view_held() {
            self.show_playing_pending = false;
            return;
        }
        // The item playing may have moved since the last read, or the playlist that plays may have
        // just become the active one: read it first, then show it.
        if self.reload_playlist() {
            self.dirty = true;
        }
        if let Some(r) = self.playlist_rect() {
            let shown = if force {
                self.playlist.centre_playing(r)
            } else {
                self.playlist.show_playing(r)
            };
            if shown {
                self.dirty = true;
            }
        }
        self.show_playing_pending = self.playlist.groups_pending();
    }

    /// The command transport button `i` sends: one Play/Pause pauses while playing, else plays
    /// (which also resumes from a pause).
    fn button_command(&self, i: usize) -> i32 {
        let play = self.st.play;
        if self.skin.transport == Transport::Toggle && i == 1 && play.playing && !play.paused {
            host::PB_PAUSE
        } else {
            BUTTONS[i].0
        }
    }

    /// What the cursor should be where the pointer is. Popups take precedence, then the
    /// rename field, then the splitters. A draggable Look number still asks for resize.
    pub fn cursor(&self) -> Cursor {
        use mdshared_ui::cursor::Cursor as Shared;
        let at = self.last_pointer;
        if let Some(cursor) = self.group_cursor(at) {
            return cursor;
        }
        if let Some(f) = &self.look_form {
            return match (
                self.look_text_menu.is_some(),
                f.pointer_cursor_at(at.0, at.1),
            ) {
                (false, Some(Shared::Text)) => Cursor::Text,
                (false, Some(Shared::ResizeEw)) => Cursor::SizeWe,
                _ => Cursor::Arrow,
            };
        }
        if let Some(open) = &self.palette {
            return if open.palette.cursor_at(at) == Some(Shared::Text) {
                Cursor::Text
            } else {
                Cursor::Arrow
            };
        }
        if let Some(cursor) = self
            .tag_cursor(at)
            .or_else(|| self.rename_cursor(at))
            .or_else(|| self.name_cursor(at))
        {
            return cursor;
        }
        if self.head_resize_cursor(at.0, at.1) {
            return Cursor::SizeWe;
        }
        let dir = self
            .split_drag
            .as_ref()
            .map(|d| d.dir)
            .or_else(|| self.hover_split.as_ref().map(|s| s.dir));
        match dir {
            Some(Dir::H) => Cursor::SizeWe,
            Some(Dir::V) => Cursor::SizeNs,
            None => Cursor::Arrow,
        }
    }

    /// The status bar text: foobar2000's override while it has one, else ours.
    fn status_text(&self) -> &str {
        self.status_override
            .as_deref()
            .or(self.playlist_note)
            .unwrap_or(&self.status.track)
    }

    pub fn set_status_override(&mut self, text: Option<String>) {
        if self.status_override != text {
            self.status_override = text;
            self.dirty = true;
        }
    }

    /// The window title and the icon's tooltip from the look's scripts (D-111, D-113).
    fn read_title(&mut self, playing: bool) {
        let title = scripted_title(self.look.window.title_script(), playing);
        if title != self.title {
            // The title bar mdplay draws shows it; Windows' own is told by win.rs.
            if self.custom_caption() {
                self.dirty = true;
            }
            self.title = title;
        }
        let own = self.look.window.tray_script();
        let own = (!own.is_empty() && playing)
            .then(|| host::format_own(own, host::OwnScript::Tooltip))
            .flatten();
        self.tray_tip = crate::tray::tooltip(own, &self.title);
    }

    /// What minimize and close do and when the icon shows (D-110), for win.rs.
    pub fn window_look(&self) -> (crate::tray::WindowClose, crate::tray::TrayShow) {
        (self.look.window.close, self.look.window.tray)
    }

    /// Re-reads everything from foobar2000 (called on events and when the look changes). Sets `dirty` when
    /// something visible changed.
    pub fn refresh(&mut self) {
        self.read_state(false);
    }

    /// The seekbar timer's read: what moves while playing (the position), not
    /// what changes only with an event (the strip's text: a new track, its dynamic info and a
    /// stop all come as events).
    pub fn tick(&mut self) {
        self.read_state(true);
    }

    fn read_state(&mut self, tick: bool) {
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
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let running = play.playing && !play.paused && self.seek_drag.is_none();
        // A read close to the running position is not a change: the bar runs on (D-043).
        if self.seek_drag.is_some() || !self.position_read(st.position, running, now) {
            st.position = self.st.position;
        }
        if st != self.st {
            self.st = st;
            self.dirty = true;
        }
        // The strip's title and artist, never on a tick.
        if !tick {
            self.read_status_track(play.playing);
            self.read_np(play.playing);
        }
        // The title and the icon's tooltip change only with an event (a new track, a stop, its
        // info), never on a tick (D-113).
        if !tick {
            self.read_title(play.playing);
        }
        // The panes' tracks and text; their covers are asked for by the load below (D-076).
        if !tick {
            self.panes_read(play.playing);
        }
        // The playlists first: their strip showing or going moves the rows.
        self.sync_playlists();
        if self.reload_playlist() {
            self.dirty = true;
        }
        if self.update_cover() && self.look.uses_cover() {
            self.apply_look();
        }
    }

    /// The now-playing strip's title and artist, read only while the look shows the strip.
    fn read_np(&mut self, playing: bool) {
        let np = (playing && self.skin.seek == SeekBar::NowPlaying)
            .then(|| host::format_playing(NP_SCRIPT))
            .flatten()
            .map(|t| split_np(&t))
            .unwrap_or_default();
        if np != self.np {
            self.np = np;
            self.dirty = true;
        }
    }

    /// foobar2000's events: re-read everything. A change to the active playlist's items also drops
    /// the formatted cells and the groups, so edited metadata shows; a selection or focus change
    /// keeps them; the groups being ready re-reads the groups alone. `value` is the event's own:
    /// for a playlist change, 1 says only the items' info changed (a tag or statistics write), and
    /// the open right-click menu stays then, as a native one would (D-020).
    pub fn event(&mut self, kind: i32, value: f64) {
        if kind == host::EV_PLAYLIST {
            self.rating_press.cancel();
        }
        if kind == host::EV_READY {
            self.panes.lyrics.ready = true;
            self.listening_sync(false);
            if self.pane_rect(lyrics::ELEMENT).is_some() {
                self.panes_ask();
            }
            return;
        }
        if kind == host::EV_LYRICS {
            self.listening_answer();
            self.gallery_answer();
            self.lyrics_answer();
            return;
        }
        if kind == host::EV_NEW_TRACK {
            self.gallery_retire()
        }
        if kind == host::EV_NEW_TRACK {
            self.panes.lyrics.invalidate();
            if self.panes.listening.playing {
                self.panes.listening.invalidate();
            }
        } else if kind == host::EV_TRACK_INFO {
            self.panes.lyrics.info_dirty = true;
            if self.panes.listening.playing && self.panes.listening.love.is_some() {
                self.panes.listening.love =
                    Some(host::format_playing("[%lfm_love%]").as_deref() == Some("1"));
                self.dirty = true;
            }
        }
        if kind == host::EV_SEEK
            && self.panes.lyrics.ready
            && self.pane_rect(lyrics::ELEMENT).is_some()
        {
            self.pos_base = None;
            self.dirty = true;
        }
        if matches!(
            kind,
            host::EV_NEW_TRACK | host::EV_PLAYLIST | host::EV_GROUPS
        ) {
            self.retry_failed_art();
        }
        match kind {
            host::EV_STATUS_TOTAL => {
                self.read_status_summary();
                return;
            }
            host::EV_STATUS_FLAGS => {
                self.read_status_flags();
                return;
            }
            host::EV_PLAYLIST => {
                self.read_status_summary();
                self.read_status_flags();
            }
            host::EV_SELECTION if value != host::EV_SELECTION_FOCUS => self.read_status_summary(),
            host::EV_PLAYLISTS | host::EV_NEW_TRACK | host::EV_STOP => self.read_status_flags(),
            _ => {}
        }
        // A hosted element asked to be shown: its tab comes to the front. Nothing else changed.
        if kind == host::EV_DUI_ACTIVATE {
            self.dui_activate(value);
            return;
        }
        let mut art_dirty = false;
        // What a tip names may have moved or been renamed: the rows, the playlists, a new track
        // the view follows (D-064). The time, the art, the selection and dynamic info leave it.
        if matches!(
            kind,
            host::EV_NEW_TRACK
                | host::EV_STOP
                | host::EV_PLAYLIST
                | host::EV_PLAYLISTS
                | host::EV_GROUPS
        ) {
            self.tip_hide();
        }
        if self.ctx.is_some()
            && self.bar_menu.is_none()
            && self.pls_menu.is_none()
            && self.tool_menu.is_none()
            && !self.pane_menu
            && self.head_menu.is_none()
        {
            match kind {
                // The menu describes a selection that is gone: its commands would act on another.
                host::EV_SELECTION => self.close_context(),
                host::EV_PLAYLIST if value != host::EV_PLAYLIST_INFO => self.close_context(),
                _ => {}
            }
        }
        // A structural or selection change invalidates a local reorder or handback. An outgoing
        // OLE drag keeps its captured tracks: only the shim can tell whether its origin changed.
        match kind {
            host::EV_PLAYLIST if value != host::EV_PLAYLIST_INFO => {
                self.tag_cancel();
                if self.playlist.scrollbar_cancel_hold() {
                    self.pressed = Hit::None;
                    self.dirty = true;
                }
                self.row_drag_cancel();
                // The items moved or another playlist came: the order the arrow named is gone, and
                // so is the reason a sort was refused (D-058). The sort's own reorder comes inside
                // the sort, before its answer sets the arrow.
                if self.playlist.set_sorted(None) {
                    self.dirty = true;
                }
                if self.playlist_note.take().is_some() {
                    self.dirty = true;
                }
            }
            // The focus alone moving (the cursor following playback) leaves the selection.
            host::EV_SELECTION if value != host::EV_SELECTION_FOCUS && self.row_dragging() => {
                self.row_drag_cancel();
            }
            _ => {}
        }
        if kind == host::EV_SELECTION {
            self.tag_cancel();
        }
        match kind {
            // The playing playlist's mark moves with a track starting or stopping.
            host::EV_PLAYLISTS | host::EV_NEW_TRACK | host::EV_STOP => self.playlists.invalidate(),
            _ => {}
        }
        match kind {
            host::EV_PLAYLIST => {
                self.playlist.invalidate();
                // The items changed, or another playlist became active: a different track can land
                // on the index that played last (an item removed above it, an insert, a sort), so
                // the "same item as the last new track" idea ends here (D-050). An info-only change
                // (value 1) moves no item and keeps it.
                if value != host::EV_PLAYLIST_INFO {
                    self.dirty |= self.playlist.discard_group_map();
                    self.last_followed = None;
                    // The items moved: the anchor names another item now (D-052).
                    self.sel_anchor = None;
                    self.md_focus = None;
                    // The queue's items are named by index, and another playlist has other
                    // queued items (D-085).
                    self.read_queue();
                }
            }
            // A stopped player's next track is a new start, not the same one announced again.
            host::EV_STOP => self.last_followed = None,
            // A build off the main thread finished: the groups are read, the cells are kept.
            host::EV_GROUPS => self.playlist.groups_changed(),
            host::EV_SELECTION if value != host::EV_SELECTION_FOCUS => {
                self.dirty |= self.playlist.selection_changed();
            }
            // Focus moved, or the playing item's own info changed (a tag write, the
            // play count, a stream's title): the rows on screen are re-read, not re-formatted.
            host::EV_SELECTION | host::EV_TRACK_INFO => {}
            // Art jobs finished: install what is ready. Nothing is asked for here; a lost event
            // costs one load, not a thumbnail (D-021 §4.4).
            host::EV_ART => {
                self.gallery_answer();
                art_dirty = self.playlist.art_finished(self.playlist_rect());
                art_dirty |= self.panes_art_finished();
                if value == host::EV_ART_RETRYABLE {
                    // A refresh asks for missing work. Let the next independent load do that
                    // so a persistently failing source cannot keep an idle window busy.
                    self.dirty |= art_dirty;
                    if self.update_cover() && self.look.uses_cover() {
                        self.apply_look();
                    }
                    return;
                }
            }
            // A new track's cover is read again, the same file's too (D-077).
            host::EV_NEW_TRACK => self.panes_new_track(),
            // foobar2000's playback queue changed: its marks are read again (D-085).
            host::EV_QUEUE => self.read_queue(),
            _ => {}
        }
        // The time's own event moves the position and the status bar, as the tick does. The
        // playlists' own (an item added to any of them, during a library scan many) reads them
        // alone; a switch of the active one comes with its own EV_PLAYLIST.
        if kind == host::EV_TIME {
            self.tick();
            self.read_status_track(self.st.play.playing);
            self.panes_time();
        } else if kind == host::EV_PLAYLISTS {
            self.sync_playlists();
        } else {
            self.refresh();
        }
        // foobar2000 moved the focus itself — its own cursor-follows, a shortcut, the playlists
        // manager — so Shift starts from where it put it: the anchor goes. The reply to mdplay's
        // own change arrives with the item mdplay asked for and keeps it (D-052). Only the focus
        // callback is weighed: foobar2000 reports mdplay's own range as a selection change first,
        // heard while the focus is still the old item, then the focus change.
        if kind == host::EV_SELECTION
            && value == host::EV_SELECTION_FOCUS
            && self.playlist.focus() != self.md_focus
        {
            self.sel_anchor = None;
        }
        if art_dirty {
            self.dirty = true;
        }
        // The groups a big playlist's view was waiting for have landed: a playing row asked for
        // while they were building is shown again, now that its row is where it will stay. A
        // scroll of the user's in between dropped the request, and a view the user is holding now
        // is left alone (`show_playing_now` checks both) (D-050).
        if kind == host::EV_GROUPS && self.show_playing_pending {
            self.show_playing_now(true);
        }
        // A new track brings its row into view when the row that played before it was on screen,
        // or when foobar2000's own "cursor follows playback" asks for it; a track the user chose
        // already has its row under the pointer, a view nobody was watching stays put, and so does
        // a view the user is holding (a drag, a rename, Layout Editing Mode) (D-050). The item is
        // compared with the one the last new track was about — not with the last read, since an
        // event between the two (a focus moved by cursor-follows, a stop) has already read the new
        // item — so Repeat (track), which announces the same item again, never scrolls.
        if kind == host::EV_NEW_TRACK {
            let playing = self.playlist.playing();
            if playing.is_some()
                && playing != self.last_followed
                && !self.view_held()
                && let Some(r) = self.playlist_rect()
                && (self.playlist.was_playing_visible(r) || host::cursor_follows())
                && self.playlist.reveal_playing(r)
            {
                self.dirty = true;
            }
            if playing.is_some() {
                self.last_followed = playing;
            }
        }
    }

    /// Whether the user is holding the view in a way a new track must not move, and a show-now-
    /// playing request must not answer: a row or a tab drag, the scrollbar's thumb, a name being
    /// typed, Layout Editing Mode, or files dragged from Explorer over the rows — whose marker
    /// would move under the pointer with the scroll (D-050, D-051).
    pub fn view_held(&self) -> bool {
        self.row_dragging()
            || self.pls_dragging()
            || self.playlist.scrollbar_held()
            || self.playlist.insert().is_some()
            || self.rename.is_some()
            || self.tag_edit.is_some()
            || self.head_drag.is_some()
            || self.editing
    }

    /// The user moved the view: a playing row asked for while the groups were building is not
    /// wanted any more, wherever the user's eye went instead (D-050).
    fn cancel_show_playing(&mut self) {
        self.show_playing_pending = false;
    }

    // ---- painting ----

    /// An exposure can blit the retained bitmap. Rasterize only a changed frame or band.
    pub fn paint_if_needed(&mut self) -> bool {
        if self.wants_paint() {
            self.paint();
            true
        } else {
            false
        }
    }

    /// Whether anything waits to be painted.
    pub fn wants_paint(&self) -> bool {
        self.dirty || self.moving.step || self.vis.pending || self.seek_pending
    }

    pub fn paint(&mut self) {
        let shadow = crate::theme::ShadowScale::borrow();
        self.paint_with_shadows(&shadow);
    }

    fn paint_with_shadows(&mut self, shadow: &crate::theme::ShadowScale) {
        shadow.set(1.0);
        // The bar's step is drawn for the time it was due, which a frame may come a little before.
        let seek_at = self.seek_time(mdshared_ui::anim::Clock::now(&self.moving.clock));
        // A frame of the spectrum alone (D-040): its pane, and nothing else, drawn again. One of
        // the moving parts alone (D-263) draws them after it.
        let step = !self.dirty && std::mem::take(&mut self.moving.step);
        if self.vis_alone() || self.seek_alone() || step {
            if self.vis_alone() {
                self.paint_vis();
            }
            // With the parts, the bar is as far as its next step is counted from.
            if self.seek_alone() || (step && self.seek_clear()) {
                self.paint_seek(seek_at);
            } else if step && self.seek_row().is_some() {
                self.seek_pending = true;
            }
            if !step {
                self.seek_schedule(seek_at);
                self.update_frame_deadline(self.vis_next());
                return;
            }
        }
        let part = if step { self.step_area() } else { None };
        if step && part.is_none() {
            self.seek_schedule(seek_at);
            self.update_frame_deadline(self.vis_next());
            return;
        }
        if self.popup_open() {
            self.playlist.scrollbar_leave();
        }
        self.seek_pending = false;
        self.vis.pending = false;
        let caption_h = self.caption_h();
        self.measure_bar();
        self.follow_bar_space();
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        let caret_on = self.caret_phase(now);
        self.lyrics_clock(now);
        self.moving.anim.begin_frame(now);
        self.moving.anim.group(motion::MENUS);
        let mo = self.motions();
        // What is open now against what was drawn last frame: a menu opening gets a new name for
        // its entrance, one closing leaves its pixels to fade (`.menu.leaving`), and moving
        // from one main menu to another is instant, as the prototype's menu bar is.
        let open_key = self.menu_key();
        let last_key = self.moving.drawn.map(|(k, _)| k);
        let mut leaving = None;
        if open_key != last_key {
            match (last_key, open_key) {
                (Some(MenuKey::Bar(..)), Some(MenuKey::Bar(..))) => {
                    self.moving.menu_gen += 1;
                    let id = ("menu-in", self.moving.menu_gen);
                    self.moving.anim.set(id, 1.0_f32);
                }
                (_, Some(_)) => {
                    // A menu opened while another fades out takes its place: the old pixels
                    // would show through the new one's translucent entrance.
                    self.moving.menu_gen += 1;
                    self.moving.ghost = None;
                }
                (Some(_), None) => leaving = self.moving.drawn.map(|(_, r)| r),
                (None, None) => {}
            }
        }
        let menu_gen = self.moving.menu_gen;
        let lay = self.geom();
        let skin = self.skin;
        let pal = skin.pal;
        let st = self.st.clone();
        let (hover, pressed) = (self.hover, self.pressed);
        let seek_pos = self
            .seek_drag
            .unwrap_or_else(|| self.shown_position(seek_at));
        // The bubble this frame: the seek bar's time under the pointer, else a control's tip.
        let tip_want = self.tip_want(&lay);
        let popup = self.popup_open();
        let status = self.status_text().to_string();
        let status_right = self.status_right(lay.order.w > 0.0);
        let (w, h) = (self.w, self.h);
        let kind = self.menu_kind();
        let edit_view = self.edit_view();
        let pls_view = self.pls_view();
        let rename_at = self.rename_rect();
        let tag_area = self.tag_area();
        let head_marker = self.head_drag_marker();
        let name_at = self.name_field_rect();
        let main = self.main_rect();
        let titles = self.title_rects();
        let cap_buttons = self.cap_buttons();
        let caption_title = self.title.clone();
        let maximized = self.maximized;
        let rule = self.bar.rule(skin.menubar, lay.tool.y, lay.tool.h);
        let bar_menu = self.bar_menu.filter(|_| self.ctx.is_some());
        let lit = bar_menu.or(self.bar.focus).or(match hover {
            Hit::Title(i) => Some(i),
            _ => None,
        });
        let title_cues = self.bar.focus.is_some()
            || (bar_menu.is_some() && self.ctx.as_ref().is_some_and(|c| c.cues()));
        let bars_end = lay.bars_end;
        let chrome = self.chrome(&lay);
        // A strip that went leaves the keyboard to the view; the ring, after a key only (D-065).
        self.declare_focus();
        let focus_ring = self.focus_ring_rect();
        let menu_form_style = self
            .look_text_menu
            .as_ref()
            .map(|_| self.scaled_form_style());
        let form_open = self.modal_form_open();
        // The closed menu's last pixels, taken before anything is drawn over them.
        let mut last_top = self.moving.top_only.take();
        if let Some(r) = leaving.filter(|r| r.w > 0.0 && r.h > 0.0)
            && self.moving.anim.animates()
        {
            let under = last_top.take().unwrap_or_else(|| {
                self.resolve_menu_layers(r);
                Painter::new(&mut self.bmp, &mut self.gfx, self.scale).snapshot(r)
            });
            self.moving.ghost = Some((under, menu_gen));
            self.moving.ghost_at = Some(r);
        }
        let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
        if let Some(r) = part {
            p.clip(r);
        }
        let mut top_only = None;
        let anim = &mut self.moving.anim;
        let menu_t = if open_key.is_some() {
            anim.value_from(("menu-in", menu_gen), 0.0_f32, 1.0, mo.menu_enter)
        } else {
            1.0
        };
        anim.group(motion::BARS);
        // A menu hanging from its control unfolds (the look's default) or drops; one opened at
        // the pointer always drops.
        let hanging = if skin.entrance == Entrance::Unfold {
            MenuEntrance::Unfold
        } else {
            MenuEntrance::Drop
        };
        let mut drawn: Option<(MenuKey, Rect)> = None;

        let cards = skin.depth == Depth::Cards;
        // With Cards the bars' tone runs on behind the panes, which stand on it as cards.
        p.fill(
            Rect::new(0.0, 0.0, w, h),
            if cards { pal.bar } else { pal.page },
        );
        p.fill(Rect::new(0.0, 0.0, w, bars_end), pal.bar);
        // A hairline ends the bars, unless their cast shadow does, or the cards: flat tones,
        // shadows at 0% or panes too low for one keep it.
        let casts = casts_shadows(&skin, main);
        if !casts && !cards {
            p.fill(
                Rect::new(0.0, bars_end - 1.0 / self.scale, w, 1.0 / self.scale),
                pal.line,
            );
        }

        // The title bar mdplay draws (L6): its buttons' hover fades as the toolbar's do.
        if lay.caption.h > 0.0 {
            let lit = caption::CAP_BUTTONS.map(|b| {
                let state = hit_state(hover, pressed, Hit::Cap(b));
                anim.toggle(("cap", b as u8), state > 0, mo.fade)
            });
            let titles_end = if skin.menubar == MenuBar::Row {
                titles.last().map_or(0.0, |r| r.right())
            } else {
                0.0
            };
            caption::paint_caption(
                &mut p,
                &skin,
                lay.caption,
                titles_end,
                &caption_title,
                &cap_buttons,
                lit,
                maximized,
            );
        }

        // The menu bar's titles, on their row or at the toolbar's start (L2).
        let glow: Vec<f32> = (0..titles.len())
            .map(|i| anim.toggle(("title", i), lit == Some(i), mo.fade))
            .collect();
        self.bar.draw(&mut p, &skin, &titles, &glow, title_cues);
        if let Some(r) = rule {
            p.fill(Rect::new(r.x, r.y, 1.0 / self.scale, r.h), pal.line);
        }

        // Transport buttons; a button with no place (Pause beside one Play/Pause) is not drawn.
        let toggle = skin.transport == Transport::Toggle;
        for (i, r) in lay.buttons.iter().enumerate() {
            if r.w <= 0.0 {
                continue;
            }
            // The prototype's `.btn::before`: the hover's shade fades in and out, a press darkens it.
            let state = hit_state(hover, pressed, Hit::Button(i));
            let shade = anim.value(
                ("btn-shade", i),
                if state == 2 { pal.press } else { pal.hover },
                mo.fade,
            );
            let a = anim.toggle(("btn", i), state > 0, mo.fade);
            if a > 0.0 {
                p.rbox_a(*r, skin.radius, shade, a);
            }
            // One Play/Pause shows what a press does, in the text's colour, as the prototype's.
            let plays = st.play.playing && !st.play.paused;
            let on = !toggle && ((i == 1 && plays) || (i == 2 && st.play.paused));
            let enabled = match i {
                0 | 2 => st.play.playing,
                _ => true,
            };
            let col = if on {
                pal.accent
            } else if enabled {
                pal.text
            } else {
                mix(pal.text, pal.bar, 0.65)
            };
            if toggle && i == 1 {
                // The toggle's two icons cross (`.btn .swap`): the one a press would do comes in.
                let k = anim.toggle("toggle-icon", plays, mo.fade_fast);
                let (cx, cy) = (r.cx(), r.cy());
                let bounds = r.inset(-2.0);
                anim::pop(&mut p, bounds, 1.0 - k, (0.0, 0.0), |p| {
                    transport_icon(p, 1, cx, cy, col);
                });
                anim::pop(&mut p, bounds, k, (0.0, 0.0), |p| {
                    transport_icon(p, 2, cx, cy, col);
                });
            } else {
                transport_icon(&mut p, i, r.cx(), r.cy(), col);
            }
        }

        // Playback order dropdown, unless a narrow toolbar dropped it.
        let state = hit_state(hover, pressed, Hit::Order);
        let has_order = lay.order.w > 0.0;
        let open = kind == Some(MenuKind::Order);
        let fill = if open || state == 2 {
            pal.press
        } else if state == 1 {
            pal.hover
        } else {
            skin.field_fill
        };
        let fill = anim.value("order-fill", fill, mo.fade);
        let turn = anim.toggle("order-chevron", open, mo.travel);
        if !has_order {
        } else if skin.prototype {
            // The prototype's field: its own outline, a shade darker along the bottom on a
            // light page, and no accent while its menu is open (the arrow says it is).
            p.frame(lay.order, skin.radius, fill, skin.field_line);
            if skin.field_foot != skin.field_line {
                let px = p.px();
                let k = skin.radius.min(lay.order.w / 2.0);
                p.fill(
                    Rect::new(
                        lay.order.x + k,
                        lay.order.bottom() - px,
                        (lay.order.w - 2.0 * k).max(0.0),
                        px,
                    ),
                    skin.field_foot,
                );
            }
        } else {
            p.frame(
                lay.order,
                skin.radius,
                fill,
                if open { pal.accent } else { pal.line },
            );
        }
        if has_order {
            order_text(&mut p, &pal, lay.order, &st, turn);
        }

        // Volume, and its text, each unless a narrow toolbar dropped it.
        if lay.volume.w > 0.0 {
            // The wheel's notch glides (the prototype's `.vol.glide`); a drag, a click and
            // foobar2000's own volume changes move it directly.
            let glide = if self.vol_glide {
                mo.travel
            } else {
                Motion::SNAP
            };
            let t = anim.value("volume", vol_to_t(st.volume), glide);
            if anim.settled("volume") {
                self.vol_glide = false;
            }
            slider(
                &mut p,
                &pal,
                lay.volume,
                t,
                hover == Hit::Volume || self.vol_drag,
            );
        }
        if lay.volume_text.w > 0.0 {
            let vtxt = volume_text(st.volume);
            p.text(
                Face::Ui,
                12.0,
                lay.volume_text.x,
                lay.volume_text.cy(),
                &vtxt,
                pal.muted,
                lay.volume_text.w,
            );
        }

        // Menu button.
        let state = hit_state(hover, pressed, Hit::Menu);
        let open = kind == Some(MenuKind::Main);
        let shade = anim.value(
            "menu-shade",
            if state == 2 || open {
                pal.press
            } else {
                pal.hover
            },
            mo.fade,
        );
        let a = anim.toggle("menu-btn", state > 0 || open, mo.fade);
        if a > 0.0 {
            p.rbox_a(lay.menu, skin.radius, shade, a);
        }
        p.icon(HAMBURGER, 18.0, lay.menu.cx(), lay.menu.cy(), pal.text);

        // The now-playing strip: the playing album's cover, its title and, muted, its artist.
        if lay.np.w > 0.0 {
            let cover = self.playlist.playing_cover().and_then(|(_, art)| art);
            paint_np(&mut p, &skin, lay.np, &self.np, cover);
        }

        // Seekbar with times.
        let len = st.length.max(0.0);
        // The glide after a press lasts its own time, whatever playback does meanwhile: a tick's
        // new position cannot keep it going.
        let glide = match self.seek_glide {
            Some(until) if now < until => mo.travel,
            _ => {
                self.seek_glide = None;
                Motion::SNAP
            }
        };
        let frac = anim.value("seek", seek_fraction(seek_pos, len), glide);
        let active = hover == Hit::Seek || self.seek_drag.is_some();
        let seekable = st.play.playing && len > 0.0;
        let thumb = anim.toggle("seek-thumb", active && seekable, mo.enter);
        paint_seek_row(
            &mut p,
            &pal,
            &lay,
            st.play.playing,
            seek_pos,
            len,
            frac,
            thumb,
        );

        // The layout area: splits, tab stacks and element slots, then the divider a pointer is
        // over (or dragging) drawn brighter on top (D-014).
        let solved = self.lay.solve(main);
        anim.group(motion::PANES);
        let mut moved = Moved { anim, mo };
        let elems = Elems {
            pl: &self.playlist,
            pls: &self.playlists,
            pv: pls_view,
            edit_playlist_width: self.editing.then_some(self.edit_playlist_width),
            head_press: self.head_press,
            head_marker,
            dui: &self.dui,
            dui_panel_style: self.look.hosted_panel_style,
            vis: &self.vis,
            panes: &self.panes,
            playing: self.st.play.playing,
            dui_hidden: self.editing || form_open,
        };
        paint_layout(
            &mut p,
            self.lay.root(),
            &solved,
            &mut Vec::new(),
            self.hover_tab.as_ref(),
            &elems,
            &skin,
            &mut moved,
        );
        let anim = moved.anim;
        if let (Some(area), Some(edit)) = (tag_area, self.tag_edit.as_mut()) {
            tag_edit::paint(&mut p, edit, area, &skin, caret_on);
        }
        // A playlist's name edited in place, over its tab or its manager row.
        if let (Some(at), Some(r)) = (rename_at, self.rename.as_mut()) {
            pltabs::paint_rename(
                &mut p,
                r,
                at,
                &skin,
                caret_on && !form_open && self.palette.is_none(),
            );
        }
        // The keyboard's ring on the active tab of the strip it is on (D-065).
        if let Some(r) = focus_ring {
            mdshared_ui::focus::draw_ring(&mut p, &pal, r, 2.0);
        }
        // The divider under the pointer brightens and dims (`.div::after`), where it was.
        let mark = self.hover_split.as_ref().and_then(|m| {
            solved
                .splitter(&m.path, m.index)
                .map(|r| divider_highlight(m.dir, r))
        });
        let a = anim.toggle("divider", mark.is_some(), mo.fade);
        let at = match mark {
            Some(r) => Some(anim.value("divider-at", r, Motion::SNAP)),
            None => anim.get::<Rect>("divider-at"),
        };
        if let Some(r) = at.filter(|_| a > 0.0) {
            anim.keep("divider-at");
            // Round-ended, as `.div::after{border-radius:2px}`.
            p.rbox_a(r, 2.0, pal.accent, a);
        }
        if let Some(v) = &edit_view {
            let round = if cards { card_radius(&skin) } else { 0.0 };
            edit::paint_edit(&mut p, v, &pal, round, skin.radius.min(skin.menu.radius));
        }
        // A saved layout's name typed in the banner (D-070).
        if let (Some(at), Some(f)) = (name_at, self.lays.field.as_mut()) {
            layouts::paint_name(
                &mut p,
                f,
                at,
                &skin,
                caret_on && !form_open && self.palette.is_none(),
            );
        }
        if casts {
            cast_shadows(&mut p, &skin, main);
        }

        // Status bar.
        p.fill(lay.status, pal.bar);
        if !cards {
            p.fill(Rect::new(0.0, lay.status.y, w, 1.0 / self.scale), pal.line);
        }
        status::paint(&mut p, lay.status, &pal, &status, &status_right);

        // The chrome is drawn and nothing is over it yet: it is marked for the backdrop (L7).
        if let Some(r) = part {
            // Where the chrome lies is the last whole paint's.
            let within = p.dev_rect(r);
            frost::mark_chrome_within(&mut p, &chrome, within);
            self.sent.painted_part(device_area(within));
        } else {
            let marked = frost::mark_chrome(&mut p, &chrome);
            self.frost.areas = marked.bars;
            self.frost_panes = marked.panes;
            self.frost_playlist = marked.playlist;
            self.frost_corner = marked.corner;
            self.frost_cards = marked.cards;
            self.glass = chrome.glass;
            self.glass_cuts = None;
            self.sent.painted();
        }
        self.prepare_menu_layers(menu_t);
        self.shade_under(popup || tip_want.is_some(), part);
        let mut p = Painter::new(&mut self.bmp, &mut self.gfx, self.scale);
        if let Some(r) = part {
            p.clip(r);
        }
        p.set_frost_key(self.frost.key().copied());
        let anim = &mut self.moving.anim;
        anim.group(motion::MENUS);
        // A closed menu's pixels fade out over what is there now (a menu opening drops them).
        if let Some((ghost, n)) = &self.moving.ghost {
            let g = anim.value_from(("menu-out", *n), 1.0_f32, 0.0, mo.exit);
            if g > 0.0 {
                p.fade(ghost, 1.0 - g);
            }
        }
        // Popup menu last, over everything; a joined one with its control drawn as its tab.
        if let Some(menu) = &mut self.menu {
            let area = Rect::new(0.0, 0.0, w, h);
            let tab = match kind {
                Some(MenuKind::Order) => lay.order,
                _ => lay.menu,
            };
            menu.place_in(&mut p, area);
            let joined = skin.joined && menu::joins(tab, menu.rect());
            let mpal = skin.menu_pal;
            if joined {
                menu::join_under(&mut p, &mpal, &skin.menu, tab);
            }
            menu.draw_in_entering(&mut p, &mpal, area, menu_t, hanging);
            if let Some(key) = open_key {
                drawn = Some((key, hull(menu.drawn_bounds(), tab.inset(-12.0))));
            }
            if joined && menu::join_over(&mut p, &mpal, &skin.menu, tab, menu.rect()) {
                match kind {
                    Some(MenuKind::Order) => {
                        order_text(&mut p, &pal, lay.order, &st, turn);
                    }
                    _ => p.icon(HAMBURGER, 18.0, lay.menu.cx(), lay.menu.cy(), pal.text),
                }
            }
        }
        // The playlist's menu over that: its levels are stacked beside each other. A main menu is
        // joined to its title as the toolbar's menus are to their controls.
        if let Some(ctx) = &mut self.ctx {
            let area = Rect::new(0.0, 0.0, w, h);
            let mpal = skin.menu_pal;
            let tab = bar_menu.and_then(|i| titles.get(i).copied().map(|r| (i, r)));
            let joined = match tab {
                Some((_, t)) if skin.joined => {
                    ctx.layout(&mut p, area);
                    ctx.menu(0).is_some_and(|m| menu::joins(t, m.rect()))
                }
                _ => false,
            };
            if let (true, Some((_, t))) = (joined, tab) {
                menu::join_under(&mut p, &mpal, &skin.menu, t);
            }
            // The playlist's menu opens at the pointer; a main menu hangs from its title.
            let root = if tab.is_some() {
                hanging
            } else {
                MenuEntrance::Drop
            };
            let sides: Vec<bool> = (0..ctx.levels()).map(|k| ctx.leftward(k)).collect();
            let levels = ctx.levels();
            let animates = anim.animates();
            let mut how = |k: usize, path: &[usize]| {
                if k == 0 {
                    return (menu_t, root);
                }
                let id = ("menu-sub", menu_gen, path.to_vec());
                let t = anim.value_from(id, 0.0_f32, 1.0, mo.menu_enter);
                let leftward = sides.get(k).copied().unwrap_or(false);
                (t, MenuEntrance::Side { leftward })
            };
            ctx.draw_levels(&mut p, &mpal, area, 0..1, &mut how);
            if let (Some(key), Some(m)) = (open_key, ctx.menu(0)) {
                let around = tab.map_or(Rect::default(), |(_, t)| t.inset(-12.0));
                drawn = Some((key, hull(m.drawn_bounds(), around)));
            }
            if let (true, Some((i, t))) = (joined, tab)
                && let Some(m) = ctx.menu(0)
                && menu::join_over(&mut p, &mpal, &skin.menu, t, m.rect())
                && let Some(label) = self.bar.label(i)
            {
                menubar::draw_label(&mut p, label, t, pal.text, title_cues);
            }
            if levels > 1
                && animates
                && let Some((_, r)) = drawn
            {
                top_only = whole_or(last_top.take(), part, r).or_else(|| Some(p.snapshot(r)));
            }
            ctx.draw_levels(&mut p, &mpal, area, 1..levels, &mut how);
        }
        if let Some((menu, _)) = &mut self.edit_menu {
            let sides: Vec<bool> = (0..menu.levels()).map(|k| menu.leftward(k)).collect();
            let levels = menu.levels();
            let animates = anim.animates();
            let area = Rect::new(0.0, 0.0, w, h);
            let mut how = |k: usize, path: &[usize]| {
                if k == 0 {
                    return (menu_t, MenuEntrance::Drop);
                }
                let id = ("menu-sub", menu_gen, path.to_vec());
                let t = anim.value_from(id, 0.0_f32, 1.0, mo.menu_enter);
                let leftward = sides.get(k).copied().unwrap_or(false);
                (t, MenuEntrance::Side { leftward })
            };
            menu.draw_levels(&mut p, &skin.menu_pal, area, 0..1, &mut how);
            if let Some(m) = menu.menu(0) {
                drawn = Some((MenuKey::Edit, m.drawn_bounds()));
            }
            if levels > 1
                && animates
                && let Some((_, r)) = drawn
            {
                top_only = whole_or(last_top.take(), part, r).or_else(|| Some(p.snapshot(r)));
            }
            menu.draw_levels(&mut p, &skin.menu_pal, area, 1..levels, &mut how);
        }
        // The covers, pane cards, cast shadows and mdplay menus above carry their own
        // strength. The toolkit overlays below read the scale, including the edit menus
        // drawn internally by the palette and Look form.
        shadow.set(self.toolkit_shadow);
        let window = Rect::new(0.0, 0.0, w, h);
        if let Some(open) = self.palette.as_mut() {
            open.paint(
                &mut p,
                &skin.menu_pal,
                window,
                caption_h,
                caret_on,
                (shadow, self.toolkit_shadow),
            );
        }
        if let Some(form) = &mut self.group_form {
            form.draw(&mut p, &skin, window, caret_on);
        } else if let Some(f) = &mut self.look_form {
            if let Some(style) = menu_form_style {
                lookform::paint_form_behind_menu(
                    f,
                    &mut p,
                    &pal,
                    window,
                    caret_on,
                    style,
                    (shadow, self.toolkit_shadow),
                );
            } else {
                lookform::paint_form(
                    f,
                    &mut p,
                    &pal,
                    window,
                    caret_on,
                    shadow,
                    self.toolkit_shadow,
                );
            }
            if let Some(menu) = &mut self.look_text_menu {
                popup_shadow::draw_menu(
                    menu,
                    &mut p,
                    &skin.menu_pal,
                    window,
                    shadow,
                    self.toolkit_shadow,
                );
            }
        } else if let Some(edit) = &mut self.tag_edit {
            popup_shadow::draw_field_menu(
                &mut edit.input,
                &mut p,
                &skin.menu_pal,
                window,
                shadow,
                self.toolkit_shadow,
            );
        } else if self.palette.is_none()
            && let Some(r) = &mut self.rename
        {
            popup_shadow::draw_field_menu(
                &mut r.input,
                &mut p,
                &skin.menu_pal,
                window,
                shadow,
                self.toolkit_shadow,
            );
        } else if self.palette.is_none()
            && let Some(f) = &mut self.lays.field
        {
            // A saved layout's name field's edit menu (D-070).
            popup_shadow::draw_field_menu(
                &mut f.input,
                &mut p,
                &skin.menu_pal,
                window,
                shadow,
                self.toolkit_shadow,
            );
        }
        // A tooltip over everything (D-064); it never shows with a popup or dialog open, and one
        // still fading out goes at once when one opens (D-133).
        if popup {
            self.tip_fade.clear();
        }
        anim.group(motion::TIP);
        self.tip_drawn = tip::paint_tip(
            &mut p,
            anim,
            &mut self.tip_fade,
            tip_want,
            mo.fade,
            &pal,
            (w, h),
        );
        if self
            .moving
            .ghost
            .as_ref()
            .is_some_and(|(_, n)| self.moving.anim.settled(("menu-out", *n)))
        {
            self.moving.ghost = None;
        }
        self.moving.drawn = drawn;
        self.moving.top_only = top_only;
        // A row drag held at an edge scrolls on the same one-shot frame timer (D-036).
        self.moving.anim_next = self.moving.anim.end_frame();
        self.moving.anim_busy = self.moving.anim_next.is_some();
        self.moving.parts = self.moving_parts();
        self.moving.step = false;
        self.shade_over();
        // The spectrum's frames ride the same timer (D-040); its stream goes when it is not shown.
        self.vis_prepare(&solved);
        let vis_next = self.vis_next();
        if vis_next.is_none() {
            self.vis_rest();
        }
        self.seek_schedule(seek_at);
        self.update_frame_deadline(vis_next);
        self.dirty = false;
    }

    /// Which menu is open, if any (L4: what a change of between two frames opens or closes).
    fn menu_key(&self) -> Option<MenuKey> {
        if let Some(kind) = self.menu_kind() {
            return Some(MenuKey::Toolbar(kind == MenuKind::Order));
        }
        if self.ctx.is_some() && self.pls_menu.is_some() {
            return Some(MenuKey::Playlists(self.pls_menu_gen));
        }
        if self.ctx.is_some() && self.tool_menu.is_some() {
            return Some(MenuKey::ToolItems(self.tool_menu_gen));
        }
        if self.ctx.is_some() && self.pane_menu {
            return Some(MenuKey::Pane(self.pane_menu_gen));
        }
        if self.ctx.is_some() && self.head_menu.is_some() {
            return Some(MenuKey::Head(self.head_menu_gen));
        }
        if self.ctx.is_some() {
            return Some(match self.bar_menu {
                Some(i) => MenuKey::Bar(i, self.ctx_gen),
                None => MenuKey::Context(self.ctx_gen),
            });
        }
        self.edit_menu.as_ref().map(|_| MenuKey::Edit)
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
        if let Some(b) = self.cap_at(x, y) {
            return Hit::Cap(b);
        }
        let lay = self.geom();
        if let Some(i) = menubar::title_at(&self.title_rects(), x, y) {
            return Hit::Title(i);
        }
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
        self.dirty |= self.panes.listening.armed.cancel();
        self.dirty |= self.rating_press.cancel();
        self.dirty |= self.panes.gallery.armed.cancel();
        self.dirty |= self.panes.lyrics.cancel_bar();
        let had_drag = self.edit_drag.is_some()
            || self.split_drag.is_some()
            || self.vol_drag
            || self.seek_drag.is_some()
            || self.playlist.scrollbar_held();
        if self.playlist.scrollbar_held() || self.pressed == Hit::Playlist {
            self.dirty |= self.playlist.scrollbar_cancel();
        }
        // A right button released where no capture brings its up (outside the window) opens
        // nothing later.
        self.right_armed = false;
        self.look_let_go();
        // The palette's query box and a name being edited let go of their drag (and the box's
        // edit menu closes): the shared fields' own answer to a lost press.
        self.palette_let_go();
        self.rename_let_go();
        self.name_let_go();
        self.tag_let_go();
        if self.edit_drag.take().is_some() || self.edit_press.take().is_some() {
            self.dirty = true;
        }
        self.row_drag_cancel();
        // A file drag's marker goes with a lost capture too (D-051).
        self.files_drag_leave();
        self.pls_cancel();
        self.pls_right = None;
        self.pls_middle = None;
        self.tool_right = None;
        self.pane_right = false;
        self.panes.lyrics.right = false;
        self.head_right = None;
        self.head_cancel();
        // A seek drag lost takes its time with it until the pointer moves over the bar (D-133).
        if self.seek_drag.is_some() {
            self.seek_tip_quiet = true;
        }
        if self.vol_drag || self.seek_drag.is_some() || self.pressed != Hit::None {
            self.vol_drag = false;
            self.seek_drag = None;
            self.pressed = Hit::None;
            self.dirty = true;
        }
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
        if let Some(mut tree) = drag.before.as_deref().and_then(Layout::parse) {
            tree.set_gap(self.lay.gap());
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
        self.mouse_move_mods(px, py, left_down, Mods::NONE);
    }

    /// [`mouse_move`](Self::mouse_move), with the modifier keys held at the move (win.rs reads
    /// `MK_SHIFT`/`MK_CONTROL` from the message), for the Look dialog's draggable number rows.
    pub fn mouse_move_mods(&mut self, px: i32, py: i32, left_down: bool, mods: Mods) {
        self.pointer_moved(px, py, left_down, mods);
        // After the move took effect: a menu it opened or a drag it made has no tip (D-064).
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        self.tip_pointer(x, y, left_down);
        self.vis_hover(x, y, left_down);
        self.listening_hover(x, y);
        let over = self.gallery_hit(x, y);
        self.dirty |= self.panes.gallery.hover != over;
        self.panes.gallery.hover = over;
        if !left_down {
            self.dirty |= self.panes.gallery.armed.cancel()
        }
    }

    fn pointer_moved(&mut self, px: i32, py: i32, left_down: bool, mods: Mods) {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        // Always the real last place, so `cursor` answers on the next WM_SETCURSOR whether or not
        // the Look dialog is open.
        self.last_pointer = (x, y);
        // Quieted before this move, not by it (a drag this move abandons stays quiet until the
        // next one, D-133).
        let was_quiet = self.seek_tip_quiet;
        // A move without the left button means a left button-up was missed. While a right press is
        // waiting for its release there is no left press to abandon, and the jitter between the two
        // messages must not cancel the menu the release asks for (D-020).
        if !left_down && !self.right_armed && self.pls_right.is_none() && self.pls_middle.is_none()
        {
            self.cancel_drag();
        }
        if self.modal_form_open() {
            self.look_pointer(x, y, mods);
            return;
        }
        if left_down
            && self.panes.lyrics.drag(
                Some((x, y)),
                mdshared_ui::anim::Clock::now(&self.moving.clock),
            )
        {
            self.dirty = true;
            return;
        }
        if self.tag_pointer((x, y), false, left_down) || self.head_move(x, y) {
            return;
        }
        if self.palette.is_some() {
            self.palette_pointer(x, y);
            return;
        }
        // A press held in a name being edited drags its selection, wherever the pointer goes.
        if self.rename_drag_move(x, y) || self.name_drag_move(x, y) {
            return;
        }
        if self.edit_menu.is_some() {
            self.edit_menu_pointer(x, y);
            return;
        }
        if self.bar_menu_pointer(x, y) {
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
        let lay = self.geom();
        if self.vol_drag {
            self.set_volume_from(&lay, x);
            return;
        }
        if self.seek_drag.is_some() {
            self.seek_glide = None;
            self.seek_drag = self.seek_pos_at(&lay, x);
            self.seek_tip_quiet &= !was_quiet;
            self.dirty = true;
            return;
        }
        if self.playlist.scrollbar_held() {
            let out = self.playlist.scrollbar_move(self.playlist_rect(), x, y);
            self.scrollbar_changed(out.scrolled, out.changed);
            return;
        }
        if self.row_drag_move(x, y) {
            return;
        }
        if self.pls_drag_move(x, y) {
            return;
        }
        if self.editing {
            self.edit_hover_update(x, y);
        }
        self.pls_hover_update(x, y);
        let h = self.hit(x, y);
        if h == Hit::Playlist && !left_down {
            let out = self.playlist.scrollbar_move(self.playlist_rect(), x, y);
            self.dirty |= out.changed;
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
        if h != self.hover || split != self.hover_split || tab != self.hover_tab {
            self.hover = h;
            self.hover_split = split;
            self.hover_tab = tab;
            self.dirty = true;
        }
        // The seek bar's time under the pointer follows it along the bar (D-131): a paint only
        // when what it says or where it stands changes (D-133).
        if h == Hit::Seek {
            self.seek_tip_quiet &= !was_quiet;
            if self.seek_tip_moved(&lay) {
                self.dirty = true;
            }
        }
    }

    pub fn mouse_leave(&mut self) {
        self.dirty |= std::mem::take(&mut self.panes.gallery.hover);
        self.dirty |= self.playlist.scrollbar_leave();
        self.tip_leave();
        self.vis_hover(f32::MIN, f32::MIN, false);
        self.right_armed = false;
        // A right or middle release outside the window is never seen: its press is forgotten.
        self.pls_right = None;
        self.pls_middle = None;
        // The leave has no coordinates. While a Look press is held, real captured moves
        // still reach the form; a far-off stand-in would jump a value/colour to an edge or
        // turn a text click into a drag and break its click sequence (D-047, D-056).
        // With no press or picker open, the stand-in just clears the form's hover.
        self.last_pointer = edit::NO_POINTER;
        let (x, y) = edit::NO_POINTER;
        if !self
            .group_form
            .as_ref()
            .is_some_and(groupform::GroupForm::dragging)
            && (self.look_text_menu.is_some() || (!self.look_held && !self.look_colour_open()))
        {
            self.look_pointer(x, y, Mods::NONE);
        }
        if self.rename_menu_open() {
            self.rename_drag_move(x, y);
        }
        if self.name_menu_open() {
            self.name_drag_move(x, y);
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
        if self.pls_hover.take().is_some() {
            self.dirty = true;
        }
        if self.hover != Hit::None || self.hover_split.is_some() || self.hover_tab.is_some() {
            self.hover = Hit::None;
            self.hover_split = None;
            self.hover_tab = None;
            self.dirty = true;
        }
    }

    pub fn mouse_down(&mut self, px: i32, py: i32) {
        self.mouse_down_mods(px, py, Mods::NONE);
    }

    /// [`mouse_down`](Self::mouse_down), with the modifier keys held at the press, for the Look
    /// dialog's draggable number rows (Shift starts a drag at the fine pace).
    pub fn mouse_down_mods(&mut self, px: i32, py: i32, mods: Mods) {
        self.dirty |= self.playlist.scrollbar_cancel();
        self.reset_caret();
        // The Album art pane's last click is a double click's first only up to its second press.
        if !self.art_second_press {
            self.panes.forget_art_click();
        }
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        self.tip_press(x, y);
        // A pointer press puts the keyboard back on the list and hides the focus ring (D-065).
        self.tab_focus_pointer();
        self.last_pointer = (x, y);
        self.right_armed = false;
        self.closing_click = false;
        // A refused sort's note has been read: the next press takes it away (D-058).
        if self.playlist_note.take().is_some() {
            self.dirty = true;
        }
        if self.modal_form_open() {
            self.look_press(x, y, mods, 1);
            return;
        }
        if self.tag_press((x, y), mods, false) {
            return;
        }
        if self.palette.is_some() {
            self.palette_press(x, y, mods, 1);
            return;
        }
        // A name being edited takes a press in its field; anywhere else the press keeps the name
        // typed and goes on.
        if self.rename_press(x, y, mods) {
            return;
        }
        // A saved layout's name in the banner (D-070): its field, or its open edit menu.
        if self.name_press(x, y, mods) {
            return;
        }
        if self.edit_menu.is_some() {
            self.edit_menu_press(x, y);
            return;
        }
        if self.bar_menu_press(x, y) {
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
        if self.editing && self.edit_mouse_down(x, y, mods) {
            return;
        }
        let lay = self.geom();
        let main = self.main_rect();
        let solved = self.lay.solve(main);
        let splitter = if main.contains(x, y) && !self.dividers_locked() {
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
        if self.pls_mouse_down(x, y) {
            return;
        }
        if self.head_mouse_down(x, y) {
            self.pressed = Hit::None;
            return;
        }
        let h = self.hit(x, y);
        if let Hit::Title(i) = h {
            self.open_bar(i, false);
            return;
        }
        // The Album art pane: its next picture (D-120). Not in Layout Editing Mode, which took
        // its presses above.
        if h == Hit::None
            && !self.art_second_press
            && (self.listening_press(x, y) || self.lyric_press(x, y) || self.pane_left_down(x, y))
        {
            self.pressed = Hit::None;
            return;
        }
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
            Hit::Playlist => {
                self.playlist_keys = true;
                if let Some(r) = self.playlist_rect() {
                    let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
                    let bar = self.playlist.scrollbar_press(r, x, y, now);
                    if bar.over {
                        self.cancel_show_playing();
                        self.scrollbar_changed(bar.scrolled, bar.changed);
                        return;
                    }
                    if !mods.ctrl
                        && !mods.shift
                        && let Some(row) = self.playlist.disclosure_at(r, x, y)
                    {
                        self.pressed = Hit::None;
                        self.cancel_show_playing();
                        self.dirty |= self.playlist.toggle_header(row);
                        self.reload_playlist();
                        return;
                    }
                    if let Some(hit) = self.rating_at(x, y) {
                        self.rating_press.press(hit);
                        self.pressed = Hit::None;
                        return;
                    }
                    if self.playlist.row_at(r, x, y).is_some() {
                        self.tag_column = self
                            .playlist
                            .head_column_at(r, x)
                            .and_then(|i| self.playlist.columns().get(i))
                            .filter(|c| c.edit_field().is_some())
                            .map(|c| c.id.clone());
                    }
                    // A Ctrl click toggles its row, and with Shift adds the range from the anchor;
                    // neither starts a drag (D-085).
                    if mods.ctrl
                        && let Some(item) = self.playlist.row_at(r, x, y)
                    {
                        self.ctrl_press(item, mods.shift);
                        self.pressed = Hit::None;
                        return;
                    }
                    // A press on an album's header selects the album (Shift adds it, Ctrl
                    // toggles it) (D-085).
                    if let Some((first, count)) = self.playlist.header_at(r, x, y) {
                        self.header_press(first, count, mods);
                        return;
                    }
                    // A Shift click extends from the anchor as the keys do, and starts no drag
                    // (D-052). On the scrollbar it is no row's press: as before.
                    if mods.shift
                        && let Some(item) = self.playlist.row_at(r, x, y)
                    {
                        // The user has taken hold of the view, as a press on a row does: a
                        // playing row asked for earlier is not wanted (D-050).
                        self.cancel_show_playing();
                        let anchor = self
                            .sel_anchor
                            .or_else(|| self.playlist.focus())
                            .unwrap_or(item);
                        self.select_span(anchor, item);
                        self.pressed = Hit::None;
                        return;
                    }
                    if let Some(row) = self.playlist.row_at(r, x, y) {
                        self.row_press(row, x, y);
                    } else {
                        self.cancel_show_playing();
                        self.reload_playlist();
                    }
                }
            }
            Hit::Volume => {
                self.vol_drag = true;
                self.vol_glide = false;
                self.set_volume_from(&lay, x);
            }
            Hit::Seek if self.st.play.playing && self.st.play.seekable => {
                self.seek_drag = self.seek_pos_at(&lay, x);
                let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
                self.seek_glide =
                    Some(now + self.skin.motion.scale(mdshared_ui::anim::fluent::FAST));
            }
            _ => {}
        }
        self.dirty = true;
    }

    /// A double click: the second press (which selects as any click does), then play the row.
    #[cfg(test)]
    pub fn double_click(&mut self, px: i32, py: i32) {
        self.double_click_mods(px, py, Mods::NONE);
    }

    /// [`double_click`](Self::double_click), with the modifier keys held at the press: a Shift-held
    /// double click on a draggable number row starts its drag at the fine pace.
    pub fn double_click_mods(&mut self, px: i32, py: i32, mods: Mods) {
        // Its first press came through `mouse_down_mods`, which hid a tip and a ring (D-064,
        // D-065); the second goes there too below.
        if self.closing_click {
            return;
        }
        // The Album art pane's last click, kept only for a second press that reaches the pane.
        let art_click = self.panes.take_art_click();
        self.reset_caret();
        if self.modal_form_open() {
            self.look_press(px as f32 / self.scale, py as f32 / self.scale, mods, 2);
            return;
        }
        if self.palette.is_some() {
            self.palette_press(px as f32 / self.scale, py as f32 / self.scale, mods, 2);
            return;
        }
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        // The first press already toggled the disclosure.
        if !mods.shift
            && !mods.ctrl
            && !self.editing
            && !self.popup_open()
            && self
                .playlist_rect()
                .is_some_and(|r| self.playlist.disclosure_at(r, x, y).is_some())
        {
            return;
        }
        // The field counts its own clicks: this second press selects a word there.
        if self.tag_press((x, y), mods, false) || self.rename_press(x, y, mods) {
            return;
        }
        // The second press does not cycle the Album art pane's picture again (D-120); set only
        // around this call, so a double click taken above leaves the next single click cycling.
        self.art_second_press = true;
        self.panes.put_art_click(art_click);
        self.mouse_down_mods(px, py, mods);
        self.art_second_press = false;
        if self.editing || self.popup_open() {
            return;
        }
        if self.pls_double_click(x, y) {
            return;
        }
        // On the Album art pane: foobar2000's viewer (D-120).
        if self.pane_double_click(x, y) {
            return;
        }
        if self.pressed != Hit::Playlist {
            return;
        }
        let Some(r) = self.playlist_rect() else {
            return;
        };
        // The scrollbar is not a row: a double click on it scrolls, it does not play.
        if self.playlist.on_scrollbar(r, x, y) || self.rating_at(x, y).is_some() {
            return;
        }
        // A header's double click plays its album's first item; with Shift or Ctrl it only
        // selected, as an item's Shift double click does (D-052, D-085).
        if !mods.shift && !mods.ctrl && self.header_double_click(r, x, y) {
            return;
        }
        // On an album's cover: foobar2000's viewer for it, not the row beside it played (D-120).
        if let Some(item) = self.playlist.cover_at(r, x, y) {
            self.pending.push(Action::ArtView(ArtView::Item(item)));
            self.dirty = true;
            return;
        }
        if mods.ctrl {
            return;
        }
        if let Some(row) = self.playlist.row_at(r, x, y) {
            // The press above already selected it; this is the second click's own act.
            self.pending.push(Action::PlPlay(row));
            self.dirty = true;
        }
    }

    /// Selects one playlist row here and now, and asks foobar2000 to match. It becomes the anchor
    /// Shift extends from (D-052).
    fn select_row(&mut self, row: usize) {
        self.playlist.mark_selected(row);
        self.sel_anchor = Some(row);
        self.md_focus = Some(row);
        self.pending.push(Action::PlSelect(row));
        self.dirty = true;
    }

    /// Selects the items from `anchor` to `target` (either order) and focuses `target`: what Shift
    /// with the list keys and a Shift click do, as Default UI's playlist does. One host call for
    /// the whole range; the anchor stays where it was (D-052).
    fn select_span(&mut self, anchor: usize, target: usize) {
        let first = anchor.min(target);
        let count = anchor.max(target) - first + 1;
        self.playlist.mark_range(first, count, target);
        // The anchor stays for the next Shift key. Storing it matters when there was none to
        // begin with (the focus stood in for it, after a playlist change say): without it, every
        // further Shift key would extend from the focus and slide the range along.
        self.sel_anchor = Some(anchor);
        self.md_focus = Some(target);
        self.pending.push(Action::PlRange(first, count, target));
        self.dirty = true;
    }

    pub fn mouse_up(&mut self, px: i32, py: i32) {
        self.last_pointer = (px as f32 / self.scale, py as f32 / self.scale);
        let on_row = self.on_bar_row(py as f32 / self.scale);
        self.release(px, py);
        // A click elsewhere ends the keyboard's stay on the titles and hides a bar Alt showed;
        // only now, so the click was read in the places it was made in. One on the bar's own row
        // keeps it, as the prototype does.
        if self.bar_menu.is_none() && !on_row {
            self.bar_leave();
        }
        self.edit_chip_refresh();
    }

    fn release(&mut self, px: i32, py: i32) {
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        if self.listening_release(x, y) {
            return;
        }
        if self.rating_press.is_armed() {
            let hit = self.rating_at(x, y);
            if let Some((row, value)) = self.rating_press.release(hit.as_ref())
                && let Ok(row) = i32::try_from(row)
            {
                self.pending.push(Action::TrackCommand(row, value));
            }
            return;
        }
        if self.panes.gallery.armed.is_armed() {
            let over = self.gallery_hit(x, y);
            if self
                .panes
                .gallery
                .armed
                .release(over.then_some(&()))
                .is_some()
            {
                self.gallery_toggle()
            }
            self.dirty = true;
            return;
        }
        if self
            .panes
            .lyrics
            .release(x, y, mdshared_ui::anim::Clock::now(&self.moving.clock))
        {
            self.dirty = true;
            return;
        }
        if self.tag_pointer((x, y), true, false) {
            return;
        }
        if (self.playlist.scrollbar_held() || self.pressed == Hit::Playlist)
            && self.playlist.scrollbar_release(self.playlist_rect(), x, y)
        {
            self.pressed = Hit::None;
            self.dirty = true;
            return;
        }
        if self.closing_click {
            return;
        }
        if self.modal_form_open() {
            self.look_release(x, y);
            self.closing_click = !self.modal_form_open();
            return;
        }
        if self.palette.is_some() {
            self.palette_release(x, y);
            return;
        }
        if self.rename_release(x, y) || self.name_release(x, y) {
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
        if self.row_release() {
            self.pressed = Hit::None;
            return;
        }
        if self.pls_release(x, y) {
            self.pressed = Hit::None;
            return;
        }
        if self.head_release(x, y) {
            self.pressed = Hit::None;
            return;
        }
        let pressed = std::mem::replace(&mut self.pressed, Hit::None);
        self.vol_drag = false;
        if let Some(pos) = self.seek_drag.take() {
            self.pending.push(Action::Seek(pos));
            let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
            self.position_set(pos, now);
        } else if pressed != Hit::None && pressed == self.hit(x, y) {
            let lay = self.geom();
            match pressed {
                Hit::Button(i) => {
                    let cmd = self.button_command(i);
                    self.pending.push(Action::Pb(cmd));
                }
                Hit::Order => self.open_order_menu(&lay),
                Hit::Menu => self.open_main_menu(&lay),
                Hit::Cap(b) => self.press_cap(b),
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
        // a's new extent in px; `b` is whatever the pair leaves. The path is the drawn tree's:
        // hidden children between the two keep their fractions (D-071).
        if self
            .lay
            .set_boundary_shown(&path, index, pointer - grab - start, avail)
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
        self.tip_hide();
        if self.tag_wheel((x, y), notches) {
            return;
        }
        if self.rename_menu_wheel(x, y, notches) || self.name_menu_wheel(x, y, notches) {
            return;
        }
        // The field would scroll away from its tab or row: the name typed is kept.
        self.rename_commit();
        if self.modal_form_open() {
            self.look_wheel(x, y, notches);
            return;
        }
        if self.palette.is_some() {
            self.palette_wheel(notches);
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
        if self.pls_wheel(x, y, notches) {
            return;
        }
        if !self.editing
            && (self.listening_wheel(x, y, notches)
                || self.lyric_scroll(x, y, notches)
                || self.pane_wheel(x, y, notches))
        {
            return;
        }
        if self.hit(x, y) == Hit::Volume {
            let db = wheel_volume(self.st.volume, notches);
            self.st.volume = db;
            self.vol_glide = true;
            self.pending.push(Action::Volume(db));
            self.dirty = true;
        } else if let Some(r) = self.playlist_rect()
            && r.contains(x, y)
        {
            // The wheel scrolls the rows; a notch moves three of them. A playing row asked for
            // while the groups were building is not wanted once the user scrolls (D-050).
            self.playlist.interrupt_track_repeat();
            self.cancel_show_playing();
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
        self.reset_caret();
        const VK_ESCAPE: u32 = 0x1B;
        const VK_RETURN: u32 = 0x0D;
        const VK_UP: u32 = 0x26;
        const VK_DOWN: u32 = 0x28;
        // A key hides a tooltip, as Windows' do (D-064).
        self.tip_hide();
        self.popup_at_key = self.popup_open();
        if self.head_drag.is_some() {
            if vk == VK_ESCAPE {
                self.head_cancel();
            }
            return true;
        }
        if self.tag_edit.is_some() {
            return self.tag_key(vk, mods);
        }
        // A row drag owns the keyboard, as Default UI's drag loop does: Escape drops it, any other
        // key does nothing (no list key moving the selection it carries, no menu opening).
        if self.row_dragging() {
            if vk == VK_ESCAPE {
                self.row_drag_cancel();
            }
            return true;
        }
        // A moving tab holds the keyboard the same way.
        if self.pls_dragging() {
            if vk == VK_ESCAPE {
                self.pls_cancel();
            }
            return true;
        }
        if self.modal_form_open() {
            return self.look_key(vk, mods);
        }
        if self.palette.is_some() {
            return self.palette_key(vk, mods);
        }
        if self.rename.is_some() && self.rename_key(vk, mods) {
            return true;
        }
        // A saved layout's name or deletion asked for in the banner (D-070), with no menu open.
        if self.editing && self.edit_menu.is_none() && self.layouts_key(vk, mods) {
            return true;
        }
        if self.edit_menu.is_some() {
            return self.edit_menu_key(vk, mods);
        }
        if vk == bar::VK_F10 && !mods.shift && !mods.ctrl && self.f10() {
            return true;
        }
        if self.ctx.is_some() && self.bar_menu_key(vk) {
            return true;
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
        if let Some(used) = self.bar_focus_key(vk, mods) {
            return used;
        }
        if self.editing {
            // The list keys are off while editing; the mode's own keys are consumed here.
            return self.edit_key(vk, mods);
        }
        // A tab strip with the keyboard takes its arrows (D-065).
        if let Some(used) = self.tab_focus_key(vk, mods) {
            return used;
        }
        if vk == 0x71 && mods == Mods::NONE {
            return self.start_tag_edit();
        }
        // Shift is the list's own: with the arrows, the pages, Home and End it extends the
        // selection from its anchor, as Default UI's playlist does (D-052). Ctrl and Alt stay
        // foobar2000's shortcuts, so everything they are bound to is untouched.
        if mods.ctrl || mods.alt {
            return false;
        }
        self.list_keys(vk, mods.shift)
    }

    /// The list keys, when the playlist is what the keyboard is pointed at. Arrow, page, Home and
    /// End move the focus and select, Enter plays: all of it through foobar2000's own playlist, so
    /// its default action runs. With `shift` the move selects the range from the anchor to the new
    /// focus instead of the one item (D-052). Returns whether the key was consumed.
    fn list_keys(&mut self, vk: u32, shift: bool) -> bool {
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
        if !shift && matches!(vk, 0x25 | 0x27) {
            if !self.playlist.fold_focused(r, vk == 0x27) {
                return false;
            }
            self.cancel_show_playing();
            self.reload_playlist();
            self.dirty = true;
            return true;
        }
        let at = self.playlist.focus().unwrap_or(0);
        let page = playlist::page(r);
        // Page keys measure a page in display rows, including headers and pads. A collapsed
        // header is also a stop for item navigation (D-050, D-199).
        let page_rows = if vk == VK_PRIOR {
            -(page as f32)
        } else {
            page as f32
        };
        let target = match vk {
            VK_UP => self.playlist.page_item(at, 1, false),
            VK_DOWN => self.playlist.page_item(at, 1, true),
            VK_PRIOR => self.playlist.page_item(at, page, false),
            VK_NEXT => self.playlist.page_item(at, page, true),
            VK_HOME => self.playlist.edge_item(false),
            VK_END => self.playlist.edge_item(true),
            // Shift and Enter play nothing of mdplay's: whatever foobar2000 binds it to runs.
            VK_RETURN if !shift => {
                self.pending.push(Action::PlPlay(at));
                self.dirty = true;
                return true;
            }
            _ => return false,
        }
        .unwrap_or(at);
        self.playlist.interrupt_track_repeat();
        let already_selected = !shift
            && self.sel_anchor == Some(target)
            && self.playlist.focus() == Some(target)
            && self.playlist.is_sole_selection(target);
        if shift {
            // The anchor is the item last reached without Shift, or the focus when there is none
            // yet (the keyboard's first Shift key after a playlist switch, say).
            let anchor = self
                .sel_anchor
                .or_else(|| self.playlist.focus())
                .unwrap_or(target);
            self.select_span(anchor, target);
        } else if !already_selected {
            // Even at an end, a bare key collapses the selection and makes this item its anchor.
            self.select_row(target);
        }
        // Both selection actions refresh after the host call, including rows brought into view.
        let paged = matches!(vk, VK_PRIOR | VK_NEXT) && self.playlist.scroll_by(page_rows, r);
        if self.playlist.reveal(r) || paged {
            self.cancel_show_playing();
            self.dirty = true;
            if already_selected {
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
        self.menu.is_some()
            || self.ctx.is_some()
            || self.edit_menu.is_some()
            || self.modal_form_open()
            || self.palette.is_some()
            || self.rename_menu_open()
            || self.name_menu_open()
            || self.tag_menu_open()
    }

    /// An inner popup can close while the Look dialog still owns the keyboard. Its closing
    /// key must not repeat into the form (or reopen the Apply/Cancel picker).
    pub fn text_popup_depth(&self) -> u8 {
        u8::from(self.look_colour_open())
            + u8::from(
                self.look_text_menu.is_some()
                    || self.rename_menu_open()
                    || self.name_menu_open()
                    || self.tag_menu_open(),
            )
            + u8::from(
                self.group_form
                    .as_ref()
                    .is_some_and(groupform::GroupForm::menu_open),
            )
    }

    pub fn text_fields_open(&self) -> bool {
        self.modal_form_open()
            || self.palette_open()
            || self.rename_open()
            || self.name_field_open()
            || self.tag_edit.is_some()
    }

    pub fn text_focus_lost(&mut self) {
        self.tag_cancel();
        self.head_cancel();
        self.look_close_text_menu();
        self.look_cancel();
        self.palette_cancel();
        if let Some(rename) = &mut self.rename {
            self.dirty |= rename.input.is_dragging();
            self.dirty |= rename.input.cancel();
        }
        self.name_let_go();
    }

    /// How long the pointer rests on a row before its submenu opens: the look's.
    pub fn submenu_delay_ms(&self) -> u32 {
        self.skin.submenu_delay_ms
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
        self.panes.forget_art_click();
        self.tip_press(px as f32 / self.scale, py as f32 / self.scale);
        self.tab_focus_pointer();
        self.reset_caret();
        // The Look dialog has the pointer: nothing under it is selected or opened.
        if self.modal_form_open() {
            self.look_right_press(px as f32 / self.scale, py as f32 / self.scale);
            return;
        }
        // The palette too; a right press outside its card closes it, as a left one does, and one
        // on its query box opens the box's edit menu.
        if self.palette.is_some() {
            // Its release must not act on a press from before the palette opened.
            self.pls_right = None;
            self.tool_right = None;
            self.pane_right = false;
            self.panes.lyrics.right = false;
            self.right_armed = false;
            let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
            self.palette_right_press(x, y);
            return;
        }
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        // A right press whose release was never seen is not this one's.
        self.pls_right = None;
        self.tool_right = None;
        self.pane_right = false;
        self.panes.lyrics.right = false;
        self.head_right = None;
        if self.tag_press((x, y), Mods::NONE, true) {
            return;
        }
        if self.rename_right_press(x, y) || self.name_right_press(x, y) {
            return;
        }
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
        // The main menu's Panes, open out of the mode: a press inside is its, outside closes it.
        if self.edit_menu.is_some() {
            let inside = self.edit_menu.as_mut().is_some_and(|(c, _)| c.press(x, y));
            if !inside {
                self.close_edit_menu();
            }
            self.dirty = true;
            return;
        }
        if self.ctx.is_some() {
            let inside = self.ctx.as_mut().is_some_and(|c| c.press(x, y));
            if inside {
                self.dirty = true;
                return;
            }
            // The press missed every level. A main menu only closes: a hidden bar's row goes
            // with it and the rows under the pointer move, so nothing is selected by it.
            if self.bar_menu.is_some() {
                self.close_context();
                return;
            }
            // It closes the menu here; the playlist press below is what opens the new one at this
            // row when the button comes up (D-020).
            self.close_context();
        }
        // A drag in progress owns the pointer.
        if self.pressed != Hit::None
            || self.vol_drag
            || self.seek_drag.is_some()
            || self.split_drag.is_some()
            || self.playlist.scrollbar_held()
            || self.row_drag.is_some()
            || self.pls_press.is_some()
        {
            return;
        }
        if self.pls_right_down(x, y)
            || self.tool_right_down(x, y)
            || self.head_right_down(x, y)
            || self.pane_right_down(x, y)
            || self.vis_right_down(x, y)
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
                self.sel_anchor = Some(i);
                self.md_focus = Some(i);
                self.pending.push(Action::PlCtxSelect(i, 1));
            }
            Some(playlist::rows::Row::Header(_) | playlist::rows::Row::Sub(_)) => {
                // A header means its album, as Default UI's list treats it; Shift extends from its
                // first item then (D-052). A subgroup's header means its subgroup (D-190).
                let (start, len) = self.playlist.header_at(r, x, y).unwrap_or((0, 0));
                if len > 0 {
                    self.sel_anchor = Some(start);
                    self.md_focus = Some(start);
                }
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
        if self.tag_edit.is_some() {
            return;
        }
        let (x, y) = (px as f32 / self.scale, py as f32 / self.scale);
        self.last_pointer = (x, y);
        if self.modal_form_open() || self.palette.is_some() {
            return;
        }
        if self.editing {
            self.edit_right_up(x, y);
            self.edit_chip_refresh();
            return;
        }
        if self.edit_menu.is_some() {
            self.right_armed = false;
            self.edit_menu_release(x, y);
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
        if self.pls_right_up(x, y)
            || self.tool_right_up(x, y)
            || self.head_right_up(x, y)
            || self.pane_right_up(x, y)
            || self.vis_right_up(x, y)
        {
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
        if self.modal_form_open() {
            if self.look_text_menu.is_none() {
                self.look_keyboard_menu();
            }
            return;
        }
        if self.tag_edit.is_some() {
            self.tag_key(0x5d, Mods::NONE);
            return;
        }
        if self.popup_open()
            || self.row_dragging()
            || self.pls_dragging()
            || self.rename.is_some()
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
        let Some(row) = self.playlist.focus_rect(r) else {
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
        let Some(mut root) = ctxmenu::tree(&rows) else {
            return false;
        };
        for node in &mut root.nodes {
            node.danger = matches!(node.kind, ctxmenu::Entry::Command(pledit::OWN_REMOVE));
        }
        let Some(cascade) =
            ctxmenu::Cascade::new(root, x, y, keyboard).map(|c| c.with_look(self.skin.menu))
        else {
            return false;
        };
        self.ctx = Some(cascade);
        self.ctx_gen = generation;
        self.pls_menu = None;
        self.tool_menu = None;
        self.pane_menu = false;
        self.head_menu = None;
        self.menu = None;
        self.dirty = true;
        true
    }

    /// Closes the menu and releases the one the shim keeps.
    pub fn close_context(&mut self) {
        // The playlists' menu: only its contents part is the shim's (D-080).
        if let Some(m) = self.pls_menu.take() {
            self.release_pls_menu(&m);
            if self.ctx.take().is_some() {
                self.dirty = true;
            }
            self.right_armed = false;
            return;
        }
        // The toolbar's own menus: nothing of them is the shim's.
        if self.tool_menu.take().is_some()
            || std::mem::take(&mut self.pane_menu)
            || self.head_menu.take().is_some()
        {
            if self.ctx.take().is_some() {
                self.dirty = true;
            }
            self.right_armed = false;
            return;
        }
        if self.ctx.take().is_some() {
            self.pending.push(Action::CtxClose(self.ctx_gen));
            self.dirty = true;
        }
        // A main menu's bar, when Alt showed it, goes with its menu.
        if self.bar_menu.take().is_some() {
            self.bar.shown = false;
            self.dirty = true;
        }
        self.right_armed = false;
    }

    /// Runs a command of the open menu: only the run is queued, since a close before it would
    /// release the menu the run needs.
    fn choose_context(&mut self, id: u32) {
        if let Some(target) = self.pls_menu.take() {
            self.ctx = None;
            self.run_pls_menu(target, id);
            return;
        }
        if let Some(target) = self.tool_menu.take() {
            self.ctx = None;
            self.run_tool_menu(target, id);
            return;
        }
        if std::mem::take(&mut self.pane_menu) {
            self.ctx = None;
            self.pane_command(id);
            return;
        }
        if let Some(col) = self.head_menu.take() {
            self.ctx = None;
            self.run_head_menu(col, id);
            return;
        }
        // Default UI's own rows at the top of the playlist's menu: mdplay's actions, and the menu
        // foobar2000 built is let go (D-085).
        if self.bar_menu.is_none()
            && let Some(act) = self.own_command(id)
        {
            self.ctx = None;
            self.pending.push(Action::CtxClose(self.ctx_gen));
            self.pending.push(act);
            self.dirty = true;
            return;
        }
        self.ctx = None;
        if self.bar_menu.take().is_some() {
            self.bar.shown = false;
        }
        self.pending.push(Action::CtxRun {
            generation: self.ctx_gen,
            id,
        });
        self.dirty = true;
    }

    /// The window lost the pointer's reason to show a popup (focus, a modal state, the frame): the
    /// playlist's menu closes, and so do the order dropdown, the main menu and a tooltip.
    pub fn close_popups_on_deactivate(&mut self) {
        self.cancel_scrollbar();
        // A name being edited keeps what was typed, as an edit box losing the focus does.
        self.rename_commit();
        self.text_focus_lost();
        // A right or middle release elsewhere (the title bar, another window) is never seen.
        self.pls_right = None;
        self.pls_middle = None;
        self.tool_right = None;
        self.pane_right = false;
        self.panes.lyrics.right = false;
        self.palette_close();
        self.close_context();
        self.close_edit_menu();
        // The toolbar's own menus (the order dropdown, ☰) close as foobar2000's do (D-062).
        if self.menu.is_some() {
            self.close_menu();
        }
        self.tip_hide();
        self.bar_leave();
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
                    Action::PlRange(f, n, i) => host::pl_select_range(*f, *n, *i),
                    Action::PlPlay(i) => host::pl_play(*i),
                    Action::TrackCommand(row, cmd) => {
                        host::track_command(*row, *cmd);
                    }
                    Action::Article(_) => {}
                    Action::PlCtxSelect(f, n) => host::pl_context_select(*f, *n),
                    Action::PlMove(to) => {
                        host::pl_move_selection(*to);
                    }
                    Action::PlAdd(paths, to) => {
                        host::pl_add_paths(paths, *to);
                    }
                    Action::PlSelectMod(..)
                    | Action::PlRemove(_)
                    | Action::PlCopy(_)
                    | Action::PlPaste
                    | Action::PlUndo(_) => {
                        let len = host::pl_count();
                        let answer = pledit::run_edit(act);
                        // foobar2000 reports a change of the items from inside the call; the fake
                        // does not, so it is delivered here as win.rs would deliver it.
                        if host::pl_count() != len || matches!(act, Action::PlUndo(_)) {
                            self.event(host::EV_PLAYLIST, 0.0);
                        }
                        if let Some((kind, answer)) = answer {
                            self.edit_done(kind, answer);
                        }
                    }
                    Action::PlFieldCommit(value) => {
                        self.tag_write_done(host::pl_field_commit(value))
                    }
                    Action::PlSort(col, desc) => {
                        // foobar2000 reports the reorder from inside the sort, where the app is
                        // not borrowed in win.rs but is here: the event is latched as win.rs
                        // would latch one, and `run_sort` delivers it as there.
                        let latched = std::cell::Cell::new(false);
                        let script = self.sort_script(*col);
                        let answer = plhead::run_sort(
                            script.as_deref(),
                            *desc,
                            || {
                                if latched.take() {
                                    self.event(host::EV_PLAYLIST, 0.0);
                                }
                            },
                            |s, d| {
                                let a = host::pl_sort(s, d);
                                latched.set(a == host::Sorted::Done);
                                a
                            },
                        );
                        self.sort_done(*col, *desc, answer);
                    }
                    Action::PlsActivate(i) => host::pls_activate(*i),
                    Action::PlsCreate(at) => {
                        host::pls_create(*at);
                    }
                    Action::PlsRename(i, name) => {
                        host::pls_rename(*i, name);
                    }
                    Action::PlsRemove(i) => {
                        host::pls_remove(*i);
                    }
                    Action::PlsMove(from, to) => {
                        host::pls_move(*from, *to);
                    }
                    Action::PlsSend(i) => {
                        host::pls_send(*i);
                    }
                    Action::PlsMenu(ask) => {
                        if let Some(data) = host::pls_menu_read_for(ask.named()) {
                            let generation = data.contents.as_ref().map_or(0, |c| c.0);
                            if !self.show_pls_menu(ask, data) && generation != 0 {
                                host::ctx_close(generation);
                            }
                        }
                    }
                    Action::PlsSave(i) => {
                        host::pls_save(*i);
                    }
                    Action::PlsSaveAll => {
                        host::pls_save_all();
                    }
                    Action::PlsLoad => {
                        host::pls_load();
                    }
                    Action::PlsRestore(id) => {
                        host::pls_restore(*id);
                    }
                    Action::PlsRecycledClear => host::pls_recycled_clear(),
                    Action::PlsLockShow(i) => {
                        host::pls_lock_show(*i);
                    }
                    Action::ShowNowPlaying => {
                        // A drag, a rename or Layout Editing Mode holds the view: no playlist is
                        // switched under the user's hands and nothing is shown (D-050).
                        if self.view_held() {
                            continue;
                        }
                        // The playlist that plays becomes the active one, then its playing row is
                        // shown. In the tests the fake keeps one playlist's items whatever is
                        // active, so the row shown is the same one (D-050).
                        let (_, active, playing) = host::pls_read();
                        if let Some(p) = playing
                            && active != Some(p)
                        {
                            host::pls_activate(p);
                        }
                        self.show_playing_row();
                    }
                    Action::CtxOpen {
                        x,
                        y,
                        full,
                        keyboard,
                    } => {
                        if let Some((generation, rows)) = host::ctx_build(*full)
                            && !self.show_context_menu(
                                generation,
                                pledit::with_own_rows(rows, host::pl_can_paste()),
                                *x,
                                *y,
                                *keyboard,
                            )
                        {
                            host::ctx_close(generation);
                        }
                    }
                    Action::CtxRun { generation, id } => {
                        host::ctx_run(*generation, *id);
                    }
                    Action::CtxClose(generation) => host::ctx_close(*generation),
                    Action::BarOpen { menu, keyboard } => {
                        if let Some((generation, rows)) = host::mm_build(*menu, false)
                            && !self.show_bar_menu(*menu, generation, rows, *keyboard)
                        {
                            host::ctx_close(generation);
                        }
                    }
                    Action::PaletteOpen if self.palette.is_none() => {
                        if let Some((generation, rows)) = host::mm_build_all(false)
                            && !self.show_palette(generation, rows)
                        {
                            host::ctx_close(generation);
                        }
                    }
                    Action::ArtView(v) => {
                        v.open();
                    }
                    _ => {}
                }
            }
            self.refresh();
        }
    }

    /// The typed character (`WM_CHAR`), which is what the layout typed. True when the menu used it.
    pub fn char_in(&mut self, ch: char) -> bool {
        if !ch.is_control() {
            self.reset_caret();
        }
        if self.tag_char(ch) {
            return true;
        }
        // A row drag holds the keyboard: a character (a title's letter while the bar has the
        // keys) does nothing, as its key did nothing.
        if self.row_dragging() || self.pls_dragging() {
            return true;
        }
        if self.modal_form_open() {
            return self.look_char(ch);
        }
        if self.palette.is_some() {
            return self.palette_char(ch);
        }
        if self.rename.is_some() {
            return self.rename_char(ch);
        }
        if self.edit_menu.is_none() && self.layouts_char(ch) {
            return true;
        }
        if self.edit_menu.is_some() {
            return self.edit_menu_char(ch);
        }
        if self.ctx.is_none() {
            return self.bar_focus_char(ch);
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
        let action = match c {
            Choice::EditLayout => {
                self.toggle_edit();
                return;
            }
            Choice::Panes => {
                self.open_panes_menu();
                return;
            }
            Choice::Look => {
                self.open_look();
                return;
            }
            Choice::Palette => {
                self.open_palette();
                return;
            }
            Choice::Order(i) => Action::Order(i),
            Choice::Preferences => Action::Cmd(host::CMD_PREFERENCES),
            Choice::SwitchDefault => Action::Cmd(host::CMD_SWITCH_DEFAULT_UI),
            Choice::Exit => Action::Cmd(host::CMD_EXIT),
        };
        // Native dialog construction occupies the UI thread before its message loop starts.
        if let Action::Cmd(cmd @ (host::CMD_PREFERENCES | host::CMD_SWITCH_DEFAULT_UI)) = action
            && self.moving.drawn.is_some()
            && self.moving.anim.animates()
        {
            self.moving.dialog_after_menu = Some(cmd);
        } else {
            self.pending.push(action);
        }
    }

    pub fn release_menu_dialog(&mut self, visible: bool) -> bool {
        if self.moving.dialog_after_menu.is_some()
            && (!visible
                || self.menu_key().is_some()
                || (self.moving.drawn.is_none() && self.moving.ghost.is_none()))
            && let Some(cmd) = self.moving.dialog_after_menu.take()
        {
            self.pending.push(Action::Cmd(cmd));
            return true;
        }
        false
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
                // One order of several: the toolkit's radio dot, not a check (D-063, D-090).
                Item::new(Choice::Order(i as i32), n.clone())
                    .radio(i as i32 == self.st.order_active)
            })
            .collect();
        self.menu = Some(self.toolbar_menu(items, lay.order, false));
    }

    fn open_main_menu(&mut self, lay: &Lay) {
        let items = vec![
            Item::new(Choice::EditLayout, "Edit layout").checked(self.editing),
            Item::new(Choice::Look, "Look..."),
            Item::new(Choice::Preferences, "Preferences..."),
            Item::new(Choice::SwitchDefault, "Switch to Default UI..."),
            Item::new(Choice::Palette, "Command palette...").hint("Ctrl+Shift+P"),
            Item::new(Choice::Panes, "Panes"),
            Item::new(Choice::Exit, "Exit").sep().icon(glyph::POWER),
        ];
        let items = items.into_iter().map(Into::into).collect();
        self.menu = Some(self.toolbar_menu(items, lay.menu, true));
    }

    /// A menu a toolbar control opens: flush under it when menus are joined (it is then drawn as
    /// the menu's tab), else 4 px below it, at its left or (`right`) its right edge.
    fn toolbar_menu(
        &self,
        items: Vec<MarkedItem<Choice>>,
        control: Rect,
        right: bool,
    ) -> Menu<Choice> {
        let x = if right { control.right() } else { control.x };
        let menu = if self.skin.joined {
            Menu::new_marked(items, x, control.bottom(), right).around(control)
        } else {
            Menu::new_marked(items, x, control.bottom() + 4.0, right)
        };
        menu.with_look(self.skin.menu)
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

    fn seek_pos_at(&self, lay: &Lay, x: f32) -> Option<f64> {
        let track = lay.seek.inset(6.0);
        seek_target(((x - track.x) / track.w.max(1.0)) as f64, self.st.length)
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

/// The rectangle `f` of the way along `tabs`: tab `f` itself at a whole number, a blend of the
/// two either side otherwise; none without tabs.
fn tab_between(tabs: &[Rect], f: f32) -> Option<Rect> {
    let last = tabs.len().checked_sub(1)?;
    let f = if f.is_finite() {
        f.clamp(0.0, last as f32)
    } else {
        0.0
    };
    let i = (f.floor() as usize).min(last);
    let (a, b) = (*tabs.get(i)?, *tabs.get((i + 1).min(last))?);
    let k = f - i as f32;
    let mix = |x: f32, y: f32| x + (y - x) * k;
    Some(Rect::new(
        mix(a.x, b.x),
        mix(a.y, b.y),
        mix(a.w, b.w),
        mix(a.h, b.h),
    ))
}

/// The animator and the look's motions, handed down to what the layout draws.
struct Moved<'a> {
    anim: &'a mut mdshared_ui::anim::Animator,
    mo: motion::Motions,
}

/// A painter's device rectangle as an area of the frame.
fn device_area(d: (i32, i32, i32, i32)) -> frost::Area {
    let u = |v: i32| v.max(0) as usize;
    (u(d.0), u(d.1), u(d.2), u(d.3))
}

/// The last picture of a menu at `r`, kept when a frame of `part` alone does not draw all of it:
/// taken again there, only the strip inside the part would be left of it to fade (D-263).
fn whole_or(
    last: Option<mdshared_ui::anim::Snapshot>,
    part: Option<Rect>,
    r: Rect,
) -> Option<mdshared_ui::anim::Snapshot> {
    last.filter(|_| part.is_some_and(|p| hull(p, r) != p))
}

/// The smallest rectangle holding both; an empty one adds nothing.
fn hull(a: Rect, b: Rect) -> Rect {
    if b.w <= 0.0 || b.h <= 0.0 {
        return a;
    }
    let (x, y) = (a.x.min(b.x), a.y.min(b.y));
    Rect::new(
        x,
        y,
        a.right().max(b.right()) - x,
        a.bottom().max(b.bottom()) - y,
    )
}

/// The title and artist of `NP_SCRIPT`'s answer: before and after its first tab.
fn split_np(text: &str) -> (String, String) {
    match text.split_once('\t') {
        Some((t, a)) => (t.to_string(), a.to_string()),
        None => (text.to_string(), String::new()),
    }
}

/// The now-playing strip (the prototype's `.npstrip`): a 20 px cover with the look's corners (at
/// most 4 px), 8 px, then the title and, muted, " · artist", cut to the strip. The cover's place
/// is kept while it has none (loading, a flat view), so the title does not jump when it comes.
fn paint_np(
    p: &mut Painter,
    skin: &Skin,
    r: Rect,
    np: &(String, String),
    cover: Option<&crate::art::Art>,
) {
    const COVER: f32 = 20.0;
    let x = r.x + COVER + 8.0;
    if let Some(art) = cover {
        let dst = Rect::new(r.x, r.cy() - COVER / 2.0, COVER, COVER);
        let radius = if skin.radius.is_finite() {
            skin.radius.clamp(0.0, 4.0)
        } else {
            0.0
        };
        p.image(&art.rgba, art.w, art.h, dst, radius, 1.0);
    }
    let (title, artist) = np;
    let room = (r.right() - x).max(0.0);
    if title.is_empty() || room <= 0.0 {
        return;
    }
    let used = p.text(Face::Ui, 12.0, x, r.cy(), title, skin.pal.text, room);
    if !artist.is_empty() && used < room {
        p.text(
            Face::Ui,
            12.0,
            x + used,
            r.cy(),
            &format!(" \u{b7} {artist}"),
            skin.pal.muted,
            room - used,
        );
    }
}

pub(crate) fn transport_icon(p: &mut Painter, i: usize, cx: f32, cy: f32, c: Rgb) {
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

fn slider(p: &mut Painter, pal: &Palette, r: Rect, t: f32, active: bool) {
    let track = r.inset(8.0);
    let g = Rect::new(track.x, r.cy() - 2.0, track.w, 4.0);
    p.rbox(g, 2.0, pal.line);
    let f = Rect::new(g.x, g.y, g.w * t, g.h);
    p.rbox(f, 2.0, pal.accent);
    let kx = track.x + track.w * t;
    let kr = if active { 7.0 } else { 6.0 };
    p.rbox(
        Rect::new(kx - kr, r.cy() - kr, kr * 2.0, kr * 2.0),
        kr,
        if active {
            pal.text
        } else {
            mix(pal.text, pal.page, 0.15)
        },
    );
}

/// The seek row: the time played, the length and the bar between them, at `frac` of the way
/// with the thumb `thumb` grown. A step of the playing bar paints this alone (D-043).
#[allow(clippy::too_many_arguments)]
fn paint_seek_row(
    p: &mut Painter,
    pal: &Palette,
    lay: &Lay,
    playing: bool,
    pos: f64,
    len: f64,
    frac: f32,
    thumb: f32,
) {
    if lay.time_l.w > 0.0 {
        p.text(
            Face::Ui,
            12.0,
            lay.time_l.x,
            lay.time_l.cy(),
            &fmt_time(if playing { pos } else { 0.0 }),
            pal.muted,
            lay.time_l.w,
        );
    }
    if playing && len > 0.0 && lay.time_r.w > 0.0 {
        p.text_right(
            Face::Ui,
            12.0,
            lay.time_r.right(),
            lay.time_r.cy(),
            &fmt_time(len),
            pal.muted,
        );
    }
    if lay.seek.w > 0.0 {
        seek_bar(p, pal, lay.seek, frac, thumb, playing && len > 0.0);
    }
}

/// The seek bar at `t` of the track; `thumb` is how present its thumb is (it fades in under the
/// pointer and while dragged).
fn seek_bar(p: &mut Painter, pal: &Palette, r: Rect, t: f32, thumb: f32, enabled: bool) {
    let track = r.inset(6.0);
    let g = Rect::new(track.x, r.cy() - 2.0, track.w, 4.0);
    p.rbox(g, 2.0, pal.line);
    if !enabled {
        return;
    }
    p.rbox(
        Rect::new(g.x, g.y, (g.w * t).max(0.0), g.h),
        2.0,
        pal.accent,
    );
    if thumb > 0.0 {
        let kx = track.x + track.w * t;
        let kr = 4.0 + 2.0 * thumb;
        p.rbox_a(
            Rect::new(kx - kr, r.cy() - kr, kr * 2.0, kr * 2.0),
            kr,
            pal.text,
            thumb,
        );
    }
}

/// The layout area, node by node: a slot is its element (the playlist draws its rows; the rest are
/// placeholders until Phases 4–5), a tab stack is its strip over the active slot, and a split
/// draws its children and a hairline divider in each gap. `path` is where in the tree the node
/// being drawn sits, so a hovered tab can be the one under the pointer.
/// Where a stack tab's title starts in tab `r`, and the most it may take before it is cut:
/// `paint_layout`'s, and the tooltip's (D-064).
fn stack_tab_label(r: Rect) -> (f32, f32) {
    (r.x + 10.0, (r.w - 14.0).max(0.0))
}

#[allow(clippy::too_many_arguments)]
fn paint_layout(
    p: &mut Painter,
    node: &Node,
    s: &Solved,
    path: &mut Vec<usize>,
    hover_tab: Option<&TabHit>,
    el: &Elems,
    skin: &Skin,
    m: &mut Moved,
) {
    let pal = &skin.pal;
    let card = skin.depth == Depth::Cards && !matches!(node, Node::Split(_));
    match (node, &s.kind) {
        (Node::Slot(slot), SolvedKind::Slot) => {
            let editing = el.edit_playlist_width.is_some();
            let body = if editing {
                crate::layout::dock::slot_body(s.rect)
            } else {
                s.rect
            };
            if body.y > s.rect.y {
                p.fill(
                    Rect::new(s.rect.x, s.rect.y, s.rect.w, body.y - s.rect.y),
                    if card { pal.page } else { pal.bar },
                );
            }
            if slot.element == playlist::ELEMENT {
                paint_playlist(p, s.rect, el.edit_playlist_width, el, skin, m);
            } else if body != s.rect {
                let clip = p.clip(body);
                element(p, Some(slot), body, el, skin, m);
                p.restore(clip);
            } else {
                element(p, Some(slot), body, el, skin, m);
            }
        }
        (
            Node::Tabs(t),
            SolvedKind::Tabs {
                strip,
                tabs,
                content,
                active,
                inner,
            },
        ) => {
            // With Cards the strip is the card's own page (`.strip` transparent).
            p.fill(
                *strip,
                if skin.depth == Depth::Cards {
                    pal.page
                } else {
                    pal.bar
                },
            );
            // Tabs run past a narrow strip; everything drawn for it stays inside.
            let clip = p.clip(*strip);
            let hovered = hover_tab
                .filter(|h| h.path.as_slice() == path.as_slice())
                .map(|h| h.index);
            let key = path.clone();
            // The hover's shade follows the pointer from tab to tab and fades (`.tabhover`); the
            // active tab's page and underline slide to a newly chosen one (`.ind`).
            let over = hovered.filter(|h| h != active).and_then(|h| tabs.get(h));
            let a = m
                .anim
                .toggle(("tab-hover", &key), over.is_some(), m.mo.fade);
            // Both move by tab: a place between two tabs, mapped onto the tabs as they are now, so
            // a strip that is resized or moved carries them rather than leaving them to catch up.
            let at = |f: f32| tab_between(tabs, f);
            let over_i = hovered.filter(|h| h != active && *h < tabs.len());
            let shade = match over_i {
                Some(h) => Some(m.anim.value(("tab-hover-at", &key), h as f32, m.mo.travel)),
                None => m.anim.get::<f32>(("tab-hover-at", &key)),
            }
            .and_then(at);
            if let Some(r) = shade.filter(|_| a > 0.0) {
                m.anim.keep(("tab-hover-at", &key));
                p.rbox_a(r, 0.0, pal.hover, a);
            }
            if tabs.get(*active).is_some()
                && let Some(ind) = at(m.anim.value(("tab-on", &key), *active as f32, m.mo.travel))
            {
                p.fill(ind, pal.page);
                p.fill(Rect::new(ind.x, ind.bottom() - 2.0, ind.w, 2.0), pal.accent);
            }
            for (i, (tab, r)) in t.children.iter().zip(tabs.iter()).enumerate() {
                let on = i == *active;
                if on || hovered == Some(i) {
                    // Under the active tab's page or the hover's shade, drawn above.
                } else if i > 0 {
                    let hair = p.px();
                    p.fill(
                        Rect::new(r.x, r.y + 7.0, hair, (r.h - 14.0).max(0.0)),
                        pal.line,
                    );
                }
                let (tx, room) = stack_tab_label(*r);
                p.text(
                    Face::Ui,
                    12.0,
                    tx,
                    r.cy(),
                    &dui::tab_title(el.dui, tab),
                    m.anim.value(
                        ("tab-text", &key, i),
                        if on || hovered == Some(i) {
                            pal.text
                        } else {
                            pal.muted
                        },
                        m.mo.fade_fast,
                    ),
                    room,
                );
            }
            p.restore(clip);
            let hair = p.px();
            p.fill(
                Rect::new(strip.x, strip.bottom() - hair, strip.w, hair),
                pal.line,
            );
            // A pane newly chosen fades in, rising 4 px into place (`.panel`); the first frame a
            // stack is seen, its pane is simply there.
            let last = m.anim.get::<f32>(("tabs-active", &key));
            m.anim
                .value(("tabs-active", &key), *active as f32, Motion::SNAP);
            let id = ("pane-in", &key, *active);
            let k = match last {
                Some(l) if l != *active as f32 => m.anim.value_from(id, 0.0_f32, 1.0, m.mo.page),
                _ => m.anim.value(id, 1.0_f32, m.mo.page),
            };
            let child = t.children.get(*active);
            // Held inside the pane while it rises (`.pane{overflow:hidden}`): with Cards nothing
            // else would paint over the gap below it.
            let c = p.clip(*content);
            // It fades in over the card's page, as `.panel` over `.pane`; the other depths
            // already have the page there.
            if skin.depth == Depth::Cards {
                p.fill(*content, pal.page);
            }
            match child.map(|c| (c.as_slot(), &c.node)) {
                // A sub-layout in the tab (D-100): drawn as the tree is, its own dividers, stacks
                // and chips, under the same rise.
                Some((None, node)) => {
                    path.push(*active);
                    anim::pop(p, *content, k, (0.0, 4.0), |p| {
                        paint_layout(p, node, inner, path, hover_tab, el, skin, m)
                    });
                    path.pop();
                }
                _ => anim::pop(p, *content, k, (0.0, 4.0), |p| {
                    element(p, child.and_then(|c| c.as_slot()), *content, el, skin, m)
                }),
            }
            p.restore(c);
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
                paint_layout(p, child, solved, path, hover_tab, el, skin, m);
                path.pop();
            }
            // Cards stand apart on the bars' tone; the other depths divide with a hairline.
            if skin.depth != Depth::Cards {
                for r in splitters {
                    p.fill(*r, pal.line);
                }
            }
        }
        _ => {}
    }
    if card {
        card_over(p, skin, s.rect);
    }
}

/// Where the panes go: with Cards, `CARD_GAP` in from the window's sides and foot (the
/// prototype's `.main` padding `0 6px 6px`); the whole area otherwise.
fn cards_area(depth: Depth, m: Rect) -> Rect {
    if depth != Depth::Cards {
        return m;
    }
    let g = theme::CARD_GAP;
    Rect::new(m.x + g, m.y, (m.w - 2.0 * g).max(0.0), (m.h - g).max(0.0))
}

/// A card's shadow, the prototype's `0 1px 3px` at 30% of the look's strength (under half as
/// dark on a light page), cast once the corners are rounded off so it follows them.
const CARD_SHADOW: [Shade; 1] = [Shade::new(0.0, 1.0, 3.0, 0.3)];

/// A card's corners: the look's, 2 px rounder (`calc(var(--r) + 2px)`).
fn card_radius(skin: &Skin) -> f32 {
    if skin.radius.is_finite() {
        skin.radius.max(0.0) + 2.0
    } else {
        2.0
    }
}

/// Rounds off what the pane drew, on the bars' tone, casts the card's shadow around it (the
/// rounded-off corners included) and draws its hairline border.
fn card_over(p: &mut Painter, skin: &Skin, r: Rect) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let radius = card_radius(skin);
    p.round_off(r, radius, skin.pal.bar);
    p.soft_shadow(r, radius, &CARD_SHADOW, shadow_strength(skin));
    p.outline(r, radius, skin.pal.line);
}

/// One element's area: the playlist draws its rows, everything else is the placeholder panel with
/// the element's name until the real element exists.
/// What the elements draw from: the playlist view, and the playlists for its tab strip and the
/// manager (D-037).
struct Elems<'a> {
    pl: &'a Playlist,
    pls: &'a Playlists,
    pv: pltabs::PlsView,
    edit_playlist_width: Option<f32>,
    /// The column header's column held by a press (D-058).
    head_press: Option<usize>,
    head_marker: Option<f32>,
    /// The hosted elements (D-039), and whether they are hidden (Layout Editing Mode, the Look
    /// dialog), when their panes show their names instead.
    dui: &'a dui::Hosted,
    dui_hidden: bool,
    dui_panel_style: bool,
    /// The visualizer (D-040, D-141).
    vis: &'a vis::Vis,
    /// The Album art and Now playing panes (D-076), and whether a track plays.
    panes: &'a panes::Panes,
    playing: bool,
}

fn paint_playlist(
    p: &mut Painter,
    r: Rect,
    chip_width: Option<f32>,
    el: &Elems,
    skin: &Skin,
    m: &mut Moved,
) {
    let (strip, rows) = pltabs::strip_split(r, el.pls, chip_width);
    if let Some(strip) = strip.filter(|r| r.w > 0.0) {
        pltabs::paint_strip(p, strip, el.pls, &el.pv, skin, m);
    }
    // The column header over the rows, when they have room for it (D-058).
    let (head, rows) = playlist::split_head(rows);
    if let Some(head) = head {
        el.pl.paint_head(p, head, rows, skin, el.head_press);
        if let Some(x) = el.head_marker {
            let clip = p.clip(head);
            let w = 2.0 / p.scale;
            p.fill(Rect::new(x - w / 2.0, head.y, w, head.h), skin.pal.accent);
            p.restore(clip);
        }
    }
    if chip_width.is_some() {
        // Even an empty playlist's centred message must stay in a short body.
        let clip = p.clip(rows);
        el.pl.paint_moving(p, rows, skin, m.anim);
        p.restore(clip);
    } else {
        el.pl.paint_moving(p, rows, skin, m.anim);
    }
}

fn element(p: &mut Painter, slot: Option<&Slot>, r: Rect, el: &Elems, skin: &Skin, m: &mut Moved) {
    match slot {
        Some(s) if s.element == playlist::ELEMENT => paint_playlist(p, r, None, el, skin, m),
        Some(s) if s.element == plists::ELEMENT => {
            pltabs::paint_list(p, r, el.pls, &el.pv, skin, m)
        }
        Some(s) if s.element == listening::ELEMENT => el.panes.listening.paint(p, r, skin),
        Some(s) if s.element == lyrics::ELEMENT => el.panes.lyrics.paint(p, r, el.panes, skin, m),
        Some(s) if s.element == crate::spectrum::ELEMENT => el.vis.paint(p, r, skin),
        Some(s) if s.element == panes::ART_ELEMENT => panes::paint_art(p, r, el.panes, skin),
        Some(s) if s.element == panes::NOW_ELEMENT => {
            panes::paint_now(p, r, el.panes, el.playing, skin)
        }
        // The empty element shows nothing but its pane (D-104).
        Some(s) if crate::layout::edit::instance_of(&s.element).0 == crate::layout::edit::EMPTY => {
            panel(p, skin, r, "")
        }
        Some(s) if dui::guid_of(&s.element).is_some() => {
            // The SDK background and the visible inset share a colour. Both the inset and
            // the edge are painted in mdplay's window, outside the element's bounds.
            let title = dui::pane_title(el.dui, &s.element, el.dui_hidden);
            if el.dui_panel_style && !el.dui_hidden && !el.dui.has_failed(&s.element) {
                panel_with_background(p, skin, r, skin.pal.page, &title);
            } else {
                panel(p, skin, r, &title);
            }
        }
        Some(s) => panel(p, skin, r, s.title()),
        None => panel(p, skin, r, ""),
    }
}

/// A panel's backing surface and optional placeholder title. Cards draw their outer edge
/// after the contents, so a hosted element in a card does not need a second edge.
fn panel(p: &mut Painter, skin: &Skin, r: Rect, title: &str) {
    let back = if skin.depth == Depth::Cards {
        skin.pal.page
    } else {
        skin.pal.bar
    };
    panel_with_background(p, skin, r, back, title);
}

fn panel_with_background(p: &mut Painter, skin: &Skin, r: Rect, back: Rgb, title: &str) {
    if r.w <= 0.0 || r.h <= 0.0 {
        return;
    }
    let pal = &skin.pal;
    if skin.depth == Depth::Cards {
        p.fill(r, back);
    } else {
        p.frame(r, 0.0, back, pal.line);
    }
    p.text_center(Face::Ui, 13.0, r, title, pal.muted);
}

/// A divider grown to the 3 logical px it is drawn at while hovered or dragged.
fn divider_highlight(dir: Dir, r: Rect) -> Rect {
    const HL: f32 = 3.0;
    match dir {
        Dir::H => Rect::new(r.cx() - HL / 2.0, r.y, HL, r.h),
        Dir::V => Rect::new(r.x, r.cy() - HL / 2.0, r.w, HL),
    }
}

mod groupform;
mod look_presets;
mod lookform;
mod text_caret;

/// The desktop's accent (D-024's System accent); none in tests, which must not read the machine.
fn system_accent() -> Option<Rgb> {
    if cfg!(test) {
        None
    } else {
        mdshared_ui::platform::system_accent()
    }
}

#[cfg(test)]
mod cards_tests;
#[cfg(test)]
mod dui_tests;
#[cfg(test)]
mod gaps_tests;
#[cfg(test)]
mod motion_tests;
#[cfg(test)]
mod shots;
#[cfg(test)]
mod tabkeys_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tip_tests;
#[cfg(test)]
mod tools_tests;
#[cfg(test)]
mod tray_tests;
#[cfg(test)]
mod vis_tests;

/// The shadows the bars cast on the panes between them (D-024's tones and shadows): one smooth
/// falloff under the top bars, 12 px, and a shorter one above the status bar, 8 px. Each device
/// row gets its own alpha, so there are no bands; on a light page they are under half as dark.
/// Whether the bars cast their shadow onto the panes `main`: with tones and shadows, a strength
/// above 0 and panes at least 24 px high. When they do not, a hairline ends the bars instead.
fn casts_shadows(skin: &Skin, main: Rect) -> bool {
    skin.depth == Depth::TonesShadows && skin.shadow >= MIN_CAST && main.h >= 24.0
}

/// The weakest shadow setting that casts: below it the first row moves a dark page by a level or
/// two, too little to mark where the bars end, so the hairline marks it instead. It is the
/// setting, not the strength after a light page's 0.45, so a light page casts from the same
/// setting (it shows there sooner: at 15% a white page moves by about five levels). NaN casts
/// nothing.
const MIN_CAST: f32 = 0.15;

/// The cast shadow's strength: the look's, under half on a light page; 0 for nonsense.
fn shadow_strength(skin: &Skin) -> f32 {
    let k = skin.shadow * if skin.pal.dark { 1.0 } else { 0.45 };
    if k.is_nan() { 0.0 } else { k }
}

fn cast_shadows(p: &mut Painter, skin: &Skin, main: Rect) {
    let k = shadow_strength(skin);
    if !casts_shadows(skin, main) {
        return;
    }
    let (x0, y0, x1, y1) = p.dev_rect(main);
    let top = ((12.0 * p.scale).round() as i32).max(1);
    for y in y0..(y0 + top).min(y1) {
        let t = ((y - y0) as f32 + 0.5) / top as f32;
        // 36% at the bar, 12% a third of the way, nothing at the end: the prototype's falloff.
        let a = if t < 0.35 {
            0.36 + (0.12 - 0.36) * t / 0.35
        } else {
            0.12 * (1.0 - (t - 0.35) / 0.65)
        };
        p.fill_dev(x0, y, x1, y + 1, [0, 0, 0], a * k);
    }
    let foot = ((8.0 * p.scale).round() as i32).max(1);
    for y in (y1 - foot).max(y0 + top)..y1 {
        let t = ((y1 - y) as f32 - 0.5) / foot as f32;
        p.fill_dev(x0, y, x1, y + 1, [0, 0, 0], 0.18 * (1.0 - t) * k);
    }
}

/// The order field's text and its arrow, which points up while its menu is open.
/// The order field's label and its arrow; `open` is how far its menu is open, the arrow turning
/// from down to up with it (`.open .chev`).
fn order_text(p: &mut Painter, pal: &Palette, r: Rect, st: &State, open: f32) {
    let label = order_label(&st.order_names, st.order_active);
    p.text(
        Face::Ui,
        13.0,
        r.x + 10.0,
        r.cy(),
        label,
        pal.text,
        r.w - 36.0,
    );
    let (x, y) = (r.right() - 15.0, r.cy());
    let bounds = Rect::new(x - 9.0, y - 9.0, 18.0, 18.0);
    anim::pop(p, bounds, 1.0 - open, (0.0, 0.0), |p| {
        p.icon(glyph::DOWN, 14.0, x, y, pal.muted);
    });
    anim::pop(p, bounds, open, (0.0, 0.0), |p| {
        p.icon(glyph::UP, 14.0, x, y, pal.muted);
    });
}
