//! The adaptive difficulty engine, `adapt_engine` (crates/adapt_engine: pure logic, shared with
//! Latka Adventures), on Nat Han's skills ([`Skill`]); the wiring into play is
//! `crate::game::adaptive`; the save holds the story dial and the profile, `crate::save`.
//! The engine's rules and pieces are documented in its crate. Here: the skills, the engine's
//! generic types named for them, and [`sim`], synthetic Nat Han players for tuning and tests
//! (`cargo run --example simulate -- --all`).
//!
//! Never tell the player: nothing here produces a label, and [`Cue`]s are for the game (Han's
//! lines, logs), not for display.

pub use adapt_engine::*;
pub use adapt_engine::{assist, frustration, mood, story, window};

pub mod sim;
pub mod skill;

pub use skill::Skill;

/// The engine's profile module, its types named for Nat Han's skills.
pub mod profile {
    pub use adapt_engine::profile::*;
    pub type PlayerProfile = adapt_engine::profile::PlayerProfile<super::Skill>;
    pub type AdaptEvent = adapt_engine::profile::AdaptEvent<super::Skill>;
    pub type Cue = adapt_engine::profile::Cue<super::Skill>;
    pub type ActiveRoom = adapt_engine::profile::ActiveRoom<super::Skill>;
    pub type RoomSkill = adapt_engine::profile::RoomSkill<super::Skill>;
}

/// The engine's choosing, its request named for Nat Han's skills.
pub mod choose {
    pub use adapt_engine::choose::*;
    pub type RoomRequest = adapt_engine::choose::RoomRequest<super::Skill>;
}

/// The engine's calibration; the probes exercise [`CALIBRATION_SKILL`].
pub mod calibration {
    pub use adapt_engine::calibration::*;
    pub const CALIBRATION_SKILL: super::Skill = super::Skill::Precision;
}

pub use choose::RoomRequest;
pub use profile::{ActiveRoom, AdaptEvent, Cue, PlayerProfile, RoomSkill};
