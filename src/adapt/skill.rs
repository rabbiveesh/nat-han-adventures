//! What a room exercises (Nat Han's skills), and how hard.

pub use adapt_engine::skill::{Band, MAX_BAND, MIN_BAND, SkillSet, clamp_band};

/// One thing a room can ask of the player. Each has its own band, spread and window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Skill {
    /// Jumping and platforming: gap widths, ledge sizes, jump timing.
    Precision,
    /// Flies and air-freshener sprays.
    HazardTiming,
    MovingPlatforms,
    /// Giant walls (climbable under Giant Steps).
    GiantSteps,
    /// Long gaps (jumpable while the band is fired up).
    FiredUp,
    /// Glide launches (the waltz).
    Waltz,
    /// Death-mechanic rooms: some rooms expect you to die (stains).
    Stains,
    /// Grease chutes with sweaty grip.
    Grease,
    /// Han's gates: mega walls, buddy raft pools, fired-up chasms, cling shafts, trapezes.
    Buddy,
}

impl Skill {
    pub const ALL: [Skill; 9] = [
        Skill::Precision,
        Skill::HazardTiming,
        Skill::MovingPlatforms,
        Skill::GiantSteps,
        Skill::FiredUp,
        Skill::Waltz,
        Skill::Stains,
        Skill::Grease,
        Skill::Buddy,
    ];
    pub const COUNT: usize = Self::ALL.len();

    /// Index into per-skill arrays (`ALL[s.index()] == s`).
    pub fn index(self) -> usize {
        self as usize
    }

    /// Short lowercase name (simulator output, debug logs). Never shown to the player.
    pub fn name(self) -> &'static str {
        match self {
            Skill::Precision => "precision",
            Skill::HazardTiming => "hazard",
            Skill::MovingPlatforms => "platforms",
            Skill::GiantSteps => "giant",
            Skill::FiredUp => "fired",
            Skill::Waltz => "waltz",
            Skill::Stains => "stains",
            Skill::Grease => "grease",
            Skill::Buddy => "buddy",
        }
    }
}

impl SkillSet for Skill {
    fn all() -> &'static [Self] {
        &Skill::ALL
    }
    fn index(self) -> usize {
        self as usize
    }
    fn name(self) -> &'static str {
        Skill::name(self)
    }
    /// Calibration probes are jumping rooms.
    fn calibration() -> Self {
        Skill::Precision
    }
}
