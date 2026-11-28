//! Saved layouts (D-070): named copies of the layout text, switched between in Layout Editing
//! Mode. A preset is a snapshot: switching installs its tree as the layout, which is then edited
//! and saved as before (D-015); the preset itself changes only when it is saved again.
//!
//! The list is kept in foobar2000's configuration as one text of its own, beside the layout's:
//!
//! ```text
//! mdplay-layouts 1
//! preset Wide playlist
//! (mdplay-layout 1
//!   (slot playlist)
//! )
//! preset Small
//! ...
//! ```
//!
//! A `preset` line names the layout text on the lines after it. A layout text never has a line
//! starting with `preset ` (its lines start with a bracket or a space) and a name holds no line
//! break, so the lines alone say where each one is. Reading never panics and never trusts its
//! input: anything else is refused whole, and the window starts with no presets.

use super::Layout;

/// The first line of the text: the name and the version.
pub const HEADER: &str = "mdplay-layouts 1";
/// The most presets kept.
pub const MAX_PRESETS: usize = 32;
/// The longest name, in characters.
pub const MAX_NAME: usize = 64;
/// The longest text read: every preset at the layout's own limit, and their lines.
pub const MAX_TEXT: usize = MAX_PRESETS * (super::MAX_TEXT + MAX_NAME * 4 + 16) + HEADER.len() + 1;

const PRESET: &str = "preset ";

/// The saved layouts, in the order they were made.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Presets {
    /// Each name with its layout text as `Layout::to_text` writes it.
    list: Vec<(String, String)>,
}

/// Why a save or a rename was refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// Empty after trimming, too long, or holding a control character.
    BadName,
    /// Another preset has the name already (a rename; a save replaces it).
    Taken,
    /// `MAX_PRESETS` are kept already.
    Full,
    /// No preset of that name.
    Missing,
}

/// The name as kept: trimmed, at most `MAX_NAME` characters, no control character. `None` when
/// nothing is left of it or it is not a name.
pub fn clean_name(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME || name.chars().any(char::is_control) {
        return None;
    }
    Some(name.to_string())
}

impl Presets {
    /// Reads what [`to_text`](Self::to_text) wrote; `None` for anything else: another header, a
    /// layout that does not read, a bad or repeated name, more than `MAX_PRESETS`, over
    /// `MAX_TEXT`.
    pub fn parse(text: &str) -> Option<Presets> {
        if text.len() > MAX_TEXT {
            return None;
        }
        let mut lines = text.lines();
        if lines.next()?.trim_end() != HEADER {
            return None;
        }
        let mut list: Vec<(String, String)> = Vec::new();
        let mut body: Option<(String, String)> = None;
        for line in lines {
            if let Some(name) = line.strip_prefix(PRESET) {
                finish(body.take(), &mut list)?;
                let name = clean_name(name)?;
                body = Some((name, String::new()));
            } else if let Some((_, text)) = body.as_mut() {
                text.push_str(line);
                text.push('\n');
            } else if !line.trim().is_empty() {
                // A layout's lines with no name before them.
                return None;
            }
        }
        finish(body.take(), &mut list)?;
        Some(Presets { list })
    }

    /// The stored text if it reads, else no presets.
    pub fn parse_or_empty(text: &str) -> Presets {
        Presets::parse(text).unwrap_or_default()
    }

    pub fn to_text(&self) -> String {
        let mut out = String::from(HEADER);
        out.push('\n');
        for (name, text) in &self.list {
            out.push_str(PRESET);
            out.push_str(name);
            out.push('\n');
            out.push_str(text);
            if !text.ends_with('\n') {
                out.push('\n');
            }
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// The names, in order.
    pub fn names(&self) -> Vec<&str> {
        self.list.iter().map(|(n, _)| n.as_str()).collect()
    }

    pub fn name(&self, index: usize) -> Option<&str> {
        self.list.get(index).map(|(n, _)| n.as_str())
    }

    pub fn contains(&self, name: &str) -> bool {
        self.list.iter().any(|(n, _)| n == name)
    }

    /// The tree saved under preset `index`.
    pub fn layout(&self, index: usize) -> Option<Layout> {
        Layout::parse(&self.list.get(index)?.1)
    }

    /// The preset whose tree is the one given, if any: the one a menu checks.
    pub fn matching(&self, layout: &Layout) -> Option<usize> {
        let text = layout.to_text();
        self.list.iter().position(|(_, t)| *t == text)
    }

    /// Saves `layout` under `name`, replacing a preset of that name. The name as kept on success.
    pub fn save(&mut self, name: &str, layout: &Layout) -> Result<String, Refused> {
        let name = clean_name(name).ok_or(Refused::BadName)?;
        let text = layout.to_text();
        if let Some(entry) = self.list.iter_mut().find(|(n, _)| *n == name) {
            entry.1 = text;
        } else {
            if self.list.len() >= MAX_PRESETS {
                return Err(Refused::Full);
            }
            self.list.push((name.clone(), text));
        }
        Ok(name)
    }

    /// Gives preset `old` the name `new`. Giving it its own name again is no change and no error.
    pub fn rename(&mut self, old: &str, new: &str) -> Result<String, Refused> {
        let new = clean_name(new).ok_or(Refused::BadName)?;
        if new != old && self.contains(&new) {
            return Err(Refused::Taken);
        }
        let entry = self
            .list
            .iter_mut()
            .find(|(n, _)| n == old)
            .ok_or(Refused::Missing)?;
        entry.0 = new.clone();
        Ok(new)
    }

    /// False when there was no such preset.
    pub fn delete(&mut self, name: &str) -> bool {
        let before = self.list.len();
        self.list.retain(|(n, _)| n != name);
        self.list.len() != before
    }
}

/// Adds the preset read so far, if there is one: refused when its layout does not read, its
/// name is taken or the list is full.
fn finish(entry: Option<(String, String)>, list: &mut Vec<(String, String)>) -> Option<()> {
    let Some((name, text)) = entry else {
        return Some(());
    };
    let layout = Layout::parse(&text)?;
    if list.len() >= MAX_PRESETS || list.iter().any(|(n, _)| *n == name) {
        return None;
    }
    list.push((name, layout.to_text()));
    Some(())
}

#[cfg(test)]
mod tests;
