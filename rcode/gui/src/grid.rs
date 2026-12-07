//! The cells of the editor laid over the pixels of the window.

/// Sizes in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid {
    pub cell: f32,
    pub line: f32,
    /// Kept above the cells for the title bar.
    pub top: f32,
}

impl Default for Grid {
    fn default() -> Self {
        Self { cell: 8.0, line: 20.0, top: 0.0 }
    }
}

/// The height of a row for a size of code. Rows also hold the lists around the
/// text, whose icons need the same air whatever the size.
pub fn line_height(size: f32) -> f32 {
    (size * 1.5 + 3.0).round()
}

impl Grid {
    /// Whole columns and rows fitting a window.
    pub fn size(&self, width: f32, height: f32) -> (u16, u16) {
        let fit = |room: f32, one: f32| (room / one).floor().clamp(1.0, 1000.0) as u16;
        (fit(width, self.cell), fit(height - self.top, self.line))
    }

    /// The cell under a point, the nearest one outside the grid.
    pub fn cell_at(&self, x: f32, y: f32) -> (u16, u16) {
        let whole = |v: f32| v.floor().clamp(0.0, 1000.0) as u16;
        (whole(x / self.cell), whole((y - self.top) / self.line))
    }

    pub fn x(&self, column: u16) -> f32 {
        f32::from(column) * self.cell
    }

    pub fn y(&self, row: u16) -> f32 {
        self.top + f32::from(row) * self.line
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: Grid = Grid { cell: 8.5, line: 20.0, top: 28.0 };

    #[test]
    fn small_text_keeps_room_around_the_icons() {
        assert_eq!(line_height(12.0), 21.0);
        assert_eq!(line_height(14.0), 24.0);
    }

    #[test]
    fn only_whole_cells_are_used() {
        assert_eq!(GRID.size(860.0, 28.0 + 20.0 * 30.0 + 19.0), (101, 30));
        assert_eq!(GRID.size(0.0, 0.0), (1, 1));
    }

    #[test]
    fn a_point_falls_in_its_cell() {
        assert_eq!(GRID.cell_at(GRID.x(3) + 1.0, GRID.y(2) + 19.0), (3, 2));
        // The title bar belongs to the first row.
        assert_eq!(GRID.cell_at(-4.0, 3.0), (0, 0));
    }
}
