//! Type-to-find in the playlist view (Phase 3's inline search, D-035): letters typed while the
//! list keys go to the playlist move the focus to the next item whose artist/album or title
//! starts with them, as Default UI's list does. A pause of a second starts a new search; the same
//! letter again steps to its next match. No timer: the pause is the time between two keys.

use super::*;
use std::time::{Duration, Instant};

/// How long a pause starts a new search.
pub(super) const PAUSE: Duration = Duration::from_millis(1000);

/// The most characters a search keeps (a key held down types on).
const LONGEST: usize = 64;

/// The search being typed.
#[derive(Default)]
pub(super) struct Find {
    /// What was typed since the last pause.
    pub query: String,
    /// When the last letter came.
    pub last: Option<Instant>,
    /// A needle that matched nothing in a playlist of that many items, during this search: its
    /// extensions and its repeats match nothing either, and are not looked for again.
    pub missed: Option<(String, usize)>,
}

impl App {
    /// A typed character (`WM_CHAR`) nothing else took, and whose key neither mdplay nor
    /// foobar2000's shortcuts used: a letter of the search, when the list keys go to the
    /// playlist. True when it was the search's.
    pub fn find_char(&mut self, ch: char) -> bool {
        if ch.is_control()
            || self.editing
            || self.row_dragging()
            || !self.playlist_keys
            || self.popup_open()
            || self.playlist.count() == 0
        {
            return false;
        }
        let Some(r) = self.playlist_rect() else {
            return false;
        };
        let now = mdshared_ui::anim::Clock::now(&self.moving.clock);
        if self
            .find
            .last
            .is_none_or(|t| now.saturating_duration_since(t) > PAUSE)
        {
            self.find.query.clear();
            self.find.missed = None;
        }
        // A space starts nothing: foobar2000 may want it.
        if self.find.query.is_empty() && ch == ' ' {
            self.find.last = None;
            return false;
        }
        self.find.last = Some(now);
        if self.find.query.chars().count() < LONGEST {
            self.find.query.push(ch);
        }
        let query: String = playlist::fold(&self.find.query).collect();
        let mut letters = query.chars();
        let first = letters.next().unwrap_or(' ');
        let same = letters.all(|c| c == first);
        // A new search, or one letter over and over, steps past the focus; a longer search
        // keeps the focus while it still matches.
        let (needle, step) = if same {
            (first.to_string(), 1)
        } else {
            (query, 0)
        };
        let count = self.playlist.count();
        if let Some((missed, n)) = &self.find.missed
            && *n == count
            && needle.starts_with(missed.as_str())
        {
            return true;
        }
        let from = self.playlist.focus().map_or(0, |f| f + step);
        let Some(item) = self.playlist.find(from, &needle) else {
            self.find.missed = Some((needle, count));
            return true;
        };
        let moved = self.playlist.focus() != Some(item);
        if moved {
            self.select_row(item);
        }
        if self.playlist.reveal(r) {
            // The user typed their way somewhere else (D-050).
            self.cancel_show_playing();
            self.dirty = true;
            if !moved {
                self.reload_playlist();
            }
        }
        true
    }
}

#[cfg(test)]
#[path = "find_tests.rs"]
mod tests;
