//! mdplay's colours: the user's dark foobar2000 look, expressed as an mdshared `Palette` so the
//! shared menu and widgets draw in it.

use mdshared_ui::gfx::{Rgb, rgb};
use mdshared_ui::theme::{DARK, Palette};

pub const BG: Rgb = rgb(0x141414);
pub const BAR: Rgb = rgb(0x1b1b1b);
pub const TEXT: Rgb = rgb(0xd8d8d8);
pub const MUTED: Rgb = rgb(0x8c8c8c);
pub const ACCENT: Rgb = rgb(0x4fa3a5);
pub const LINE: Rgb = rgb(0x2a2a2a);
pub const HOVER: Rgb = rgb(0x2a2a2a);
pub const PRESS: Rgb = rgb(0x363636);
/// The row of the item that is playing.
pub const PLAYING: Rgb = rgb(0x1d2b2c);

pub fn palette() -> Palette {
    Palette {
        dark: true,
        page: BG,
        title: BAR,
        bar: BAR,
        pane: BAR,
        text: TEXT,
        muted: MUTED,
        faint: rgb(0x666666),
        hover: HOVER,
        press: PRESS,
        on: rgb(0x23393a),
        line: LINE,
        accent: ACCENT,
        on_accent: rgb(0x08181a),
        field: rgb(0x101010),
        popup: rgb(0x202020),
        popup_line: rgb(0x3a3a3a),
        selection: ACCENT,
        ..DARK
    }
}
