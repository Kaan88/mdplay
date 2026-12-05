//! The playlist view's own choices (D-059): how its rows are grouped, saved as one text in its
//! own foobar2000 configuration key, apart from the look (a look file never carries it) and the
//! layout. Pure: the text is parsed with no path that can panic, and keys this version does not
//! know are kept and written back.

use super::rows::Shape;
use mdshared_ui::appearance;
use std::ffi::{CStr, CString};

/// The stored text's size at most; a longer one is read as nothing. Twice what it was before the
/// custom scripts (D-191): four of them, every `%` written as three bytes, have to fit.
pub const MAX_TEXT: usize = 8192;
/// A custom script's size at most, in bytes; a longer one is cut at a character.
pub const SCRIPT_MAX: usize = 400;
/// What divides the group script from the subgroup script in the text the shim's groups are
/// asked with (`MDP_GROUP_SEP`, D-190). No script holds it: control characters are dropped.
pub const GROUP_SEP: char = '\u{1f}';
const NAME: &str = "mdplay-view";
const VERSION: u32 = 1;
const GROUP_KEY: &str = "group";
/// The custom grouping's four scripts (D-191), each written only when it is not empty.
const CUSTOM_KEYS: [&str; 4] = ["group-key", "group-head", "sub-key", "sub-head"];
/// Lock reordering's key and its one value (D-080); any other value is kept as an unknown key.
const REORDER_KEY: &str = "playlists-order";
const LOCKED: &str = "locked";
/// Whether the playlist tab strip hides over one playlist (D-132): `hide` or `show`.
const SINGLE_KEY: &str = "single-tab";

/// How the rows are grouped under headers: Default UI's presets. Each is one title-format script,
/// formatted from an item's own info; a group is a run of items whose script formats the same,
/// and a run whose script formats empty has no header (D-060).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grouping {
    /// No headers: the flat list.
    None,
    /// The album artist, the date and the album: today's, the default (D-018).
    ArtistAlbum,
    Album,
    Artist,
    /// The folder the file is in; anything not a local file (a stream) has none.
    Directory,
    Date,
    /// Two levels (D-190): the album artist, and under it each album with its cover.
    ArtistThenAlbum,
    /// Two levels (D-190): the album as `ArtistAlbum`, and a disc header inside an album that has
    /// more than one disc.
    AlbumDisc,
    /// The owner's own scripts (D-191), kept in [`View::custom`].
    Custom,
}

/// The album as [`Grouping::ArtistAlbum`] keys it: `Artist - [date] Album`, as D-018's
/// `[%album artist% - ]['['%date%']' ]%album%`, with no `?` for a missing album and no dangling
/// dash.
const ARTIST_ALBUM: &CStr =
    c"[%album artist%]$if($and(%album artist%,%album%), - )$if(%album%,['['%date%']' ]%album%)";
const ARTIST: &CStr = c"[%album artist%]";
/// The album under its artist's header: the date and the album, nothing for an item with none.
const ALBUM_UNDER_ARTIST: &CStr = c"$if(%album%,['['%date%']' ]%album%)";
/// The disc inside its album: nothing for an item with no disc number.
const DISC: &CStr = c"$if(%discnumber%,Disc %discnumber%)";

impl Grouping {
    pub const ALL: [Grouping; 9] = [
        Grouping::None,
        Grouping::ArtistAlbum,
        Grouping::Album,
        Grouping::Artist,
        Grouping::Directory,
        Grouping::Date,
        Grouping::ArtistThenAlbum,
        Grouping::AlbumDisc,
        Grouping::Custom,
    ];

    /// The name the menus show.
    pub fn label(self) -> &'static str {
        match self {
            Grouping::None => "None",
            Grouping::ArtistAlbum => "Artist / album",
            Grouping::Album => "Album",
            Grouping::Artist => "Artist",
            Grouping::Directory => "Directory",
            Grouping::Date => "Date",
            Grouping::ArtistThenAlbum => "Artist, then album",
            Grouping::AlbumDisc => "Album, then disc",
            Grouping::Custom => "Custom...",
        }
    }

    /// The word the saved text names it by.
    fn key(self) -> &'static str {
        match self {
            Grouping::None => "none",
            Grouping::ArtistAlbum => "artist-album",
            Grouping::Album => "album",
            Grouping::Artist => "artist",
            Grouping::Directory => "directory",
            Grouping::Date => "date",
            Grouping::ArtistThenAlbum => "artist-then-album",
            Grouping::AlbumDisc => "album-disc",
            Grouping::Custom => "custom",
        }
    }

    /// The key and header script; None for no grouping. Every part is in brackets or under an
    /// `$if`, so an item with none of the fields formats empty rather than `?`, and gets no
    /// header: what a stream or an untagged file is (D-060).
    pub fn script(self) -> Option<&'static CStr> {
        match self {
            Grouping::None => None,
            Grouping::ArtistAlbum | Grouping::AlbumDisc => Some(ARTIST_ALBUM),
            Grouping::Album => Some(c"[%album%]"),
            Grouping::Artist | Grouping::ArtistThenAlbum => Some(ARTIST),
            Grouping::Directory => {
                Some(c"$if($strcmp($left(%_path_raw%,4),file),$directory_path(%path%))")
            }
            Grouping::Date => Some(c"[%date%]"),
            // The owner's script is the view's, not the preset's (`View::spec`).
            Grouping::Custom => None,
        }
    }

    /// A preset's subgroup script (D-190): the second level's key and header. None for one level.
    pub fn sub_script(self) -> Option<&'static CStr> {
        match self {
            Grouping::ArtistThenAlbum => Some(ALBUM_UNDER_ARTIST),
            Grouping::AlbumDisc => Some(DISC),
            _ => None,
        }
    }

    /// What a preset asks and draws; None for no grouping, and for `Custom`, whose scripts are the
    /// view's ([`View::spec`]).
    pub fn spec(self) -> Option<GroupSpec> {
        let key = self.script()?;
        let shape = match self {
            Grouping::ArtistThenAlbum => Shape {
                two: true,
                art_sub: true,
                lone_hidden: false,
            },
            // An album on one disc says nothing with a "Disc 1" under its header.
            Grouping::AlbumDisc => Shape {
                two: true,
                art_sub: false,
                lone_hidden: true,
            },
            _ => Shape::default(),
        };
        GroupSpec::new(
            key.to_bytes(),
            key.to_bytes(),
            self.sub_script().map(|s| (s.to_bytes(), s.to_bytes())),
            shape,
        )
    }
}

/// What the view asks the shim's groups with and draws its headers by (D-190, D-191): a key and a
/// header script for the groups, the same for the subgroups when there are two levels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupSpec {
    /// The text the groups are asked with: the key, then [`GROUP_SEP`] and the subgroup's key.
    pub ask: CString,
    /// The group's key script, and the script its header shows (the key unless the owner gave one).
    pub key: CString,
    pub head: CString,
    /// The subgroup's key and header scripts.
    pub sub: Option<(CString, CString)>,
    pub shape: Shape,
}

impl GroupSpec {
    fn new(
        key: &[u8],
        head: &[u8],
        sub: Option<(&[u8], &[u8])>,
        shape: Shape,
    ) -> Option<GroupSpec> {
        let mut ask = key.to_vec();
        if let Some((k, _)) = sub {
            ask.extend_from_slice(GROUP_SEP.encode_utf8(&mut [0; 4]).as_bytes());
            ask.extend_from_slice(k);
        }
        Some(GroupSpec {
            ask: CString::new(ask).ok()?,
            key: CString::new(key).ok()?,
            head: CString::new(head).ok()?,
            sub: match sub {
                Some((k, h)) => Some((CString::new(k).ok()?, CString::new(h).ok()?)),
                None => None,
            },
            shape: Shape {
                two: sub.is_some(),
                art_sub: sub.is_some() && shape.art_sub,
                lone_hidden: sub.is_some() && shape.lone_hidden,
            },
        })
    }

    /// Whether a cover is kept under a key of its own rather than under its header's text: the
    /// header shows another script than the key, or the cover is a subgroup's, whose own text
    /// (an album's name) does not tell it from another group's.
    pub fn cover_keyed(&self) -> bool {
        self.shape.art_sub || self.head != self.key
    }
}

/// The owner's own grouping (D-191): title-format scripts, as typed. An empty header script
/// shows the key; an empty subgroup key is one level.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Custom {
    pub key: String,
    pub head: String,
    pub sub_key: String,
    pub sub_head: String,
}

/// A script as it is kept: no control character (a line break, the shim's separator), no white
/// space at its ends, [`SCRIPT_MAX`] bytes at most, cut at a character.
pub fn clean_script(s: &str) -> String {
    let mut out: String = s.chars().filter(|c| !c.is_control()).collect();
    let trimmed = out.trim();
    if trimmed.len() != out.len() {
        out = trimmed.to_string();
    }
    if out.len() > SCRIPT_MAX {
        let mut cut = SCRIPT_MAX;
        while !out.is_char_boundary(cut) {
            cut -= 1;
        }
        out.truncate(cut);
    }
    out
}

impl Custom {
    fn fields(&self) -> [&String; 4] {
        [&self.key, &self.head, &self.sub_key, &self.sub_head]
    }

    fn field_mut(&mut self, k: usize) -> Option<&mut String> {
        match k {
            0 => Some(&mut self.key),
            1 => Some(&mut self.head),
            2 => Some(&mut self.sub_key),
            3 => Some(&mut self.sub_head),
            _ => None,
        }
    }

    /// Sets script `k` (the key, its header, the subgroup's key, its header) to `text`, cleaned;
    /// whether it changed.
    pub fn set(&mut self, k: usize, text: &str) -> bool {
        let text = clean_script(text);
        match self.field_mut(k) {
            Some(f) if *f != text => {
                *f = text;
                true
            }
            _ => false,
        }
    }

    /// The scripts as a spec; None while there is no group key (the flat list). The cover follows
    /// the subgroup when its key names `%album%` and the group's does not (artist, then album),
    /// the group otherwise.
    pub fn spec(&self) -> Option<GroupSpec> {
        if self.key.is_empty() {
            return None;
        }
        let or = |own: &'_ String, key: &'_ String| -> Vec<u8> {
            if own.is_empty() { key } else { own }.as_bytes().to_vec()
        };
        let head = or(&self.head, &self.key);
        let sub_head = or(&self.sub_head, &self.sub_key);
        let names_album = |s: &str| s.to_ascii_lowercase().contains("%album%");
        let sub = (!self.sub_key.is_empty()).then(|| (self.sub_key.as_bytes(), &sub_head[..]));
        GroupSpec::new(
            self.key.as_bytes(),
            &head,
            sub,
            Shape {
                two: true,
                art_sub: names_album(&self.sub_key) && !names_album(&self.key),
                lone_hidden: false,
            },
        )
    }
}

/// The view's choices as saved.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub grouping: Grouping,
    /// The owner's scripts (D-191): kept while another grouping is in use, so a look at a preset
    /// does not lose them.
    pub custom: Custom,
    /// The playlist tabs and the manager's rows are not dragged to reorder the playlists, and
    /// their menus' Move left and Move right are greyed (D-080): Default UI's Lock reordering. A
    /// setting of its own, not the layout's, so a saved layout, an import or a reset leaves it.
    pub reorder_locked: bool,
    /// The tab strip is hidden while there is one playlist (D-132); D-037's way, the default.
    pub hide_single_tab: bool,
    /// A `group` value this version does not know (a newer mdplay's preset), written back as it
    /// came while the grouping is not chosen here; the view groups by the default meanwhile.
    unknown_group: Option<String>,
    /// A `single-tab` value this version does not know, written back as it came while the choice
    /// is not made here; the strip hides over one playlist meanwhile (D-133).
    unknown_single: Option<String>,
    /// Keys this version does not know, written back as they came.
    extra: Vec<(String, String)>,
}

impl Default for View {
    fn default() -> View {
        View {
            grouping: Grouping::ArtistAlbum,
            custom: Custom::default(),
            reorder_locked: false,
            hide_single_tab: true,
            unknown_group: None,
            unknown_single: None,
            extra: Vec::new(),
        }
    }
}

impl View {
    /// The text foobar2000 keeps.
    pub fn to_text(&self) -> String {
        let group = match &self.unknown_group {
            Some(v) => v.clone(),
            None => self.grouping.key().to_string(),
        };
        let mut pairs = vec![(GROUP_KEY.to_string(), group)];
        // Written only when typed, so the text of a view that never had one is as it was.
        for (key, script) in CUSTOM_KEYS.iter().zip(self.custom.fields()) {
            if !script.is_empty() {
                pairs.push((key.to_string(), script.clone()));
            }
        }
        // Written only when on, so the text of a view that never set it is as it was.
        if self.reorder_locked {
            pairs.push((REORDER_KEY.to_string(), LOCKED.to_string()));
        }
        // Written only when it is not the default, so a text from before it reads back the same.
        if !self.hide_single_tab {
            pairs.push((SINGLE_KEY.to_string(), "show".to_string()));
        } else if let Some(v) = &self.unknown_single {
            pairs.push((SINGLE_KEY.to_string(), v.clone()));
        }
        pairs.extend(self.extra.iter().cloned());
        appearance::to_text(NAME, VERSION, &pairs)
    }

    /// Groups by `g`, chosen here: an unknown `group` value read before is replaced.
    pub fn set_grouping(&mut self, g: Grouping) {
        self.grouping = g;
        self.unknown_group = None;
    }

    /// What the grouping in use asks and draws (D-190, D-191): a preset's, or the owner's scripts.
    /// None is the flat list: no grouping, or a custom one with no group key yet.
    pub fn spec(&self) -> Option<GroupSpec> {
        match self.grouping {
            Grouping::Custom => self.custom.spec(),
            g => g.spec(),
        }
    }

    /// The scripts the custom form starts from when the owner has typed none (D-191): those of
    /// the grouping in use, so "Custom..." begins as what is on screen.
    pub fn custom_seed(&self) -> Custom {
        if self.grouping == Grouping::Custom || self.custom != Custom::default() {
            return self.custom.clone();
        }
        let text = |s: Option<&CStr>| {
            s.map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        Custom {
            key: text(self.grouping.script()),
            head: String::new(),
            sub_key: text(self.grouping.sub_script()),
            sub_head: String::new(),
        }
    }

    /// Hides the strip over one playlist or shows it there, chosen here: an unknown `single-tab`
    /// value read before is replaced.
    pub fn set_hide_single_tab(&mut self, on: bool) {
        self.hide_single_tab = on;
        self.unknown_single = None;
    }

    /// The choices in `text`; anything it cannot read is the default, and an unknown key or `group`
    /// value is kept. A text longer than [`MAX_TEXT`] is not read at all (`host::view_get` reads
    /// one byte past it, so a longer stored text is seen as such).
    pub fn parse(text: &str) -> View {
        let mut view = View::default();
        if text.len() > MAX_TEXT {
            return view;
        }
        let Some((_version, pairs)) = appearance::parse(text, NAME) else {
            return view;
        };
        for (k, v) in pairs {
            if k == GROUP_KEY {
                match Grouping::ALL.iter().find(|g| g.key() == v.trim()) {
                    Some(g) => view.grouping = *g,
                    None => view.unknown_group = Some(v),
                }
            } else if let Some(c) = CUSTOM_KEYS.iter().position(|c| *c == k) {
                view.custom.set(c, &v);
            } else if k == REORDER_KEY && v.trim() == LOCKED {
                view.reorder_locked = true;
            } else if k == SINGLE_KEY {
                // `show`, `hide` (the default), or a newer value kept as it came, read as the
                // default (D-133).
                match v.trim() {
                    "show" => view.hide_single_tab = false,
                    "hide" => {}
                    _ => view.unknown_single = Some(v),
                }
            } else if view.extra.len() < 32 {
                view.extra.push((k, v));
            }
        }
        view
    }
}
