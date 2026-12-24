//! The tiles: what each kind of tile is (solid, one-way, deadly, a gadget) and the gadget
//! numbers (springs, belts, fans, bumpers, cushions). The level format (`level.rs` in the game)
//! parses its characters into these.

use bevy::prelude::*;

pub const TILE: f32 = 16.0;
/// Upward speed (px/s) a trampoline (`T`) springs you up at: 540²/2800 ≈ 104 px ≈ 6.5 tiles
/// in normal gravity, and the toot comes back on top.
pub const SPRING_SPEED: f32 = 540.0;
/// A conveyor belt (`{` `}`) moves whoever stands on it this fast (px/s): 2.5 tiles/s. Jumping or
/// stepping off keeps its speed, like a moving platform's.
pub const BELT_SPEED: f32 = 40.0;
/// A fan (`*`) blows straight up through this many empty tiles above it...
pub const FAN_REACH: i32 = 6;
/// ...twice that while the band plays Giant Steps (every fan, laid any way: `game::TileMood`).
pub const GIANT_FAN_REACH: i32 = 2 * FAN_REACH;
/// While the band plays Giant Steps a ceiling cushion (`m`) bats you back down this much
/// slower: a soft paddle, so you can toot back up into it and rally along under it.
pub const GIANT_CUSHION_BAT: f32 = 0.1;
/// While the band's fired up, conveyor belts and wall fans' gusts run this much faster.
pub const FIRED_UP_TILES: f32 = 1.5;
/// In the waltz a trampoline catches whoever lands on it and springs them on the next ONE this
/// much faster (≈ ×2 the height); a cushion or a bumper hit on ONE flings this much faster too.
pub const WALTZ_SPRING_BOOST: f32 = 1.4;
/// ...lifting whoever's in its column (px/s², on top of gravity)...
pub const FAN_LIFT: f32 = 2600.0;
/// ...up to this rising speed (px/s): you float up the column and bob at its top.
pub const FAN_RISE: f32 = 200.0;
/// A bumper (`(` `)`, a sideways spring) bats whoever runs or flies into its face back this
/// fast (px/s, kept until they land or hit a wall, like a platform's launch)...
pub const BUMPER_SPEED: f32 = 240.0;
/// ...and this fast up (px/s, at least).
pub const BUMPER_LIFT: f32 = 300.0;
/// A wall fan (`e` `w`) pushes whoever's in its gust along this fast (px/s, on top of their
/// own speed, like a belt's): 1.5 tiles a second short of a run against it.
pub const WIND_SPEED: f32 = 110.0;
/// A wall cushion (`b` `d`) catches whoever runs or flies into its face: they sink into it and
/// it holds them this long (s; in the waltz, until the next ONE), then slings them away (a
/// jump fires it early)...
pub const CUSHION_HOLD: f32 = 0.2;
/// ...this fast (px/s, kept until they land or hit a wall, like a bumper's), with nothing held
/// as it fires...
pub const CUSHION_FLING: f32 = 420.0;
/// ...and this fast up (px/s).
pub const CUSHION_LIFT: f32 = 260.0;
/// Held into the cushion as it fires (pulled back, a slingshot): steep, (away, up) px/s.
pub const CUSHION_STEEP: (f32, f32) = (150.0, 520.0);
/// Held away from it: long and flat, (away, up) px/s.
pub const CUSHION_LONG: (f32, f32) = (600.0, 220.0);

/// A wall cushion's shot (away from its face, up; px/s) for the aim held as it fires: `aim`
/// > 0 away from the cushion ([`CUSHION_LONG`]), < 0 into it ([`CUSHION_STEEP`]), 0 neither
/// ([`CUSHION_FLING`], [`CUSHION_LIFT`]).
pub fn cushion_shot(aim: f32) -> (f32, f32) {
    if aim > 0.0 {
        CUSHION_LONG
    } else if aim < 0.0 {
        CUSHION_STEEP
    } else {
        (CUSHION_FLING, CUSHION_LIFT)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Reflect)]
pub enum Tile {
    Empty,
    Solid,
    OneWay,
    SpikesUp,
    SpikesDown,
    Liquid,
    /// Solid ground with a greasy top (`_`).
    Grease,
    /// Floor spikes splatted over: safe, solid on top (one-way). Only made at runtime.
    StainUp,
    /// Ceiling spikes splatted over: safe, solid on top (one-way). Only made at runtime.
    StainDown,
    /// Breakable brick (`%`): solid, smashed by rising into it from below.
    Brick,
    /// Crumbling platform (`-`): one-way; falls a moment after someone stands on it.
    Crumble,
    /// Trampoline (`T`): a solid block that springs whoever lands on top up high.
    Trampoline,
    /// Conveyor belt (`{`: moving left, `}`: right): solid, carries whoever stands on it at
    /// [`BELT_SPEED`].
    BeltLeft,
    BeltRight,
    /// Fan (`*`): a solid grate blowing up its column ([`FAN_REACH`] empty tiles above it).
    Fan,
    /// Bumper: a solid block with a spring on one face (`(`: its left face, `)`: its right).
    /// Running or flying into that face bats you back ([`BUMPER_SPEED`], [`BUMPER_LIFT`]).
    BumperLeft,
    BumperRight,
    /// Beat blocks: red (`[`) are solid on even bars of the music and gone on odd ones, blue
    /// (`]`) the other way round. The `Off` variants are the gone ones (only made at runtime,
    /// but `]` starts as one: bar 0 is even).
    BeatRed,
    BeatRedOff,
    BeatBlue,
    BeatBlueOff,
    /// Fans laid sideways or upside down: a ceiling fan (`!`) blowing down its column, wall fans
    /// blowing right (`e`, east) and left (`w`, west) along their row ([`FAN_REACH`] empty
    /// tiles, like `*`). See [`Level::wind`].
    FanDown,
    FanRight,
    FanLeft,
    /// Cushions laid sideways or upside down: one on a wall (`b`: its spring on its right
    /// face, `d`: its left) flings whoever runs or flies into it away ([`CUSHION_FLING`]); one
    /// on a ceiling (`m`) springs a head bumped into it back down ([`SPRING_SPEED`]). Both give
    /// the toot back, like `T`.
    CushionRight,
    CushionLeft,
    CushionDown,
    /// Brushes sticking out of a wall sideways (`|`), pointing away from the wall beside them
    /// (right: the wall's on their left), deadly in that half of the tile.
    SpikesRight,
    SpikesLeft,
}

impl Tile {
    pub fn is_deadly(self) -> bool {
        matches!(self, Tile::SpikesUp | Tile::SpikesDown | Tile::Liquid | Tile::SpikesRight | Tile::SpikesLeft)
    }

    /// Blocks from every side (ground, grease, bricks, trampolines). (A brick gives way to
    /// anyone rising into it: `game::step_body`.)
    pub fn is_solid(self) -> bool {
        matches!(
            self,
            Tile::Solid
                | Tile::Grease
                | Tile::Brick
                | Tile::Trampoline
                | Tile::BeltLeft
                | Tile::BeltRight
                | Tile::Fan
                | Tile::BumperLeft
                | Tile::BumperRight
                | Tile::BeatRed
                | Tile::BeatBlue
                | Tile::FanDown
                | Tile::FanRight
                | Tile::FanLeft
                | Tile::CushionRight
                | Tile::CushionLeft
                | Tile::CushionDown
        )
    }

    /// A conveyor belt's speed (px/s, negative: left), 0 for anything else.
    pub fn belt(self) -> f32 {
        match self {
            Tile::BeltLeft => -BELT_SPEED,
            Tile::BeltRight => BELT_SPEED,
            _ => 0.0,
        }
    }

    /// A bumper's springy face: -1 its left face, 1 its right, 0 not a bumper.
    pub fn bumper(self) -> f32 {
        match self {
            Tile::BumperLeft => -1.0,
            Tile::BumperRight => 1.0,
            _ => 0.0,
        }
    }

    /// A wall cushion's springy face: -1 its left face, 1 its right, 0 not one.
    pub fn fling(self) -> f32 {
        match self {
            Tile::CushionLeft => -1.0,
            Tile::CushionRight => 1.0,
            _ => 0.0,
        }
    }

    /// Any fan, the way it blows: (x, y), y up.
    pub fn fan(self) -> Option<(i32, i32)> {
        match self {
            Tile::Fan => Some((0, 1)),
            Tile::FanDown => Some((0, -1)),
            Tile::FanRight => Some((1, 0)),
            Tile::FanLeft => Some((-1, 0)),
            _ => None,
        }
    }

    /// A beat block, on or off.
    pub fn is_beat(self) -> bool {
        matches!(self, Tile::BeatRed | Tile::BeatRedOff | Tile::BeatBlue | Tile::BeatBlueOff)
    }

    /// A beat block as it is on a bar of this parity (`odd`); anything else as it is.
    pub fn on_bar(self, odd: bool) -> Tile {
        match self {
            Tile::BeatRed | Tile::BeatRedOff => {
                if odd {
                    Tile::BeatRedOff
                } else {
                    Tile::BeatRed
                }
            }
            Tile::BeatBlue | Tile::BeatBlueOff => {
                if odd {
                    Tile::BeatBlue
                } else {
                    Tile::BeatBlueOff
                }
            }
            t => t,
        }
    }

    /// Solid on top only: you jump up through it and stand on it (`=`, stains, crumbling
    /// platforms).
    pub fn is_one_way(self) -> bool {
        matches!(self, Tile::OneWay | Tile::StainUp | Tile::StainDown | Tile::Crumble)
    }

    /// The stain a splat on this tile leaves, if it's spikes.
    pub fn stained(self) -> Option<Tile> {
        match self {
            Tile::SpikesUp => Some(Tile::StainUp),
            Tile::SpikesDown => Some(Tile::StainDown),
            _ => None,
        }
    }
}

