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
        let gutter = if self.bar(rect).is_some() {
            GUTTER
        } else {
            0.0
        };
        let art_col = self.art_col(rect);
        if x < rect.x + art_col {
            return None;
        }
        let spans = columns::spans(
            &COLUMNS,
            rect.x + art_col,
            (rect.w - art_col - gutter).max(0.0),
        );
        let cells = self.text.get(&item)?;
        let row_y = rect.y + self.map().row_of(item) as f32 * ROW_H - self.scroll;
        let playing = self.playing == Some(item);
        let texts = COLUMNS
            .iter()
            .zip(&spans)
            .filter(|(c, _)| matches!(c.cell, columns::Cell::Text(_)));
        for (n, ((col, &(sx, sw)), cell)) in texts.zip(cells).enumerate() {
            if x < sx || x >= sx + sw {
                continue;
            }
            if sw <= 0.0 || cell.s.is_empty() {
                return None;
            }
            let face = if skin.prototype {
                cell_style(n, playing, &skin.pal).0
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
}
