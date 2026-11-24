//! The made-up library the mockup plays: fictional albums, their tracks and lengths, and the
//! chapters of the one long mix. Nothing here is read from disk or from foobar2000.

pub struct Track {
    pub title: &'static str,
    pub secs: u32,
    /// A track artist other than the album artist (shown after `//` in the title column).
    pub artist: Option<&'static str>,
}

pub struct Album {
    pub artist: &'static str,
    pub title: &'static str,
    pub year: u32,
    pub genre: &'static str,
    /// The cover's two colours (made up, painted by `covers.rs`).
    pub colors: (u32, u32),
    pub tracks: &'static [Track],
}

const fn t(title: &'static str, secs: u32) -> Track {
    Track {
        title,
        secs,
        artist: None,
    }
}

const fn ta(title: &'static str, secs: u32, artist: &'static str) -> Track {
    Track {
        title,
        secs,
        artist: Some(artist),
    }
}

pub static ALBUMS: &[Album] = &[
    Album {
        artist: "Harbour Lights",
        title: "Slow Tide",
        year: 2019,
        genre: "Ambient",
        colors: (0x1f4e5f, 0xd9a441),
        tracks: &[
            t("Low Water", 312),
            t("Salt Marsh", 268),
            t("The Lighthouse Keeper", 401),
            t("Fog Bank", 227),
            t("Ebb", 355),
            t("Moorings", 290),
        ],
    },
    Album {
        artist: "Nadia Ferreira Quartet",
        title: "Night Shift",
        year: 2016,
        genre: "Jazz",
        colors: (0x3b1d3a, 0xe07a5f),
        tracks: &[
            t("Blue Room", 383),
            t("After Hours", 452),
            ta("Taxi Rank", 298, "Nadia Ferreira & Tom Okafor"),
            t("Neon Rain", 341),
            t("Last Tram Home", 509),
        ],
    },
    Album {
        artist: "Copperline",
        title: "Static Gardens",
        year: 2022,
        genre: "Electronic",
        colors: (0x0f3d2e, 0x9be564),
        tracks: &[
            t("Photosynth", 244),
            t("Greenhouse Effect", 287),
            t("Pollen Count", 199),
            t("Signal Bloom", 330),
            t("Trellis", 262),
            t("Compost Heap", 305),
            t("Wilting Point", 276),
            t("Seed Bank", 218),
        ],
    },
    Album {
        artist: "Various Artists",
        title: "Midnight Radio Vol. 2",
        year: 2021,
        genre: "Compilation",
        colors: (0x14213d, 0xfca311),
        tracks: &[
            ta("Station Identification", 184, "The Dials"),
            ta("Long Wave", 251, "Marisol Vega"),
            ta("Interference", 229, "Copperline"),
            ta("Request Line", 303, "Harbour Lights"),
            ta("Sign-Off", 197, "Ondes"),
        ],
    },
    Album {
        artist: "Ondes",
        title: "Continuous Mix 04",
        year: 2023,
        genre: "House",
        colors: (0x5a189a, 0xff6d00),
        tracks: &[t("Continuous Mix 04 (Full Set)", 3486)],
    },
    Album {
        artist: "The Dials",
        title: "Frequency Modulation",
        year: 2014,
        genre: "Indie rock",
        colors: (0x6b0f1a, 0xf2e8cf),
        tracks: &[
            t("Carrier Wave", 214),
            t("Sideband", 187),
            t("Squelch", 243),
            t("Tuning Fork", 201),
            t("Dead Air", 268),
            t("Crossfade", 232),
            t("Overmodulated", 179),
        ],
    },
    Album {
        artist: "Marisol Vega",
        title: "Cartografía",
        year: 2020,
        genre: "Folk",
        colors: (0x8c5e34, 0xf4e3b2),
        tracks: &[
            t("Norte", 256),
            t("Río Abajo", 301),
            t("Mapa de Sal", 278),
            t("Las Islas", 334),
        ],
    },
];

/// The chapters of the long mix (Ondes, Continuous Mix 04): seconds from the start and a title.
pub static MIX_CHAPTERS: &[(f64, &str)] = &[
    (0.0, "Intro: Warm Up"),
    (412.0, "Ondes - Sunday Mood"),
    (781.0, "Copperline - Photosynth (Ondes Edit)"),
    (1190.0, "Marisol Vega - Norte (Dub)"),
    (1566.0, "Ondes - Low Sun"),
    (1975.0, "The Dials - Carrier Wave (Rework)"),
    (2402.0, "Ondes - Afterglow"),
    (2880.0, "Outro: Night Bus"),
];

/// One playlist item: which album and which track.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Item {
    pub album: usize,
    pub track: usize,
}

/// The playlist the mockup starts with: every album in order.
pub fn playlist() -> Vec<Item> {
    ALBUMS
        .iter()
        .enumerate()
        .flat_map(|(a, al)| (0..al.tracks.len()).map(move |t| Item { album: a, track: t }))
        .collect()
}

pub fn album(i: Item) -> &'static Album {
    &ALBUMS[i.album]
}

pub fn track(i: Item) -> &'static Track {
    &ALBUMS[i.album].tracks[i.track]
}

/// `m:ss`, or `h:mm:ss` from an hour, as foobar2000's `%length%`.
pub fn length(secs: u32) -> String {
    if secs >= 3600 {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    } else {
        format!("{}:{:02}", secs / 60, secs % 60)
    }
}
