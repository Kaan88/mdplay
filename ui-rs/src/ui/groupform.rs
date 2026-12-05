//! The custom grouping's form (D-191): the owner's own title-format scripts for the playlist's
//! groups and subgroups, each a key (items next to each other whose key formats the same are one
//! group) and what its header shows. Opened by "Custom..." in Group by.
//!
//! It is the shared settings form in the Look dialog's own slot, so its text fields are wired by
//! the code that wires the Look's (`lookform.rs`): every press, drag, double and triple click,
//! the keys, the right-click edit menu, the caret, a lost press. A change applies as it is typed,
//! as the Look's do: the groups are asked for again by the new script and the choice is saved.

use super::*;
use crate::playlist::view::Grouping;
use mdshared_ui::settings::{Form, Row, Value};

/// The form's rows: numbered apart from the Look's, so the one slot tells them from each other.
pub(crate) const ID_GROUP_KEY: u32 = 190;
pub(crate) const ID_GROUP_HEAD: u32 = 191;
pub(crate) const ID_SUB_KEY: u32 = 192;
pub(crate) const ID_SUB_HEAD: u32 = 193;

/// The form's title.
pub(crate) const TITLE: &str = "Custom grouping";

impl App {
    /// Opens the form over the window, built from the custom scripts as they are now.
    pub(super) fn open_group_form(&mut self) {
        self.menu = None;
        self.close_context();
        self.close_edit_menu();
        let c = &self.view.custom;
        let rows = vec![
            Row::header("Groups"),
            Row::text(ID_GROUP_KEY, "Group by", c.key.clone())
                .help("Title formatting. Tracks in a row with the same text are one group.")
                .placeholder("[%album artist%]"),
            Row::text(ID_GROUP_HEAD, "Header shows", c.head.clone())
                .help("Empty shows the text it is grouped by.")
                .placeholder("the same text"),
            Row::header("Subgroups"),
            Row::text(ID_SUB_KEY, "Then by", c.sub_key.clone())
                .help("Empty for one level. The cover follows the level that names %album%.")
                .placeholder("none"),
            Row::text(ID_SUB_HEAD, "Subheader shows", c.sub_head.clone())
                .help("Empty shows the text it is grouped by.")
                .placeholder("the same text"),
        ];
        self.look_form = Some(
            Form::new(TITLE, rows)
                .single_page()
                .style(self.look.form_style()),
        );
        self.look_held = false;
        self.look_apply_held = false;
        self.look_text_menu = None;
        self.edit_chip_refresh();
        self.dirty = true;
    }

    /// Whether the form open in the Look's slot is this one.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn group_form_open(&self) -> bool {
        self.look_form
            .as_ref()
            .is_some_and(|f| f.value(ID_GROUP_KEY).is_some())
    }

    /// A change the form reported: true when the row is one of this form's (the Look's own rows
    /// are left to the Look). The script is kept cleaned, the playlist grouped by it at once and
    /// the view's text saved; another grouping chosen meanwhile is not replaced.
    pub(super) fn group_form_changed(&mut self, id: u32, value: &Value) -> bool {
        let k = match id {
            ID_GROUP_KEY => 0,
            ID_GROUP_HEAD => 1,
            ID_SUB_KEY => 2,
            ID_SUB_HEAD => 3,
            _ => return false,
        };
        let Value::Text(text) = value else {
            return true;
        };
        if !self.view.custom.set(k, text) {
            return true;
        }
        if self.view.grouping == Grouping::Custom
            && !self
                .playlist
                .set_group_spec(Grouping::Custom, self.view.spec())
        {
            // Nothing asked or drawn changed (a header script typed back to its key): the text
            // is still saved as typed.
            host::view_set(&self.view.to_text());
            return true;
        }
        host::view_set(&self.view.to_text());
        self.reload_playlist();
        true
    }
}

#[cfg(test)]
#[path = "groupform_tests.rs"]
mod tests;
