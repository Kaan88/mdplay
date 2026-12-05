//! A cell whose text its column cuts off, for the tooltip that shows the whole of it (D-064).
//! Geometry only, the same the paint uses: nothing here calls the host.

use super::*;

/// A cut cell under the pointer: the item, which text column, the column's box on the row, and
/// the whole text.
#[derive(Clone, Debug, PartialEq)]
pub struct CutCell {
    pub item: usize,
    pub column: usize,
    pub rect: Rect,
    pub text: String,
}

impl Playlist {
    /// The cell at a point of a view of `rect` whose text is cut off (drawn with an ellipsis), as
    /// `paint_item` lays it out; `measure` gives a text's width in a face at 13 px when the paint
    /// has not cached it. None on a header, a pad row, the scrollbar, an empty cell, a row not
    /// read yet or a text that fits.
    pub fn cut_cell_at(
        &self,
        rect: Rect,
        x: f32,
        y: f32,
        skin: &Skin,
        measure: &mut dyn FnMut(Face, &str) -> f32,
    ) -> Option<CutCell> {
        let Row::Item(item) = self.row_kind_at(rect, x, y)? else {
            return None;
        };
        if self.on_scrollbar(rect, x, y) {
            return None;
        }
        // The geometry the rows and the column header share (D-058).
        let (art_col, _, spans) = self.column_layout(rect);
        if x < rect.x + art_col {
            return None;
        }
        let cells = self.text.get(&item)?;
        let row_y = rect.y + self.map().row_of(item) as f32 * ROW_H - self.scroll;
        let playing = self.playing == Some(item);
        let texts = self
            .cols
            .iter()
            .zip(&spans)
            .filter(|(c, _)| c.has_script());
        for (n, ((col, &(sx, sw)), cell)) in texts.zip(cells).enumerate() {
            if x < sx || x >= sx + sw {
                continue;
            }
            // Stars are never cut text (D-174).
            if sw <= 0.0 || cell.s.is_empty() || (col.kind == Kind::Rating && self.stars) {
                return None;
            }
            let face = if skin.prototype {
                cell_style(&col.id, playing, &skin.pal).0
            } else {
                Face::Ui
            };
            let cached = cell.w.get();
            let w = if face == Face::Ui && !cached.is_nan() {
                cached
            } else {
                measure(face, &cell.s)
            };
            let (_, max) = columns::text_x(col.align, sx, sw, w);
            if w <= max {
                return None;
            }
            return Some(CutCell {
                item,
                column: n,
                rect: Rect::new(sx, row_y, sw, ROW_H),
                text: cell.s.clone(),
            });
        }
        None
    }

    /// The column whose name the column header in `head` cuts off at a point (D-058's header over
    /// the rows of `list`, drawn at `HEAD_TEXT`): its index, its box in the header and its whole
    /// name. None off the header, on the playing mark's nameless column or a name that fits.
    pub fn cut_head_at(
        &self,
        head: Rect,
        list: Rect,
        x: f32,
        y: f32,
        measure: &mut dyn FnMut(Face, f32, &str) -> f32,
    ) -> Option<(usize, Rect, &str)> {
        if !head.contains(x, y) {
            return None;
        }
        let k = self.head_column_at(list, x)?;
        let col = self.cols.get(k)?;
        if col.kind == Kind::Playing {
            return None;
        }
        let (_, _, spans) = self.column_layout(list);
        let &(sx, sw) = spans.get(k)?;
        let w = measure(Face::Ui, HEAD_TEXT, &col.name);
        let (_, max) = columns::text_x(col.align, sx, sw, w);
        (w > max).then_some((k, Rect::new(sx, head.y, sw, head.h), col.name.as_str()))
    }
}
