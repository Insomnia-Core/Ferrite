use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CellPosition {
    pub col: usize,
    pub row: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionRange {
    pub start: CellPosition,
    pub end: CellPosition,
}

impl SelectionRange {
    pub fn new(first: CellPosition, second: CellPosition) -> Self {
        let (start, end) = if (first.row, first.col) <= (second.row, second.col) {
            (first, second)
        } else {
            (second, first)
        };
        Self { start, end }
    }

    pub fn contains(self, col: usize, row: usize) -> bool {
        let position = (row, col);
        position >= (self.start.row, self.start.col) && position <= (self.end.row, self.end.col)
    }

    pub fn clip_rows(self, rows: Range<usize>, cols: usize) -> Option<Self> {
        if self.end.row < rows.start || self.start.row >= rows.end {
            return None;
        }
        let start = if self.start.row < rows.start {
            CellPosition {
                col: 0,
                row: rows.start,
            }
        } else {
            self.start
        };
        let end = if self.end.row >= rows.end {
            CellPosition {
                col: cols - 1,
                row: rows.end - 1,
            }
        } else {
            self.end
        };
        Some(Self { start, end })
    }
}

#[derive(Default)]
pub struct TextSelection {
    anchor: Option<CellPosition>,
    extent: Option<CellPosition>,
    has_extent: bool,
    dragging: bool,
}

impl TextSelection {
    pub fn begin(&mut self, position: CellPosition) {
        self.anchor = Some(position);
        self.extent = Some(position);
        self.has_extent = false;
        self.dragging = true;
    }

    pub fn extend(&mut self, position: CellPosition) {
        if self.dragging {
            self.extent = Some(position);
            self.has_extent = true;
        }
    }

    pub fn finish(&mut self) {
        self.dragging = false;
    }

    pub fn clear(&mut self) {
        self.anchor = None;
        self.extent = None;
        self.has_extent = false;
        self.dragging = false;
    }

    pub fn select(&mut self, range: SelectionRange) {
        self.anchor = Some(range.start);
        self.extent = Some(range.end);
        self.has_extent = true;
        self.dragging = false;
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging
    }

    pub fn has_moved(&self) -> bool {
        self.anchor != self.extent
    }

    pub fn range(&self) -> Option<SelectionRange> {
        if self.has_extent {
            Some(SelectionRange::new(self.anchor?, self.extent?))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_range_is_ordered_and_inclusive() {
        let start = CellPosition { col: 2, row: 1 };
        let end = CellPosition { col: 4, row: 2 };
        let range = SelectionRange::new(end, start);

        assert_eq!(range.start, start);
        assert_eq!(range.end, end);
        assert!(range.contains(7, 1));
        assert!(range.contains(0, 2));
        assert!(!range.contains(1, 1));
        assert!(!range.contains(5, 2));
        assert_eq!(
            SelectionRange::new(start, start),
            SelectionRange { start, end: start }
        );
    }

    #[test]
    fn selection_tracks_drag_until_released() {
        let start = CellPosition { col: 1, row: 0 };
        let end = CellPosition { col: 3, row: 0 };
        let mut selection = TextSelection::default();

        selection.begin(start);
        assert!(selection.is_dragging());
        selection.extend(end);
        selection.finish();

        assert!(!selection.is_dragging());
        assert_eq!(selection.range(), Some(SelectionRange { start, end }));
        selection.clear();
        assert!(selection.range().is_none());
    }

    #[test]
    fn dragging_within_one_cell_selects_that_character() {
        let position = CellPosition { col: 2, row: 1 };
        let mut selection = TextSelection::default();
        selection.begin(position);
        assert!(selection.range().is_none());
        selection.extend(position);
        selection.finish();
        assert_eq!(
            selection.range(),
            Some(SelectionRange {
                start: position,
                end: position
            })
        );
    }
}
