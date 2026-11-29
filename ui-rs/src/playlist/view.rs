//! The playlist view's own choices (D-059): how its rows are grouped, saved as one text in its
//! own foobar2000 configuration key, apart from the look (a look file never carries it) and the
//! layout. Pure: the text is parsed with no path that can panic, and keys this version does not
//! know are kept and written back.

use mdshared_ui::appearance;
use std::ffi::CStr;

/// The stored text's size at most; a longer one is read as nothing.
pub const MAX_TEXT: usize = 4096;
const NAME: &str = "mdplay-view";
const VERSION: u32 = 1;
const GROUP_KEY: &str = "group";
/// Lock reordering's key and its one value (D-080); any other value is kept as an unknown key.
const REORDER_KEY: &str = "playlists-order";
const LOCKED: &str = "locked";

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
}

impl Grouping {
    pub const ALL: [Grouping; 6] = [
        Grouping::None,
        Grouping::ArtistAlbum,
        Grouping::Album,
        Grouping::Artist,
        Grouping::Directory,
        Grouping::Date,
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
        }
    }

    /// The key and header script; None for no grouping. Every part is in brackets or under an
    /// `$if`, so an item with none of the fields formats empty rather than `?`, and gets no
    /// header: what a stream or an untagged file is (D-060).
    pub fn script(self) -> Option<&'static CStr> {
        match self {
            Grouping::None => None,
            // `Artist - [date] Album`, as D-018's `[%album artist% - ]['['%date%']' ]%album%`,
            // with no `?` for a missing album and no dangling dash.
            Grouping::ArtistAlbum => Some(
                c"[%album artist%]$if($and(%album artist%,%album%), - )$if(%album%,['['%date%']' ]%album%)",
            ),
            Grouping::Album => Some(c"[%album%]"),
            Grouping::Artist => Some(c"[%album artist%]"),
            Grouping::Directory => Some(c"$if($strcmp($left(%_path_raw%,4),file),$directory_path(%path%))"),
            Grouping::Date => Some(c"[%date%]"),
        }
    }
}

/// The view's choices as saved.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub grouping: Grouping,
    /// The playlist tabs and the manager's rows are not dragged to reorder the playlists, and
    /// their menus' Move left and Move right are greyed (D-080): Default UI's Lock reordering. A
    /// setting of its own, not the layout's, so a saved layout, an import or a reset leaves it.
    pub reorder_locked: bool,
    /// A `group` value this version does not know (a newer mdplay's preset), written back as it
    /// came while the grouping is not chosen here; the view groups by the default meanwhile.
    unknown_group: Option<String>,
    /// Keys this version does not know, written back as they came.
    extra: Vec<(String, String)>,
}

impl Default for View {
    fn default() -> View {
        View {
            grouping: Grouping::ArtistAlbum,
            reorder_locked: false,
            unknown_group: None,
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
        // Written only when on, so the text of a view that never set it is as it was.
        if self.reorder_locked {
            pairs.push((REORDER_KEY.to_string(), LOCKED.to_string()));
        }
        pairs.extend(self.extra.iter().cloned());
        appearance::to_text(NAME, VERSION, &pairs)
    }

    /// Groups by `g`, chosen here: an unknown `group` value read before is replaced.
    pub fn set_grouping(&mut self, g: Grouping) {
        self.grouping = g;
        self.unknown_group = None;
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
            } else if k == REORDER_KEY && v.trim() == LOCKED {
                view.reorder_locked = true;
            } else if view.extra.len() < 32 {
                view.extra.push((k, v));
            }
        }
        view
    }
}
