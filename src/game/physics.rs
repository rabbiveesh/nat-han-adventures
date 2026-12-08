//! Hand-rolled player physics: tile AABB collision (X then Y) against the level grid, one-way
//! tiles and moving platforms; coyote time, jump buffering, variable jump height, the toot.
//! The music's [`Groove`] scales gravity and run speed, can make landings bounce, and in the
//! waltz boosts a ground jump on ONE (whose toot is then a weak one); the laughing band's
//! phrases nudge them a little more ([`Groove::nudge`]).
//!
//! # Grease
//! Standing on grease (`_`, any grease tile under Nat's feet) Nat slips: no braking (ground
//! decel ×[`GREASE_DECEL`], i.e. none: he keeps sliding at his speed, and pushing the other way
//! does nothing), weak steering (ground accel ×[`GREASE_STEER`]), and no jumping off it (no
//! ground jump, no coyote jump after sliding off, no toot from the ground, no laughing-band
//! bounce). His feet are back to normal the moment he's in the air (a toot after sliding off a
//! ledge works). **Sweaty grip**: while the band is nervous ([`Groove::grip`], the 3+ deaths
//! mood) grease is just ground.
//!
//! # The body step
//! [`step_body`] is the shared physics of every body (Nat and Han): gravity, riding
//! [`Carrier`]s (moving platforms, rafts, Han's head), tile collision. Nat's controller
//! ([`PlayerControl`]: input, jumps, toots, grease, bounces) wraps it; Han's AI wraps it with
//! his own (`game::han`). Han's head is a one-way carrier for Nat ([`HanHead`]); jumping off it
//! is the plunger boost ([`BOOST_SPEED`], [`HanBoosted`]; in a band zone the weak one,
//! [`WEAK_BOOST_SPEED`]). Off Han clinging to a wall (a cling shaft) it's a **kick**: the boost
//! and [`KICK_CARRY`] away from the wall. While the band's fired up it's the **running throw** instead:
//! flatter ([`THROW_SPEED`]) and far, Nat keeping [`THROW_CARRY`] on top of his run the way he
//! keeps a platform's speed ([`Body::launch`]), towards where he's facing.
//!
//! # Platform carry
//! Jumping (or stepping) off a moving platform keeps its horizontal speed ([`Body::launch`],
//! at most [`LAUNCH_MAX`]) until Nat lands or hits a wall: air control steers on top of it.
//! In the waltz the platforms glide on ONE, fast, so a jump off one then is a long launch
//! (the waltz's gate, `level::validate`). Han's head gives none, and Han himself keeps none
//! (his AI plans his jumps without it).

use bevy::prelude::*;
use leafwing_input_manager::prelude::*;

use super::groove::{
    BOUNCE_MIN_SPEED, BOUNCE_RESTITUTION, BOUNCE_SPEED, JumpedOnOne, WALTZ_ONE_BOOST, WALTZ_ONE_TOOT_SPEED,
};
use super::crushers::{BrickSmashed, CrusherBlock, Sprung, smash};
use super::{ActiveLevel, GameSet, Groove, MovingPlatform, Player, Pos, PrevPos, tuning::*};
use crate::events::{Jumped, Landed};
use crate::input::Action;
use crate::level::{FAN_REACH, FIRED_UP_TILES, GIANT_CUSHION_BAT, GIANT_FAN_REACH, WALTZ_SPRING_BOOST};

// The body step itself (tiles, carriers, gadgets) is the tilebody crate's, shared with Latka
// Adventures; Nat's and Han's tuning and the band's moods are ours.
pub use tilebody::body::*;

/// Nat's (and Han's) body: [`PLAYER_SIZE`].
pub fn player_body() -> Body {
    Body {
        vel: Vec2::ZERO,
        half: Vec2::new(PLAYER_SIZE.0, PLAYER_SIZE.1) / 2.0,
        on_ground: false,
        riding: None,
        launch: 0.0,
        pad: 0.0,
        hold: 0.0,
        aim: 0.0,
        fire: false,
    }
}

/// Nat's gravity under `groove`.
pub fn fall_of(groove: &Groove) -> Fall {
    Fall { gravity: GRAVITY * groove.gravity_now(), max_fall: MAX_FALL * groove.fall_scale(), tiles: tile_mood(groove) }
}

/// How the band bends the gadget tiles under `groove` ([`TileMood`]).
pub fn tile_mood(groove: &Groove) -> TileMood {
    let fired = if groove.fired_up() { FIRED_UP_TILES } else { 1.0 };
    TileMood {
        belt: fired,
        gust: fired,
        reach: if groove.giant_steps() { GIANT_FAN_REACH } else { FAN_REACH },
        catch: groove.waltz(),
        spring: if groove.on_the_one() { WALTZ_SPRING_BOOST } else { 1.0 },
        bat: if groove.giant_steps() { GIANT_CUSHION_BAT } else { 1.0 },
    }
}

pub(super) fn plugin(app: &mut App) {
    app.add_message::<HanBoosted>().add_systems(FixedUpdate, player_step.in_set(GameSet::Player));
}

/// Landing faster than this (px/s) writes [`Landed`].
pub const LAND_EVENT_SPEED: f32 = 100.0;
/// Ground deceleration on grease (×[`GROUND_DECEL`]): none, you keep sliding.
pub const GREASE_DECEL: f32 = 0.0;
/// Ground acceleration on grease (×[`GROUND_ACCEL`]): weak steering.
pub const GREASE_STEER: f32 = 0.2;

/// The player's controller state.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component)]
pub struct PlayerControl {
    /// +1 facing right, -1 facing left.
    pub facing: f32,
    /// Time left to ground-jump after leaving the ground.
    pub coyote: f32,
    /// Time left on a buffered jump press.
    pub buffer: f32,
    /// The mid-air toot jump is available.
    pub has_toot: bool,
    /// Releasing jump will cut the rise.
    pub cut_armed: bool,
    /// In the air from a laughing-band landing bounce: still counts as grounded for jumping.
    pub bouncing: bool,
    /// The toot left after a waltz jump on ONE: a weak one ([`WALTZ_ONE_TOOT_SPEED`]).
    pub weak_toot: bool,
    /// Standing on grease (as of the last step's landing check).
    pub on_grease: bool,
    /// Last stood on Han's head in a band zone ([`HanHead::weak`]): a (coyote) jump now is the
    /// weak boost.
    pub weak_ground: bool,
    /// Seconds since the last landing (the seasick phrase's slippery landings).
    pub since_landing: f32,
    /// The rise (px/s) the last jump cut threw away, and how long ago: what Nat would be
    /// rising at now had he held jump (the overtones phrase's toot counts it).
    pub uncut: f32,
    pub since_cut: f32,
}

impl Default for PlayerControl {
    fn default() -> Self {
        Self {
            facing: 1.0,
            coyote: 0.0,
            buffer: 0.0,
            has_toot: true,
            cut_armed: false,
            bouncing: false,
            weak_toot: false,
            on_grease: false,
            weak_ground: false,
            since_landing: f32::INFINITY,
            uncut: 0.0,
            since_cut: 0.0,
        }
    }
}

/// The player is splatted; respawns when `remaining` runs out. Frozen meanwhile.
#[derive(Component, Debug, Clone, Copy, Reflect)]
#[reflect(Component)]
pub struct Dead {
    pub remaining: f32,
}

/// Touched the goal: frozen for the results screen.
#[derive(Component, Debug, Clone, Copy, Default)]
pub(super) struct Finished;

/// Han's head as Nat sees it (written by Han's systems): a one-way carrier while `solid`;
/// jumping off it is the plunger boost while `boost`; while `block` (marching ahead) his body
/// also stops Nat walking into him from the side.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Reflect)]
#[reflect(Component)]
pub struct HanHead {
    pub solid: bool,
    pub boost: bool,
    pub block: bool,
    /// In a band zone (`Level::in_band_zone`): jumping off him (or off the coyote time after
    /// stepping off him) is the weak boost ([`WEAK_BOOST_SPEED`]), winded or not.
    pub weak: bool,
    /// Horizontal speed a boost off him adds, kept like a platform's (px/s, signed; 0 for
    /// none): clinging to a wall (a cling shaft, nervous) [`KICK_CARRY`] away from it; on the
    /// trapeze (the waltz) his swing's speed.
    pub kick: f32,
    /// The trapeze's fling, this step: Nat on his cap goes off with the boost and the kick,
    /// jump or not.
    pub fling: bool,
    /// The trapeze before its fling: Nat's jumps off him wait for it (he holds on).
    pub hold: bool,
}

/// Nat jumped off Han's head: the plunger boost (`weak`: the feeble one of a band zone;
/// `throw`: the fired-up band's running throw). Not a [`Jumped`] (the band doesn't count it).
#[derive(Message, Debug, Clone, Copy)]
pub struct HanBoosted {
    pub pos: Vec2,
    pub weak: bool,
    pub throw: bool,
    /// The laughing band's boing: Nat landed on him and sprang off, no jump needed.
    pub boing: bool,
}

/// Upward speed of the weak boost, Han's in a band zone (px/s): Nat's feet rise 300²/2800 ≈ 32
/// px above Han's head, ≈ 46 px (2.9 tiles) above Han's floor: about a normal jump (51.6 px).
/// It refreshes the toot like any landing, and the toot adds ~39 px: ≤ 85 px with ideal timing,
/// under a perfect double jump from the ground (90.5 px) and 11 px under a 6-tile giant wall.
/// The validator proves no weak boost (from wherever Han stands in the zone), and no chain of
/// them, opens a band gate (`level::validate`).
pub const WEAK_BOOST_SPEED: f32 = 300.0;

/// Upward speed of the plunger boost (px/s): Nat's feet rise 560²/2800 = 112 px = 7 tiles above
/// Han's head (≈ 7.9 tiles above Han's floor), and the refreshed toot adds ~39 px: ≈ 10.3
/// tiles with ideal timing, ≥ 9.3 for a human. In Giant Steps' low gravity it's the
/// *mega-boost*: 560²/1820 ≈ 172 px over Han's head, ≈ 15 tiles over his floor with the toot.
/// A *mega wall* is 11 tiles: out of Giant Steps' reach (a perfect GS double jump tops out at
/// ~8.7 tiles) and the plain boost's, a comfortable mega-boost (by a mega wall Han's boost is
/// full strength only while Giant Steps plays: `Level::weak_boost`).
pub const BOOST_SPEED: f32 = 560.0;

/// Upward speed of the fired-up band's running throw off Han's head (px/s): flatter than the
/// boost, about a jump...
pub const THROW_SPEED: f32 = 380.0;
/// ...and the horizontal speed it adds on top of Nat's run (px/s, kept like a platform's speed
/// until he lands or hits a wall: [`Body::launch`]).
pub const THROW_CARRY: f32 = 120.0;

/// The horizontal speed a kick off Han clinging to a wall adds, away from it (px/s, kept like a
/// platform's speed until Nat lands or hits a wall: [`Body::launch`]).
pub const KICK_CARRY: f32 = 90.0;

/// Han's head as a carrier, if it's solid (`pos` is his box center).
pub fn han_carrier(id: Entity, pos: Vec2, prev: Vec2, head: &HanHead) -> Option<Carrier> {
    head.solid.then(|| Carrier {
        id,
        x: pos.x,
        half_w: PLAYER_SIZE.0 / 2.0,
        top: pos.y + PLAYER_SIZE.1 / 2.0,
        prev_top: prev.y + PLAYER_SIZE.1 / 2.0,
        carry: pos - prev,
        launches: false,
    })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn player_step(
    time: Res<Time>,
    mut active: ResMut<ActiveLevel>,
    groove: Res<Groove>,
    assists: Res<super::Assists>,
    input: Single<&ActionState<Action>>,
    mut player: Query<
        (&mut Pos, &mut Body, &mut PlayerControl),
        (With<Player>, Without<Dead>, Without<Finished>, Without<MovingPlatform>),
    >,
    platforms: Query<(Entity, &Pos, &PrevPos, &MovingPlatform), Without<Player>>,
    han: Query<(Entity, &Pos, &PrevPos, &HanHead), (Without<Player>, Without<MovingPlatform>)>,
    mut jumped: MessageWriter<Jumped>,
    mut landed: MessageWriter<Landed>,
    mut on_one: MessageWriter<JumpedOnOne>,
    mut boosted: MessageWriter<HanBoosted>,
    crushers: Query<(Entity, &CrusherBlock, &Pos, &PrevPos), (Without<Player>, Without<MovingPlatform>)>,
    mut smashed: MessageWriter<BrickSmashed>,
    mut sprung: MessageWriter<Sprung>,
    floats: Query<(), With<super::han::HanFloat>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }
    let level = &active.level;
    let Ok((mut pos, mut body, mut ctl)) = player.single_mut() else { return };

    // --- Input -> horizontal velocity.
    let axis = input.pressed(&Action::Right) as i32 as f32 - input.pressed(&Action::Left) as i32 as f32;
    if axis != 0.0 {
        ctl.facing = axis;
    }
    let run = groove.run_scale();
    // Aboard Han's float, Left/Right paddle the float (`han::world::drift_floats`): Nat stays put.
    let paddling = body.on_ground && body.riding.is_some_and(|e| floats.contains(e));
    let target = if paddling { 0.0 } else { axis * RUN_SPEED * run };
    // Slipping on grease (no sweaty grip): can't brake, steers weakly, can't jump.
    let slipping = body.on_ground && ctl.on_grease && !groove.grip();
    ctl.since_landing += dt;
    ctl.since_cut += dt;
    let accel = run
        * if !body.on_ground {
            AIR_ACCEL
        } else if axis == 0.0 || axis * body.vel.x < 0.0 {
            GROUND_DECEL * if slipping { GREASE_DECEL } else { groove.landing_decel(ctl.since_landing) }
        } else {
            GROUND_ACCEL * if slipping { GREASE_STEER } else { 1.0 }
        };
    body.vel.x = move_towards(body.vel.x, target, accel * dt);
    // (Holding on to Han's trapeze for its fling: no walking off his cap.)
    let holding = body.riding.and_then(|e| han.get(e).ok()).is_some_and(|(_, _, _, h)| h.hold);
    if holding {
        body.vel.x = 0.0;
    }

    // --- Caught in a wall cushion: aiming it (Left/Right), and a jump fires it.
    let caught = body.pad != 0.0;
    if caught {
        body.aim = axis;
        body.fire |= input.just_pressed(&Action::Jump);
    }

    // --- Jumping.
    if caught {
        ctl.buffer = 0.0;
        ctl.coyote = 0.0;
    } else if slipping {
        ctl.coyote = 0.0;
        ctl.has_toot = true;
        ctl.weak_toot = false;
    } else if body.on_ground || ctl.bouncing {
        ctl.coyote = assists.coyote_time();
        ctl.has_toot = true;
        ctl.weak_toot = false;
    } else {
        ctl.coyote -= dt;
    }
    let pressed = input.just_pressed(&Action::Jump) && !caught;
    if pressed {
        ctl.buffer = assists.jump_buffer();
    } else {
        ctl.buffer -= dt;
    }
    let on_han = body
        .riding
        .and_then(|e| han.get(e).ok())
        .map(|(_, _, _, head)| *head);
    let fling = on_han.is_some_and(|h| h.fling && h.boost);
    let held = on_han.is_some_and(|h| h.hold);
    if (ctl.buffer > 0.0 && ctl.coyote > 0.0 && !held) || fling {
        // Off Han's head in a band zone (or just stepped off it): the weak boost, winded or not.
        let weak = on_han.map_or(!body.on_ground && ctl.weak_ground, |h| h.weak);
        if weak {
            body.vel.y = WEAK_BOOST_SPEED;
            ctl.has_toot = true;
            ctl.weak_toot = false;
            boosted.write(HanBoosted { pos: pos.0, weak: true, throw: false, boing: false });
        } else if on_han.is_some_and(|h| h.boost) && groove.fired_up() {
            // The running throw: flat and far, and the toot's fresh again.
            body.vel.y = THROW_SPEED;
            body.launch = ctl.facing * THROW_CARRY;
            ctl.has_toot = true;
            ctl.weak_toot = false;
            boosted.write(HanBoosted { pos: pos.0, weak: false, throw: true, boing: false });
        } else if on_han.is_some_and(|h| h.boost) {
            // The plunger boost: way up, and the toot's fresh again (off Han clinging to a wall,
            // a kick away from it too; off his trapeze, his swing).
            body.vel.y = BOOST_SPEED;
            let kick = on_han.map_or(0.0, |h| h.kick);
            if kick != 0.0 {
                body.launch = kick;
            }
            ctl.has_toot = true;
            ctl.weak_toot = false;
            boosted.write(HanBoosted { pos: pos.0, weak: false, throw: false, boing: false });
        } else {
            body.vel.y = JUMP_SPEED * groove.jump_scale();
            if groove.on_the_one() {
                // A waltz step on ONE: higher, golden, and its toot is a weak one.
                body.vel.y *= WALTZ_ONE_BOOST;
                ctl.weak_toot = true;
                on_one.write(JumpedOnOne { pos: pos.0 });
            }
            jumped.write(Jumped { pos: pos.0, double: false });
        }
        ctl.buffer = 0.0;
        ctl.coyote = 0.0;
        // (Flung, jump or not: no letting go of jump to cut it short.)
        ctl.cut_armed = !fling;
        ctl.uncut = 0.0;
        ctl.bouncing = false;
        // Still riding for this step: `step_body` carries the jump off with the platform and
        // hands over its speed.
        body.on_ground = false;
    } else if pressed && ctl.has_toot && !slipping {
        let base = if ctl.weak_toot { WALTZ_ONE_TOOT_SPEED } else { DOUBLE_JUMP_SPEED };
        // Letting go of jump to toot cut the rise: the overtones count the rise he'd have had
        // (with the heaviest gravity there could have been, so never more).
        let heaviest = GRAVITY * groove.gravity_scale * (1.0 + super::groove::ALIEN_PULSE);
        let held = ctl.uncut - heaviest * ctl.since_cut;
        body.vel.y = groove.toot_speed(base, body.vel.y.max(held));
        ctl.uncut = 0.0;
        ctl.has_toot = false;
        ctl.weak_toot = false;
        ctl.buffer = 0.0;
        ctl.cut_armed = true;
        jumped.write(Jumped { pos: pos.0, double: true });
    }
    if ctl.cut_armed && !input.pressed(&Action::Jump) && body.vel.y > 0.0 {
        ctl.uncut = body.vel.y;
        ctl.since_cut = 0.0;
        body.vel.y *= JUMP_CUT;
        ctl.cut_armed = false;
    }
    if body.vel.y <= 0.0 {
        ctl.cut_armed = false;
    }

    // --- Move: gravity, carriers, collisions.
    let mut carriers: Vec<Carrier> =
        platforms.iter().map(|(e, p, prev, plat)| Carrier::platform(e, p.0, prev.0, plat.width)).collect();
    // (A hop off Han's float keeps none of his speed: Han kicks to stay under Nat instead.)
    for c in &mut carriers {
        c.launches &= !floats.contains(c.id);
    }
    let mut blockers = Vec::new();
    for (e, p, prev, head) in &han {
        carriers.extend(han_carrier(e, p.0, prev.0, head));
        if head.block {
            let h = Vec2::new(PLAYER_SIZE.0, PLAYER_SIZE.1) / 2.0;
            blockers.push((p.0 - h, p.0 + h));
        }
    }
    let mut solids = Vec::new();
    for (e, block, p, prev) in &crushers {
        carriers.push(block.carrier(e, p.0, prev.0));
        solids.push(block.bounds(p.0));
    }
    let contact = step_body(level, &mut pos.0, &mut body, fall_of(&groove), &carriers, &blockers, &solids, dt);
    if contact.bricks.iter().any(Option::is_some) {
        smash(&mut active, contact.smashed(), &mut smashed);
    }
    let level = &active.level;
    if contact.sprung || contact.bumped {
        // Off a trampoline (or a bumper): way up, and the toot's back.
        ctl.has_toot = true;
        ctl.weak_toot = false;
        ctl.cut_armed = false;
        ctl.bouncing = false;
        ctl.coyote = 0.0;
        sprung.write(Sprung { pos: pos.0, han: false });
    }
    if let Some(v) = contact.launch {
        body.launch = v.clamp(-LAUNCH_MAX, LAUNCH_MAX);
    }
    let mut ground = contact.ground;
    let on_grease = ground && contact.riding.is_none() && grease_underfoot(level, pos.0, body.half);
    ctl.on_grease = on_grease;
    if ground {
        if !contact.was_on_ground && contact.fall_speed > LAND_EVENT_SPEED {
            landed.write(Landed { pos: pos.0, speed: contact.fall_speed });
        }
        if !contact.was_on_ground {
            ctl.since_landing = 0.0;
        }
        ctl.has_toot = true;
        ctl.weak_toot = false;
        let was_bouncing = ctl.bouncing;
        ctl.bouncing = false;
        ctl.weak_ground = contact.riding.and_then(|e| han.get(e).ok()).is_some_and(|(_, _, _, h)| h.weak);
        // The laughing band's boing: dropping onto Han's head (where he'd boost) springs Nat
        // off it at the full boost, no jump needed (fired up, a jump off him is the throw).
        // Once: coming back down from a bounce, it's the plain bounce.
        let springy = contact.riding.and_then(|e| han.get(e).ok()).map(|(_, _, _, h)| *h).filter(|h| h.boost && !h.weak);
        if let Some(h) = springy
            && groove.bouncy()
            && !groove.fired_up()
            && !was_bouncing
            && !contact.was_on_ground
            && contact.fall_speed > BOUNCE_MIN_SPEED
        {
            body.vel.y = BOOST_SPEED;
            if h.kick != 0.0 {
                body.launch = h.kick;
            }
            ctl.bouncing = true;
            boosted.write(HanBoosted { pos: pos.0, weak: false, throw: false, boing: true });
            body.on_ground = false;
            body.riding = None;
            return;
        }
        // The laughing band: spring back up a little (lower each time, until it dies out).
        // Grease doesn't bounce (unless you've got grip): it would be a jump off grease. Nor
        // does a band zone's Han: a bounce plus the weak boost would be more than a jump.
        let slick = on_grease && !groove.grip();
        if groove.bouncy()
            && !groove.grip()
            && !slick
            && !ctl.weak_ground
            && !contact.was_on_ground
            && contact.fall_speed > BOUNCE_MIN_SPEED
        {
            body.vel.y = (contact.fall_speed * BOUNCE_RESTITUTION).min(BOUNCE_SPEED);
            ctl.bouncing = true;
            ground = false;
            body.riding = None;
        }
    }
    body.on_ground = ground;
}

