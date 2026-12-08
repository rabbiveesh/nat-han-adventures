//! The body step: gravity, riding carriers (moving platforms, someone's head), tile AABB
//! collision X then Y against a [`Grid`] (solid tiles, one-way tiles from above), and the gadget
//! tiles (trampolines, belts, fans, bumpers, cushions, bricks). Coordinates are world space,
//! y up, in px; tiles are [`TILE`] px squares, grid row 0 at the top. A game wraps
//! [`step_body`] in its own controller (input, jumps, landing effects).

use bevy::prelude::*;

use crate::grid::Grid;
use crate::tile::*;

const EPS: f32 = 0.01;
/// Slack when deciding whether feet were above a one-way surface last step.
const ONE_WAY_SLACK: f32 = 0.5;

/// A physics box: velocity (px/s, y up), half extents, contact state.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component)]
pub struct Body {
    pub vel: Vec2,
    pub half: Vec2,
    pub on_ground: bool,
    /// The moving platform stood on, if any.
    pub riding: Option<Entity>,
    /// Horizontal speed (px/s) kept from the moving platform jumped or stepped off, on top of
    /// `vel.x` until landing or a wall (see "Platform carry" above).
    pub launch: f32,
    /// Caught in a wall cushion: the way it will sling the body (+1 right, -1 left; 0 not
    /// caught). Held still in it until `hold` runs out (in the waltz, until ONE) or `fire`.
    pub pad: f32,
    /// How long the cushion still holds (s).
    pub hold: f32,
    /// The aim held as the cushion fires (the controller's: -1 left, +1 right, 0 none).
    pub aim: f32,
    /// Fire the cushion now (a jump while caught).
    pub fire: bool,
}

/// Is any grease under the feet of a box centered at `pos` (half extents `half`)?
pub fn grease_underfoot(level: &impl Grid, pos: Vec2, half: Vec2) -> bool {
    let j = idx(pos.y - half.y - 0.5);
    let (xs, _) = cells(pos - half, pos + half);
    xs.into_iter().any(|i| tile_at(level, i, j) == Tile::Grease)
}

/// Grid row of the tile whose world-space vertical index (0 = bottom row of the level) is `j`.
fn row_of(level: &impl Grid, j: i32) -> i32 {
    level.height() as i32 - 1 - j
}

fn idx(v: f32) -> i32 {
    (v / TILE).floor() as i32
}

/// Inclusive tile index ranges covered by the box [min, max] (touching edges don't count).
pub fn cells(min: Vec2, max: Vec2) -> (std::ops::RangeInclusive<i32>, std::ops::RangeInclusive<i32>) {
    (idx(min.x + EPS)..=idx(max.x - EPS), idx(min.y + EPS)..=idx(max.y - EPS))
}

/// Tile at world-space tile indices (column, vertical index from the bottom).
pub fn tile_at(level: &impl Grid, i: i32, j: i32) -> Tile {
    level.tile(i, row_of(level, j))
}

/// Something a body can stand on from above and be carried by: a moving platform, a stain
/// raft, Han's head. Solid on top only (like `=`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Carrier {
    pub id: Entity,
    /// Center x and half width of the top surface.
    pub x: f32,
    pub half_w: f32,
    /// Height of the top surface now and at the start of the step.
    pub top: f32,
    pub prev_top: f32,
    /// How far it moved this step (riders move with it).
    pub carry: Vec2,
    /// Leaving it keeps its horizontal speed ([`Contact::launch`]): moving platforms, not
    /// Han's head.
    pub launches: bool,
}

impl Carrier {
    /// A moving platform (or raft) at `pos` (its top tile row's center), `prev` a step ago.
    pub fn platform(id: Entity, pos: Vec2, prev: Vec2, width: usize) -> Self {
        Carrier {
            id,
            x: pos.x,
            half_w: width as f32 * TILE / 2.0,
            top: pos.y + TILE / 2.0,
            prev_top: prev.y + TILE / 2.0,
            carry: pos - prev,
            launches: true,
        }
    }
}

/// Gravity for [`step_body`]: acceleration (px/s², downward) and terminal fall speed, and how
/// the band bends the gadget tiles.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fall {
    pub gravity: f32,
    pub max_fall: f32,
    pub tiles: TileMood,
}

/// How the band bends the gadget tiles, for every body (one band): fired up, belts and wall
/// fans run [`FIRED_UP_TILES`] faster; Giant Steps, every fan blows [`GIANT_FAN_REACH`] tiles
/// far and a ceiling cushion bats you down [`GIANT_CUSHION_BAT`] as fast; the waltz, a trampoline catches you and springs you on the next ONE
/// ([`WALTZ_SPRING_BOOST`] faster), and a cushion or a bumper hit on ONE flings you that much
/// faster too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileMood {
    /// Belt speed multiplier.
    pub belt: f32,
    /// Wall fans' gust multiplier.
    pub gust: f32,
    /// How far (empty tiles) fans blow.
    pub reach: i32,
    /// Trampolines hold whoever lands on them until ONE (the waltz).
    pub catch: bool,
    /// Spring multiplier now: [`WALTZ_SPRING_BOOST`] on ONE in the waltz, else 1.
    pub spring: f32,
    /// A ceiling cushion's bat down: [`GIANT_CUSHION_BAT`] in Giant Steps, else 1.
    pub bat: f32,
}

impl Default for TileMood {
    fn default() -> Self {
        TileMood { belt: 1.0, gust: 1.0, reach: FAN_REACH, catch: false, spring: 1.0, bat: 1.0 }
    }
}

/// What [`step_body`] found.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Contact {
    /// Standing on something after the step.
    pub ground: bool,
    /// The carrier stood on, if any.
    pub riding: Option<Entity>,
    /// `body.on_ground` before the step.
    pub was_on_ground: bool,
    /// Downward speed before the step (px/s), for landing effects.
    pub fall_speed: f32,
    /// Ran into a wall (or a blocker) this step.
    pub blocked_x: bool,
    /// Left a moving platform into the air this step: its horizontal speed (px/s), for the
    /// caller to keep as [`Body::launch`] (Nat does, Han doesn't).
    pub launch: Option<f32>,
    /// Landed on a trampoline and sprang off it ([`SPRING_SPEED`]), or a cushion laid on a
    /// wall slung it away (out of its catch), or one on a ceiling sprang it back down.
    pub sprung: bool,
    /// Bricks (grid col, row) rising into them smashed this step: the caller breaks them
    /// (the body is already inside them).
    pub bricks: [Option<(i32, i32)>; 4],
    /// Ran or flew into a bumper's face and got batted back ([`BUMPER_SPEED`]).
    pub bumped: bool,
    /// Ran or flew into a wall cushion's face and sank into it ([`Body::pad`]).
    pub caught: bool,
}

impl Contact {
    pub fn smashed(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.bricks.iter().flatten().copied()
    }
}

/// Did a landing on the floor tiles `landed` (grid columns and their tiles, the box center's
/// column `center`) spring off a trampoline? Off the one under the middle of the box, or,
/// with nothing under the middle, if every tile underfoot is one. (`level::validate` lands
/// the same way.)
pub fn springs(landed: impl Iterator<Item = (i32, Tile)>, center: i32) -> bool {
    let (mut mid, mut any, mut other) = (None, false, false);
    for (c, t) in landed {
        if c == center {
            mid = Some(t == Tile::Trampoline);
        }
        any |= t == Tile::Trampoline;
        other |= t != Tile::Trampoline;
    }
    mid.unwrap_or(any && !other)
}

/// The conveyor belt's speed (px/s) under a body standing at `pos`: the tile under the middle
/// of its feet, else either corner's. 0 off a belt.
pub fn belt_underfoot(level: &impl Grid, pos: Vec2, half: Vec2) -> f32 {
    let feet = pos.y - half.y - 1.0;
    [pos.x, pos.x - half.x + 0.5, pos.x + half.x - 0.5]
        .into_iter()
        .map(|x| tile_at(level, idx(x), idx(feet)).belt())
        .find(|&b| b != 0.0)
        .unwrap_or(0.0)
}

/// One fixed step of the shared body physics (Nat and Han): gravity, being carried by the
/// carrier stood on, then tile AABB collision X then Y (solid tiles, one-way tiles from above),
/// then the carriers (one-way, from above). `blockers` are extra boxes (min, max) that stop
/// horizontal motion into them (a body already overlapping one isn't pushed); `solids` (the
/// crushers' blocks) stop it too, and a head rising into their underside. Sets
/// `body.on_ground`/`riding` and zeroes the vertical speed on landing; landing effects (events,
/// toot refresh, bounces) are the caller's. [`Body::launch`] moves the body too, and is
/// dropped on landing or against a wall.
///
/// Rising into a brick smashes through it (`Contact::bricks`: the caller breaks them); landing
/// on a trampoline ([`springs`]) springs the body up at [`SPRING_SPEED`] (`Contact::sprung`).
/// A conveyor belt underfoot carries the body (and leaving it keeps its speed: `Contact::launch`),
/// a fan's updraft ([`Grid::updraft`]) lifts it, and a bumper's face bats it back
/// (`Contact::bumped`, as a [`Body::launch`]).
#[allow(clippy::too_many_arguments)]
pub fn step_body(
    level: &impl Grid,
    pos: &mut Vec2,
    body: &mut Body,
    fall: Fall,
    carriers: &[Carrier],
    blockers: &[(Vec2, Vec2)],
    solids: &[(Vec2, Vec2)],
    dt: f32,
) -> Contact {
    let mood = fall.tiles;
    // Inside the walls already (see the push out at the end): out first.
    if let Some(out) = unstick(level, *pos, body.half) {
        *pos = out;
    }
    // --- Caught in a wall cushion: held still, then slung (aimed by what's held as it fires).
    let mut slung = false;
    if body.pad != 0.0 {
        body.hold -= dt;
        let ready = if mood.catch { mood.spring > 1.0 } else { body.hold <= 0.0 };
        if !ready && !body.fire {
            body.vel = Vec2::ZERO;
            body.launch = 0.0;
            body.on_ground = false;
            body.riding = None;
            return Contact { fall_speed: 0.0, ..Contact::default() };
        }
        let (away, up) = cushion_shot(body.aim * body.pad);
        body.launch = body.pad * away * mood.spring;
        body.vel = Vec2::new(0.0, up * mood.spring);
        body.pad = 0.0;
        body.hold = 0.0;
        body.fire = false;
        slung = true;
    }
    // --- Gravity (and a fan's updraft against it, or a ceiling fan's downdraft with it).
    body.vel.y = (body.vel.y - fall.gravity * dt).max(-fall.max_fall);
    let wind = level.wind_within(idx(pos.x), row_of(level, idx(pos.y)), mood.reach);
    if wind.1 > 0 && body.vel.y < FAN_RISE {
        body.vel.y = (body.vel.y + FAN_LIFT * dt).min(FAN_RISE);
    }
    if wind.1 < 0 && body.vel.y > -FAN_RISE {
        body.vel.y = (body.vel.y - FAN_LIFT * dt).max(-FAN_RISE);
    }
    // A wall fan's gust pushes along (like a belt, in the air too).
    let gust = wind.0 as f32 * WIND_SPEED * mood.gust;

    // --- Carried by what we stood on.
    let carrier = body.riding.and_then(|e| carriers.iter().find(|c| c.id == e));
    let carry = carrier.map_or(Vec2::ZERO, |c| c.carry);

    let half = body.half;
    let was_on_ground = body.on_ground;
    // A conveyor belt underfoot (just jumped off it too: its speed comes along).
    let belt = if body.riding.is_none() && (body.vel.y >= 0.0 || was_on_ground) { belt_underfoot(level, *pos, half) * mood.belt } else { 0.0 };
    let fall_speed = -body.vel.y;
    let mut blocked_x = false;

    // --- X.
    let dx = (body.vel.x + body.launch + belt + gust) * dt + carry.x;
    let x_before = pos.x;
    pos.x += dx;
    let mut bumped = 0.0;
    let mut flung = 0.0;
    if dx != 0.0 {
        let (xs, ys) = cells(*pos - half, *pos + half);
        for j in ys {
            for i in xs.clone() {
                let tile = tile_at(level, i, j);
                if !tile.is_solid() {
                    continue;
                }
                // A bumper's face, run into: batted back.
                if tile.bumper() == -dx.signum() {
                    bumped = tile.bumper();
                }
                // A wall cushion's face: caught in it.
                if tile.fling() == -dx.signum() {
                    flung = tile.fling();
                }
                if dx > 0.0 {
                    pos.x = pos.x.min(i as f32 * TILE - half.x);
                } else {
                    pos.x = pos.x.max((i + 1) as f32 * TILE + half.x);
                }
                body.vel.x = 0.0;
                body.launch = 0.0;
                blocked_x = true;
            }
        }
        for &(min, max) in blockers.iter().chain(solids) {
            let overlaps = |x: f32| x + half.x > min.x && x - half.x < max.x;
            let y_overlaps = pos.y + half.y > min.y + EPS && pos.y - half.y < max.y - EPS;
            if !y_overlaps || overlaps(x_before) || !overlaps(pos.x) {
                continue;
            }
            pos.x = if dx > 0.0 { min.x - half.x } else { max.x + half.x };
            body.vel.x = 0.0;
            body.launch = 0.0;
            blocked_x = true;
        }
    }
    if bumped != 0.0 {
        body.launch = bumped * BUMPER_SPEED * mood.spring;
        body.vel.y = body.vel.y.max(BUMPER_LIFT * mood.spring);
        body.on_ground = false;
    }
    if flung != 0.0 && !slung {
        body.pad = flung;
        body.hold = CUSHION_HOLD;
        body.aim = 0.0;
        body.fire = false;
        body.vel = Vec2::ZERO;
        body.launch = 0.0;
        body.on_ground = false;
        body.riding = None;
        return Contact { was_on_ground, fall_speed, blocked_x, caught: true, ..Contact::default() };
    }
    // A ceiling cushion bumped into: back down.
    let mut bonked = false;

    // --- Y.
    let bottom_before = pos.y - half.y + carry.y;
    let dy = body.vel.y * dt + carry.y;
    pos.y += dy;
    let mut ground = false;
    let mut riding = None;
    let mut bricks = [None; 4];
    let mut landed: [Option<(i32, Tile)>; 4] = [None; 4];
    if dy != 0.0 {
        let (xs, ys) = cells(*pos - half, *pos + half);
        for j in ys {
            for i in xs.clone() {
                let tile = tile_at(level, i, j);
                let top = (j + 1) as f32 * TILE;
                match tile {
                    t if t.is_solid() && dy < 0.0 => {
                        pos.y = pos.y.max(top + half.y);
                        ground = true;
                        if let Some(slot) = landed.iter_mut().find(|s| s.is_none()) {
                            *slot = Some((i, t));
                        }
                    }
                    Tile::Brick => {
                        // Smashed through from below: the caller breaks it.
                        if let Some(slot) = bricks.iter_mut().find(|s| s.is_none()) {
                            *slot = Some((i, row_of(level, j)));
                        }
                    }
                    t if t.is_solid() => {
                        pos.y = pos.y.min(j as f32 * TILE - half.y);
                        body.vel.y = body.vel.y.min(0.0);
                        bonked |= t == Tile::CushionDown;
                    }
                    t if t.is_one_way()
                        && body.vel.y <= 0.0
                        && bottom_before - carry.y >= top - ONE_WAY_SLACK
                        && pos.y - half.y < top =>
                    {
                        pos.y = top + half.y;
                        ground = true;
                        if let Some(slot) = landed.iter_mut().find(|s| s.is_none()) {
                            *slot = Some((i, t));
                        }
                    }
                    _ => {}
                }
            }
        }
        // A head rising into a solid box's underside.
        if dy > 0.0 {
            let head_before = pos.y - dy + half.y;
            for &(min, max) in solids {
                let x_overlaps = pos.x + half.x > min.x + EPS && pos.x - half.x < max.x - EPS;
                if x_overlaps && head_before <= min.y + ONE_WAY_SLACK && pos.y + half.y > min.y {
                    pos.y = min.y - half.y;
                    body.vel.y = body.vel.y.min(0.0);
                }
            }
        }
    }
    if bonked {
        body.vel.y = -SPRING_SPEED * mood.spring * mood.bat;
    }
    // A trampoline underfoot: up we go (in the waltz, it holds you till ONE).
    let sprung = ground && springs(landed.iter().flatten().copied(), idx(pos.x)) && (!mood.catch || mood.spring > 1.0);
    if sprung {
        body.vel.y = SPRING_SPEED * mood.spring;
        body.launch = 0.0;
        body.on_ground = false;
        body.riding = None;
        return Contact { was_on_ground, fall_speed, blocked_x, sprung, bricks, ..Contact::default() };
    }
    // Carriers (one-way).
    if body.vel.y <= 0.0 {
        for c in carriers {
            if pos.x + half.x <= c.x - c.half_w + EPS || pos.x - half.x >= c.x + c.half_w - EPS {
                continue;
            }
            let feet = pos.y - half.y;
            let before = if body.riding == Some(c.id) { bottom_before } else { bottom_before - carry.y };
            if before >= c.top.min(c.prev_top) - ONE_WAY_SLACK && feet <= c.top + EPS {
                // Never into a wall: a rider mostly off the edge, its head under a ledge the
                // platform carries it past, is shoved onto the platform (or, if that's no
                // room either, scraped off it).
                let Some(x) = onto(level, solids, Vec2::new(pos.x, c.top + half.y), half, c) else { continue };
                *pos = Vec2::new(x, c.top + half.y);
                ground = true;
                riding = Some(c.id);
            }
        }
    }
    // However it got there (an edge case above, a teleport, a tile that changed under it), a
    // body never stays inside the walls: it's pushed out the shortest way.
    if let Some(out) = unstick(level, *pos, half) {
        if out.y > pos.y + EPS {
            // Pushed up out of a floor: standing on it.
            ground = true;
            riding = None;
        }
        if out.x != pos.x {
            body.vel.x = 0.0;
            body.launch = 0.0;
        }
        if out.y < pos.y - EPS {
            body.vel.y = body.vel.y.min(0.0);
        }
        *pos = out;
    }
    if ground {
        body.vel.y = 0.0;
        body.launch = 0.0;
    }
    // (Slung by a cushion: its launch, not the belt's or the platform's.)
    let launch = (!ground && !blocked_x && !slung)
        .then_some(carrier)
        .flatten()
        .filter(|c| c.launches)
        .map(|c| c.carry.x / dt)
        .or((!ground && !blocked_x && !slung && belt != 0.0).then_some(belt));
    body.on_ground = ground;
    body.riding = riding;
    Contact {
        ground,
        riding,
        was_on_ground,
        fall_speed,
        blocked_x,
        launch,
        sprung: slung || bonked,
        bricks,
        bumped: bumped != 0.0,
        caught: false,
    }
}

/// A wall for [`in_wall`]: solid, and not a brick (a head rising into a brick is inside it
/// for the step that smashes it).
fn wall(t: Tile) -> bool {
    t.is_solid() && t != Tile::Brick
}

/// Does a box (center `pos`, half extents `half`) overlap a wall tile?
pub fn in_wall(level: &impl Grid, pos: Vec2, half: Vec2) -> bool {
    let (xs, ys) = cells(pos - half, pos + half);
    ys.into_iter().any(|j| xs.clone().any(|i| wall(tile_at(level, i, j))))
}

/// Where a rider of `c` standing at `at` goes: `at.x` if that's clear of the walls (and of
/// `solids`), else nudged sideways just clear of the tiles it overlaps, as long as it's still
/// on the carrier; `None` if there's no room on it.
fn onto(level: &impl Grid, solids: &[(Vec2, Vec2)], at: Vec2, half: Vec2, c: &Carrier) -> Option<f32> {
    let clear = |x: f32| {
        let p = Vec2::new(x, at.y);
        let on = x + half.x > c.x - c.half_w + EPS && x - half.x < c.x + c.half_w - EPS;
        let boxed = solids.iter().any(|&(min, max)| {
            p.x + half.x > min.x + EPS && p.x - half.x < max.x - EPS && p.y + half.y > min.y + EPS && p.y - half.y < max.y - EPS
        });
        on && !boxed && !in_wall(level, p, half)
    };
    if clear(at.x) {
        return Some(at.x);
    }
    let (xs, ys) = cells(at - half, at + half);
    let walls: Vec<i32> = xs.filter(|&i| ys.clone().any(|j| wall(tile_at(level, i, j)))).collect();
    // Clear of every wall column left of the middle, or right of it.
    let right = walls.iter().filter(|&&i| (i as f32 + 0.5) * TILE < at.x).map(|&i| (i + 1) as f32 * TILE + half.x).fold(f32::MIN, f32::max);
    let left = walls.iter().filter(|&&i| (i as f32 + 0.5) * TILE >= at.x).map(|&i| i as f32 * TILE - half.x).fold(f32::MAX, f32::min);
    [right, left].into_iter().filter(|x| x.abs() < f32::MAX / 2.0).filter(|&x| clear(x)).min_by(|a, b| (a - at.x).abs().total_cmp(&(b - at.x).abs()))
}

/// A box (center `pos`, half extents `half`) inside the walls: the nearest place it's clear of
/// them (pushed out of the tiles it overlaps, one way or two, at most [`UNSTICK_REACH`]
/// tiles), or `None` if it's clear already (or buried too deep to tell which way is out).
pub fn unstick(level: &impl Grid, pos: Vec2, half: Vec2) -> Option<Vec2> {
    if !in_wall(level, pos, half) {
        return None;
    }
    // Candidate x and y: where the box is, or flush against a tile edge near it.
    let near = |c: f32, h: f32| {
        let base = idx(c);
        let mut v = vec![c];
        for k in -UNSTICK_REACH..=UNSTICK_REACH + 1 {
            let edge = (base + k) as f32 * TILE;
            v.push(edge - h);
            v.push(edge + h);
        }
        v
    };
    let mut best: Option<(f32, Vec2)> = None;
    for &x in &near(pos.x, half.x) {
        for &y in &near(pos.y, half.y) {
            let p = Vec2::new(x, y);
            let d = p.distance_squared(pos);
            if best.is_some_and(|(b, _)| b <= d) || d > (UNSTICK_REACH as f32 * TILE).powi(2) {
                continue;
            }
            if !in_wall(level, p, half) {
                best = Some((d, p));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// How far (tiles) [`unstick`] looks for a way out of the walls.
const UNSTICK_REACH: i32 = 3;

pub fn move_towards(v: f32, target: f32, max_delta: f32) -> f32 {
    if (target - v).abs() <= max_delta { target } else { v + (target - v).signum() * max_delta }
}
