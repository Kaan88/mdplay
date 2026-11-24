//! Undo and redo for Layout Editing Mode (D-022): snapshots of the layout text, in memory only.

/// Snapshots kept at most on each side.
pub const DEPTH: usize = 64;
/// Bytes of snapshot text kept at most on each side; the oldest go first.
pub const MAX_BYTES: usize = 1 << 20;

#[derive(Default, Debug)]
pub struct History {
    undo: Vec<String>,
    redo: Vec<String>,
}

impl History {
    pub fn new() -> History {
        History::default()
    }
    pub fn record(&mut self, before: String) {
        self.undo.push(before);
        self.redo.clear();
        trim(&mut self.undo);
    }
    pub fn undo(&mut self, current: String) -> Option<String> {
        let prev = self.undo.pop()?;
        self.redo.push(current);
        trim(&mut self.redo);
        Some(prev)
    }
    pub fn redo(&mut self, current: String) -> Option<String> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        trim(&mut self.undo);
        Some(next)
    }
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }
}

/// Drops the oldest entries while there are more than `DEPTH` or their bytes exceed `MAX_BYTES`;
/// the newest is always kept.
fn trim(side: &mut Vec<String>) {
    let mut bytes: usize = side.iter().map(String::len).sum();
    let mut drop = 0;
    while side.len() - drop > DEPTH || (bytes > MAX_BYTES && side.len() - drop > 1) {
        bytes -= side[drop].len();
        drop += 1;
    }
    side.drain(..drop);
}

#[cfg(test)]
mod tests;
