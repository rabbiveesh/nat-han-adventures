//! A level's tile grid, as the body step sees it: a game's level type implements [`Grid`]
//! (its size and the tile in each cell) and gets the rest.

use crate::tile::*;

/// A tile grid, row 0 at the top.
pub trait Grid {
    fn width(&self) -> usize;
    fn height(&self) -> usize;
    /// The tile in a cell inside the grid.
    fn cell(&self, col: usize, row: usize) -> Tile;

    /// The tile at (col, row); outside the grid: solid walls left, right and above (the
    /// ceiling at the top of the screen), empty below (the pit).
    fn tile(&self, col: i32, row: i32) -> Tile {
        if col < 0 || col >= self.width() as i32 || row < 0 {
            Tile::Solid
        } else if row >= self.height() as i32 {
            Tile::Empty
        } else {
            self.cell(col as usize, row as usize)
        }
    }

    /// Is grid cell (col, row) in a fan's updraft: a fan (`*`) at most [`FAN_REACH`] tiles
    /// below it, with nothing solid between?
    fn updraft(&self, col: i32, row: i32) -> bool {
        self.wind(col, row).1 > 0
    }

    /// The gusts grid cell (col, row) is in, (x, y) with y up: each fan at most [`FAN_REACH`]
    /// tiles away blowing its way at it, with nothing solid between (an updraft: y 1, a ceiling
    /// fan's downdraft: y -1; a wall fan's: x ±1). Opposite gusts cancel.
    fn wind(&self, col: i32, row: i32) -> (i32, i32) {
        self.wind_within(col, row, FAN_REACH)
    }

    /// [`Grid::wind`] with fans blowing through `reach` empty tiles (Giant Steps:
    /// [`GIANT_FAN_REACH`]).
    fn wind_within(&self, col: i32, row: i32, reach: i32) -> (i32, i32) {
        if col < 0 || col >= self.width() as i32 || self.tile(col, row).is_solid() {
            return (0, 0);
        }
        let mut wind = (0, 0);
        // Look back up each gust: (dc, dr) is grid steps towards the fan.
        for (dc, dr) in [(0, 1), (0, -1), (-1, 0), (1, 0)] {
            for k in 1..=reach {
                let t = self.tile(col + dc * k, row + dr * k);
                if let Some((x, y)) = t.fan() {
                    // Blowing back along the look (grid rows run down: y flips).
                    if (x, -y) == (-dc, -dr) {
                        wind.0 += x;
                        wind.1 += y;
                    }
                }
                if t.is_solid() {
                    break;
                }
            }
        }
        wind
    }
}
