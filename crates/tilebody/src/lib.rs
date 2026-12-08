//! Tile platformer bodies: the tile kinds and their gadget numbers ([`tile`]), a level's grid
//! ([`grid::Grid`]), and the shared body step ([`body::step_body`]): gravity, moving carriers,
//! tile AABB collision, trampolines, belts, fans, bumpers, cushions, bricks. Out of Nat Han
//! Adventures (Nat and Han both run on it), shared with Latka Adventures.

pub mod body;
pub mod grid;
pub mod tile;

pub use body::*;
pub use grid::Grid;
pub use tile::*;
