//! Pixel art, generated at startup from ASCII pixel grids (no image files).
//! Everything is 16x16 unless noted on the [`SpriteId`] variant.

use bevy::{asset::RenderAssetUsages, platform::collections::HashMap, prelude::*};
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

mod backdrops;
mod buddy;
mod chanukah;
mod characters;
mod gadgets;
mod items;
pub mod palette;
mod tiles;

pub use palette::Pixels;

pub fn plugin(app: &mut App) {
    app.add_systems(PreStartup, build_sprites);
}

/// Every sprite in the game. Animated ones have several frames (see [`Sprites::frames`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Reflect)]
pub enum SpriteId {
    // The hero: a swirly poo with googly eyes and a tiny cape. 16x16, feet at the bottom row.
    PooIdle,
    PooRun,
    PooJump,
    PooFall,
    /// Death animation frames (squash into a splat).
    PooSplat,
    // Han the plumber: overalls, cap, mustache, plunger. 16x16 (he's short), feet at the bottom.
    HanIdle,
    HanRun,
    HanJump,
    /// Han braced for a boost: plunger up, feet planted. 16x20 (feet at the bottom), 2 frames.
    HanBraced,
    /// Han intercepting: arms out like a goalkeeper. 2 frames.
    HanIntercept,
    /// Han plunging (Side B's encore): cup down, raised then pushed. 16x20, 2 frames.
    HanPlunge,
    /// Han yanking his plunger out, cup up high (Side B's encore). 16x20, 1 frame.
    HanYank,
    /// Han going ahead into a hazard: determined march, plunger levelled. 4 frames.
    HanMarch,
    /// Han floating down on his plunger. 16x24 (feet at the bottom), 2 frames.
    HanParachute,
    /// Han winded (his back, or the fired-up band's pace): bent over, sweating. 2 frames.
    HanWinded,
    /// Han splatted in sewage, sinking. 3 frames.
    HanSplat,
    /// Han paddling the air under Giant Steps. 2 frames.
    HanPaddle,
    /// Han rolling along with the laughing band. 4 frames.
    HanRoll,
    /// Han's big raft: frames 0/1/2 are its left, middle and right segments. 16x16.
    HanRaft,
    /// Gate markers: gold music-staff trim on a giant wall's face, its note emblem, the staff
    /// a glide launch's 3/4 emblems, a mega wall's red plunger-handle
    /// notches and yellow plumber's tape (16x16 overlays).
    GiantTrim,
    GiantEmblem,
    WaltzEmblem,
    LedgeNotch,
    PlumberTape,
    /// Golden nugget, spinning frames. 16x16 with the nugget ~8px centered.
    Nugget,
    /// Checkpoint: toilet-paper holder, untouched / unrolled after touching. 16x16.
    CheckpointOff,
    CheckpointOn,
    /// Goal: a plunger stuck in the ground with a waving flag. 16x32 (two tiles tall), frames wave.
    GoalFlag,
    /// Decorative throne next to the goal. 32x32.
    Throne,
    /// Floor spikes (row of upturned toilet brushes). 16x16, bristles in the bottom half.
    SpikesUp,
    /// Ceiling spikes. 16x16, top half.
    SpikesDown,
    /// Splat stain over floor / ceiling spikes (drawn on top of the spikes). 16x16.
    StainUp,
    StainDown,
    /// Stain raft floating on liquid, bobbing frames. 16x16 (art in the top ~8px).
    StainRaft,
    /// Grease on the ground, per world. 16x16, tiles like GroundTop.
    Grease(u8),
    /// Deadly liquid surface tile (animated ripple) and fill tile, per world tint.
    LiquidTop(u8),
    LiquidFill(u8),
    /// Fly, wing-flap frames. 8x8.
    Fly,
    /// Air-freshener can (on the floor), 16x16; and the spray jet segment (animated), 16x16.
    SprayCan,
    SprayJet,
    /// Moving platform segments, one per tile of platform width. 16x16 (art in the top ~8px).
    PlatformTp,
    PlatformDuck,
    PlatformPlunger,
    /// Ground tiles per world (1..=5): grass-equivalent top surface, and interior fill.
    GroundTop(u8),
    GroundFill(u8),
    /// One-way platform per world. 16x16, art in the top ~5px.
    OneWay(u8),
    /// Full-screen backdrop per world: 256x144, tiled horizontally, drawn with parallax.
    Backdrop(u8),
    /// Small square particle (white; tint it). 2x2.
    Particle,
    /// Eighth-note particle (white; tint it) for the Giant Steps jump trail and badge. 6x7.
    Note,
    /// Green "toot" cloud puff for the double jump, frames grow and fade. 16x16.
    TootPuff,
    /// UI icons: nugget 8x8, lock 8x8; the band counters' horn, note and sweat drop, 8x8.
    IconNugget,
    IconLock,
    IconHorn,
    IconNote,
    IconSweat,
    /// The nervous band (Side B's set list). 8x8.
    IconJitters,
    /// Breakable brick (a bar of old soap). 16x16.
    Brick,
    /// Crumbling platform (soggy cardboard), whole and cracking. 16x16, art in the top ~9px.
    Crumble,
    /// Trampoline (a whoopee cushion), puffed and squashed. 16x16.
    Trampoline,
    /// Crusher: riveted steel (one per cell of its block), its angry face, the hazard stripes
    /// on its slamming side (along the bottom; rotated). 16x16.
    CrusherBody,
    CrusherFace,
    CrusherStripes,
    /// Conveyor belt moving right (flip it for left), 4 frames. 16x16.
    Belt,
    /// Fan in its grate, 2 frames. 16x16.
    Fan,
    /// A puff of a fan's updraft (white; tint it). 4x6.
    Wisp,
    /// Bumper: a rubber duck, its springy face on the right (flip it for left). 16x16.
    Bumper,
    /// Beat blocks: there, and gone (an outline). 16x16.
    BeatRed,
    BeatBlue,
    /// The secret's grate: bars over a hole in the wall (Han behind it). 16x32.
    Grate,
    // The dreidel level (`game::dreidel`).
    /// A Torah scroll, glinting. 16x16, 4 frames.
    TorahScroll,
    /// A Yavan (Greek soldier) marching, facing right. 16x24 (feet at the bottom), 2 frames.
    YavanWalk,
    /// A Yavan staring at the dreidel. 16x24, 2 frames.
    YavanStare,
    /// Nat's buddy, the dreidel, spinning (the face turns nun, gimel, hei, shin). 16x16, 4 frames.
    DreidelSpin,
    /// The dreidel toppled over, showing nun, gimel, hei or shin. 16x16, 4 frames.
    DreidelDown,
    /// A little dreidel: the level's coins, spinning. 16x16, 4 frames.
    DreidelCoin,
    /// The menorah (the level's goal), dark until the scrolls are in, then lit. 32x32.
    MenorahDark,
    MenorahLit,
    /// Rabbi Shimon bar Yochai and his son learning in their cave. 32x24, 2 frames.
    Rashbi,
    /// Their carob tree. 32x32.
    Carob,
    /// A cave's back wall (dark rock), behind its open cells. 16x16.
    CaveBack,
    /// The HUD's scroll counter. 8x8.
    IconScroll,
}

#[derive(Resource, Debug, Default)]
pub struct Sprites {
    map: HashMap<SpriteId, Vec<Handle<Image>>>,
}

impl Sprites {
    pub fn frames(&self, id: SpriteId) -> &[Handle<Image>] {
        self.map.get(&id).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Frame `i`, wrapping. Missing sprites give the default (white) image.
    pub fn frame(&self, id: SpriteId, i: usize) -> Handle<Image> {
        let f = self.frames(id);
        if f.is_empty() { Handle::default() } else { f[i % f.len()].clone() }
    }

    pub fn get(&self, id: SpriteId) -> Handle<Image> {
        self.frame(id, 0)
    }
}

impl SpriteId {
    /// Every sprite, including each world's variants (1..=6). Handy for tests and tools.
    pub fn all() -> Vec<SpriteId> {
        use SpriteId::*;
        let mut v = vec![
            PooIdle, PooRun, PooJump, PooFall, PooSplat, HanIdle, HanRun, HanJump, HanBraced, HanIntercept,
            HanPlunge, HanYank, HanMarch, HanParachute, HanWinded, HanSplat, HanPaddle, HanRoll, HanRaft, GiantTrim, GiantEmblem,
            WaltzEmblem, LedgeNotch, PlumberTape, Nugget,
            CheckpointOff, CheckpointOn, GoalFlag, Throne, SpikesUp, SpikesDown, StainUp, StainDown,
            StainRaft, Fly, SprayCan,
            SprayJet, PlatformTp, PlatformDuck, PlatformPlunger, Particle, Note, TootPuff, IconNugget,
            IconLock, IconHorn, IconNote, IconSweat, IconJitters, Brick, Crumble, Trampoline, CrusherBody, CrusherFace,
            CrusherStripes, Belt, Fan, Wisp, Bumper, BeatRed, BeatBlue, Grate, TorahScroll, YavanWalk, YavanStare,
            DreidelSpin, DreidelDown, DreidelCoin, MenorahDark, MenorahLit, Rashbi, Carob, CaveBack, IconScroll,
        ];
        for w in tiles::WORLDS {
            v.extend([GroundTop(w), GroundFill(w), OneWay(w), LiquidTop(w), LiquidFill(w), Backdrop(w), Grease(w)]);
        }
        v
    }

    /// Documented size of every frame of this sprite, in pixels.
    pub fn size(self) -> (u32, u32) {
        use SpriteId::*;
        match self {
            GoalFlag | Grate => (16, 32),
            HanBraced | HanPlunge | HanYank => (16, 20),
            HanParachute | YavanWalk | YavanStare => (16, 24),
            MenorahDark | MenorahLit | Carob => (32, 32),
            Rashbi => (32, 24),
                Throne => (32, 32),
            Fly | IconScroll | IconNugget | IconLock | IconHorn | IconNote | IconSweat | IconJitters => (8, 8),
            Particle => (2, 2),
            Note => (6, 7),
            Wisp => (4, 6),
            Backdrop(_) => (backdrops::W as u32, backdrops::H as u32),
            _ => (16, 16),
        }
    }
}

/// Render every frame of a sprite as plain RGBA8 (sRGB) pixels. Pure: no Bevy app needed.
/// World numbers outside 1..=6 are clamped.
pub fn render(id: SpriteId) -> Vec<Pixels> {
    use SpriteId::*;
    match id {
        PooIdle => characters::poo_idle(),
        PooRun => characters::poo_run(),
        PooJump => characters::poo_jump(),
        PooFall => characters::poo_fall(),
        PooSplat => characters::poo_splat(),
        HanIdle => characters::han_idle(),
        HanRun => characters::han_run(),
        HanJump => characters::han_jump(),
        HanBraced => buddy::han_braced(),
        HanIntercept => buddy::han_intercept(),
        HanPlunge => buddy::han_plunge(),
        HanYank => buddy::han_yank(),
        HanMarch => buddy::han_march(),
        HanParachute => buddy::han_parachute(),
        HanWinded => buddy::han_winded(),
        HanSplat => buddy::han_splat(),
        HanPaddle => buddy::han_paddle(),
        HanRoll => buddy::han_roll(),
        HanRaft => buddy::han_raft(),
        GiantTrim => buddy::giant_trim(),
        GiantEmblem => buddy::giant_emblem(),
        WaltzEmblem => buddy::waltz_emblem(),
        LedgeNotch => buddy::ledge_notches(),
        PlumberTape => buddy::plumber_tape(),
        Nugget => items::nugget(),
        CheckpointOff => items::checkpoint_off(),
        CheckpointOn => items::checkpoint_on(),
        GoalFlag => items::goal_flag(),
        Throne => items::throne(),
        SpikesUp => items::spikes_up(),
        SpikesDown => items::spikes_down(),
        StainUp => items::stain_up(),
        StainDown => items::stain_down(),
        StainRaft => items::stain_raft(),
        Grease(w) => tiles::grease(w),
        LiquidTop(w) => tiles::liquid_top(w),
        LiquidFill(w) => tiles::liquid_fill(w),
        Fly => items::fly(),
        SprayCan => items::spray_can(),
        SprayJet => items::spray_jet(),
        PlatformTp => items::platform_tp(),
        PlatformDuck => items::platform_duck(),
        PlatformPlunger => items::platform_plunger(),
        GroundTop(w) => tiles::ground_top(w),
        GroundFill(w) => tiles::ground_fill(w),
        OneWay(w) => tiles::one_way(w),
        Backdrop(w) => backdrops::backdrop(w),
        Particle => items::particle(),
        Note => items::note(),
        TootPuff => items::toot_puff(),
        IconNugget => items::icon_nugget(),
        IconLock => items::icon_lock(),
        IconHorn => items::icon_horn(),
        IconNote => items::icon_note(),
        IconSweat => items::icon_sweat(),
        IconJitters => items::icon_jitters(),
        Brick => gadgets::brick(),
        Crumble => gadgets::crumble(),
        Trampoline => gadgets::trampoline(),
        CrusherBody => gadgets::crusher_body(),
        CrusherFace => gadgets::crusher_face(),
        CrusherStripes => gadgets::crusher_stripes(),
        Belt => gadgets::belt(),
        Fan => gadgets::fan(),
        Wisp => gadgets::wisp(),
        Bumper => gadgets::bumper(),
        BeatRed => gadgets::beat_red(),
        BeatBlue => gadgets::beat_blue(),
        Grate => gadgets::grate(),
        TorahScroll => chanukah::torah(),
        YavanWalk => chanukah::yavan_walk(),
        YavanStare => chanukah::yavan_stare(),
        DreidelSpin => chanukah::dreidel_spin(),
        DreidelDown => chanukah::dreidel_down(),
        DreidelCoin => chanukah::coin(),
        MenorahDark => chanukah::menorah_dark(),
        MenorahLit => chanukah::menorah_lit(),
        Rashbi => chanukah::rashbi(),
        Carob => chanukah::carob(),
        CaveBack => backdrops::cave_back(),
        IconScroll => chanukah::icon_scroll(),
    }
}

fn build_sprites(mut images: ResMut<Assets<Image>>, mut commands: Commands) {
    let mut sprites = Sprites::default();
    for id in SpriteId::all() {
        let frames = render(id)
            .into_iter()
            .map(|px| {
                images.add(Image::new(
                    Extent3d { width: px.w, height: px.h, depth_or_array_layers: 1 },
                    TextureDimension::D2,
                    px.data,
                    TextureFormat::Rgba8UnormSrgb,
                    RenderAssetUsages::RENDER_WORLD,
                ))
            })
            .collect();
        sprites.map.insert(id, frames);
    }
    commands.insert_resource(sprites);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sprite_has_frames_of_the_documented_size() {
        for id in SpriteId::all() {
            let frames = render(id);
            assert!(!frames.is_empty(), "{id:?} has no frames");
            for (i, f) in frames.iter().enumerate() {
                assert_eq!((f.w, f.h), id.size(), "{id:?} frame {i}");
                assert_eq!(f.data.len(), (f.w * f.h * 4) as usize);
                assert!(f.data.chunks_exact(4).any(|px| px[3] > 0), "{id:?} frame {i} is blank");
            }
        }
    }

    #[test]
    fn every_world_is_covered() {
        let all = SpriteId::all();
        for w in 1..=6 {
            for id in [
                SpriteId::GroundTop(w),
                SpriteId::GroundFill(w),
                SpriteId::OneWay(w),
                SpriteId::LiquidTop(w),
                SpriteId::LiquidFill(w),
                SpriteId::Backdrop(w),
                SpriteId::Grease(w),
            ] {
                assert!(all.contains(&id), "{id:?} missing");
            }
        }
    }

    #[test]
    fn animation_frame_counts() {
        use SpriteId::*;
        let n = |id| render(id).len();
        assert_eq!(n(PooRun), 4);
        assert_eq!(n(PooIdle), 2);
        assert_eq!(n(PooJump), 1);
        assert_eq!(n(PooFall), 1);
        assert_eq!(n(PooSplat), 3);
        assert_eq!(n(HanIdle), 2);
        assert_eq!(n(HanRun), 4);
        assert_eq!(n(HanJump), 1);
        assert_eq!(n(HanRaft), 3, "left, middle, right");
        assert_eq!(n(HanMarch), 4);
        assert_eq!(n(HanRoll), 4);
        assert_eq!(n(Nugget), 4);
        assert!((2..=3).contains(&n(GoalFlag)));
        assert_eq!(n(Fly), 2);
        assert_eq!(n(SprayJet), 2);
        assert!((3..=4).contains(&n(TootPuff)));
        for w in tiles::WORLDS {
            assert!((2..=3).contains(&n(LiquidTop(w))));
        }
    }

    #[test]
    fn grids_are_rectangular_and_use_only_palette_chars() {
        let all = characters::grids().into_iter().chain(items::grids()).chain(tiles::grids()).chain(buddy::grids()).chain(gadgets::grids());
        for (name, rows, pal) in all {
            if let Err(e) = palette::try_grid(&rows, pal) {
                panic!("grid {name}: {e:?}");
            }
        }
    }

    #[test]
    fn sprites_keep_a_small_palette() {
        for id in SpriteId::all() {
            if matches!(id, SpriteId::Backdrop(_)) {
                continue;
            }
            for f in render(id) {
                assert!(f.colour_count() <= 12, "{id:?} uses {} colours", f.colour_count());
            }
        }
    }

    /// Ground fill tiles in all directions and tops horizontally: their edges must be fully
    /// opaque so no gaps show between neighbours.
    #[test]
    fn ground_tiles_are_solid_at_the_edges() {
        for w in tiles::WORLDS {
            for id in [SpriteId::GroundTop(w), SpriteId::GroundFill(w), SpriteId::LiquidFill(w)] {
                let f = &render(id)[0];
                for i in 0..16 {
                    assert_eq!(f.get(0, i)[3], 255, "{id:?}");
                    assert_eq!(f.get(15, i)[3], 255, "{id:?}");
                    assert_eq!(f.get(i, 15)[3], 255, "{id:?}");
                    assert_eq!(f.get(i, 0)[3], 255, "{id:?}");
                }
            }
        }
    }
}
