//! What a room exercises, and how hard.

use std::fmt::Debug;
use std::hash::Hash;

/// Difficulty band of one skill: 1 (gentlest) ..= 10 (hardest).
pub type Band = u8;
pub const MIN_BAND: Band = 1;
pub const MAX_BAND: Band = 10;

/// The game's skills: the things a room (or a level's stretch) can ask of the player, each with
/// its own band, spread and window. A small `Copy` enum in practice.
pub trait SkillSet: Copy + Eq + Ord + Hash + Debug + Send + Sync + 'static {
    /// Every skill, in [`SkillSet::index`] order (`all()[s.index()] == s`).
    fn all() -> &'static [Self];
    /// Index into per-skill arrays.
    fn index(self) -> usize;
    /// Short lowercase name (simulator output, debug logs, saves). Never shown to the player.
    fn name(self) -> &'static str;
    /// The skill the placement rooms test, and the pick when nothing is unlocked.
    fn calibration() -> Self;
    fn count() -> usize {
        Self::all().len()
    }
}

/// Clamp any integer into `MIN_BAND..=MAX_BAND`.
pub fn clamp_band(b: i32) -> Band {
    b.clamp(MIN_BAND as i32, MAX_BAND as i32) as Band
}
