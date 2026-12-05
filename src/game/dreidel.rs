//! **THE DREIDEL LEVEL** (Chanukah): Nat in the rugged mountains of the Maccabees, a little
//! dreidel for a buddy instead of Han. The mountain is honeycombed with caves; in the caves
//! are Torah scrolls, hidden from the Yevanim (Greek soldiers) who patrol the paths and the
//! caves. Gather ten and the menorah on the summit can be lit (the goal: locked till then).
//! The coins are little dreidels.
//!
//! - **Yevanim** ([`Yavan`]) march back and forth along their floor, turning at walls and
//!   ledges. Touching one splats Nat ([`DeathCause::Yavan`](crate::events::DeathCause)),
//!   unless it's watching the dreidel.
//! - **The dreidel** ([`Buddy`]) trails Nat. When a Yavan comes near, it hops in front of him
//!   and spins: the Yavan stops and stares (harmless) while it spins and a moment after, then
//!   it topples over, shows the letter it landed on, and needs a breather before it can spin
//!   again. One Yavan at a time: two together and Nat has to jump the other.
//! - **One cave is the wrong one** (`wrongcave@`): Rabbi Shimon bar Yochai and his son learning
//!   under their carob tree. The band switches to *Bar Yochai* and the screen says WRONG CAVE
//!   (wrong century too) until Nat leaves.
//!
//! The level file is an ordinary level (`levels/chanukah/dreidel.txt`, `world: 6`, the
//! mountains, and `solo: nat`) plus this module's own marks, taken out before
//! [`Level::parse`] sees it ([`load`]):
//! - grid `t`: a Torah scroll; grid `Y`: a Yavan (standing on the floor below the cell);
//! - `scrolls: N`: how many light the menorah (default [`SCROLLS_NEEDED`]);
//! - `cave@c0,r0 c1,r1`: a cave's inside (a dark rock wall behind it; the caves' count);
//! - `wrongcave@c0,r0 c1,r1`: the wrong cave (also a cave);
//! - `rashbi@col,row`: where Rabbi Shimon sits (his son beside him, the carob tree behind).
//!
//! Ways in: CHANUKAH on the title, `NATHAN_DREIDEL=1 cargo run`, `?dreidel=1` on the web.

use bevy::prelude::*;

use super::physics::{Body, Dead, Finished};
use super::{AssistMode, GameSet, GeneratedLevel, LevelEntity, Player, Pos, PrevPos};
use crate::events::PlaySfx;
use crate::audio::Sfx;
use crate::level::{Level, TILE, Tile};
use crate::state::AppState;

/// Torah scrolls it takes to light the menorah, unless the level says (`scrolls:`).
pub const SCROLLS_NEEDED: u32 = 10;
/// A Yavan's march (px/s).
pub const YAVAN_SPEED: f32 = 34.0;
/// A Yavan's box (px): a little narrower than his sprite, as tall as his helmet's top.
pub const YAVAN_SIZE: Vec2 = Vec2::new(10.0, 20.0);
/// The dreidel spots a Yavan this close to Nat (px, centre to centre)...
pub const SPOT_RANGE: f32 = 7.0 * TILE;
/// ...and no more than this far above or below him.
pub const SPOT_RANGE_Y: f32 = 3.0 * TILE;
/// How long a spin holds a Yavan's eye (s).
pub const SPIN_TIME: f32 = 4.0;
/// He keeps staring this long after the dreidel falls (s): Nat's moment to slip by.
pub const STARE_AFTER: f32 = 0.8;
/// The dreidel's breather after a spin (s): toppled, showing its letter.
pub const TIRED_TIME: f32 = 2.5;
/// The hop from Nat's side to its spot in front of a Yavan (s).
pub const HOP_TIME: f32 = 0.45;
/// Scroll pickup box (px, square).
pub const SCROLL_BOX: f32 = 12.0;

/// The level's own marks ([`load`]).
#[derive(Debug, Clone, Default, PartialEq, Reflect)]
pub struct DreidelMap {
    /// Torah scrolls (col, row).
    pub scrolls: Vec<(usize, usize)>,
    /// Yevanim (col, row: the cell they stand in).
    pub yevanim: Vec<(usize, usize)>,
    /// Caves (inclusive cell rectangles `c0, r0, c1, r1`), the wrong one among them.
    pub caves: Vec<[usize; 4]>,
    /// The wrong cave.
    pub wrong_cave: Option<[usize; 4]>,
    /// Where Rabbi Shimon sits.
    pub rashbi: Option<(usize, usize)>,
    /// Scrolls that light the menorah.
    pub needed: u32,
}

impl DreidelMap {
    /// Is cell (col, row) inside `rect`?
    pub fn inside(rect: [usize; 4], col: i32, row: i32) -> bool {
        let [c0, r0, c1, r1] = rect.map(|v| v as i32);
        (c0..=c1).contains(&col) && (r0..=r1).contains(&row)
    }

    /// The cave (index into [`DreidelMap::caves`]) holding cell (col, row), if any.
    pub fn cave_at(&self, col: i32, row: i32) -> Option<usize> {
        self.caves.iter().position(|&r| Self::inside(r, col, row))
    }

    /// Is cell (col, row) in the wrong cave?
    pub fn in_wrong_cave(&self, col: i32, row: i32) -> bool {
        self.wrong_cave.is_some_and(|r| Self::inside(r, col, row))
    }
}

/// The dreidel level's source.
pub static SOURCE: &str = include_str!("../../levels/chanukah/dreidel.txt");

fn rect(s: &str) -> Result<[usize; 4], String> {
    let cell = |p: &str| -> Result<(usize, usize), String> {
        let (c, r) = p.trim().split_once(',').ok_or_else(|| format!("bad cell `{p}`"))?;
        Ok((c.trim().parse().map_err(|_| format!("bad cell `{p}`"))?, r.trim().parse().map_err(|_| format!("bad cell `{p}`"))?))
    };
    let (a, b) = s.trim().split_once(' ').ok_or_else(|| format!("bad rectangle `{s}` (want `c0,r0 c1,r1`)"))?;
    let ((c0, r0), (c1, r1)) = (cell(a)?, cell(b)?);
    Ok([c0.min(c1), r0.min(r1), c0.max(c1), r0.max(r1)])
}

/// Parse a dreidel level: its own marks come out (header lines and the `t` / `Y` cells, left
/// empty), the rest is an ordinary level for [`Level::parse`].
pub fn parse(src: &str) -> Result<(Level, DreidelMap), String> {
    let (head, grid) = src.split_once("\n---\n").ok_or("no `---` line")?;
    let mut map = DreidelMap { needed: SCROLLS_NEEDED, ..default() };
    let mut kept = Vec::new();
    for line in head.lines() {
        let l = line.trim();
        if let Some(v) = l.strip_prefix("scrolls:") {
            map.needed = v.trim().parse().map_err(|_| format!("bad `scrolls:` `{v}`"))?;
        } else if let Some(v) = l.strip_prefix("wrongcave@") {
            let r = rect(v.trim_end_matches(':'))?;
            map.wrong_cave = Some(r);
            map.caves.push(r);
        } else if let Some(v) = l.strip_prefix("cave@") {
            map.caves.push(rect(v.trim_end_matches(':'))?);
        } else if let Some(v) = l.strip_prefix("rashbi@") {
            let (c, r) = v.trim_end_matches(':').split_once(',').ok_or("bad `rashbi@`")?;
            map.rashbi = Some((c.trim().parse().map_err(|_| "bad `rashbi@`")?, r.trim().parse().map_err(|_| "bad `rashbi@`")?));
        } else {
            kept.push(line);
        }
    }
    let mut rows = Vec::new();
    for (row, line) in grid.lines().enumerate() {
        let mut out = String::with_capacity(line.len());
        for (col, c) in line.chars().enumerate() {
            match c {
                't' => map.scrolls.push((col, row)),
                'Y' => map.yevanim.push((col, row)),
                _ => {
                    out.push(c);
                    continue;
                }
            }
            out.push('.');
        }
        rows.push(out);
    }
    let level = Level::parse(&format!("{}\n---\n{}\n", kept.join("\n"), rows.join("\n")))?;
    if map.scrolls.len() < map.needed as usize {
        return Err(format!("{} scrolls, {} needed", map.scrolls.len(), map.needed));
    }
    if let Some(r) = map.wrong_cave
        && map.rashbi.is_none_or(|(c, row)| !DreidelMap::inside(r, c as i32, row as i32))
    {
        return Err("the wrong cave needs `rashbi@` inside it".into());
    }
    Ok((level, map))
}

/// The dreidel level, parsed.
pub fn load() -> (Level, DreidelMap) {
    parse(SOURCE).unwrap_or_else(|e| panic!("the dreidel level: {e}"))
}

/// The dreidel level is on. Its run's own score: the scrolls.
#[derive(Resource, Debug, Clone, Default, Reflect)]
#[reflect(Resource)]
pub struct DreidelRun {
    pub map: DreidelMap,
    /// Torah scrolls gathered.
    pub scrolls: u32,
    /// Nat's in a cave now (the backdrop goes dark; the band can tell).
    pub in_cave: bool,
    /// Nat's in the wrong cave now: the band plays Bar Yochai, the screen says WRONG CAVE.
    pub wrong_cave: bool,
    /// Times he's walked into it (a sense of humour has to keep count).
    pub wrong_caves: u32,
}

impl DreidelRun {
    pub fn new(map: DreidelMap) -> Self {
        Self { map, ..default() }
    }

    /// The menorah can be lit.
    pub fn unlocked(&self) -> bool {
        self.scrolls >= self.map.needed
    }
}

/// A Torah scroll to gather (the entity sits at its cell's centre).
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct TorahScroll;

/// A Greek soldier on patrol. `Pos` is his box's centre.
#[derive(Component, Debug, Clone, Copy, Reflect)]
#[reflect(Component)]
pub struct Yavan {
    /// Marching right (+1) or left (-1).
    pub dir: f32,
    /// Staring at the dreidel for this much longer (s): harmless while > 0.
    pub stare: f32,
}

impl Yavan {
    /// Watching the dreidel (harmless).
    pub fn distracted(&self) -> bool {
        self.stare > 0.0
    }
}

/// What the dreidel's doing.
#[derive(Debug, Clone, Copy, PartialEq, Reflect, Default)]
pub enum BuddyState {
    /// Trailing Nat.
    #[default]
    Follow,
    /// Hopping from `from` to `to` (in front of `target`), `t` s in.
    Hop { from: Vec2, to: Vec2, target: Entity, t: f32 },
    /// Spinning in front of `target`, `left` s to go.
    Spin { target: Entity, left: f32 },
    /// Toppled, showing a letter (0 nun, 1 gimel, 2 hei, 3 shin), `left` s of breather.
    Tired { letter: u8, left: f32 },
}

/// Nat's buddy: a little dreidel. `Pos` is its centre.
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct Buddy {
    pub state: BuddyState,
    /// Spins so far (picks the letters).
    pub spins: u32,
}

/// Rabbi Shimon bar Yochai, learning in his cave (the entity sits at his cell's floor).
#[derive(Component, Debug, Clone, Copy, Default, Reflect)]
#[reflect(Component)]
pub struct Rashbi;

/// A scroll was gathered (`count` so far).
#[derive(Message, Debug, Clone, Copy)]
pub struct ScrollCollected {
    pub pos: Vec2,
    pub count: u32,
}

/// Nat walked into the wrong cave.
#[derive(Message, Debug, Clone, Copy)]
pub struct WrongCave;

/// The dreidel started spinning in front of a Yavan at `pos`.
#[derive(Message, Debug, Clone, Copy)]
pub struct DreidelSpun {
    pub pos: Vec2,
}

/// Start the dreidel level: its resources, then [`AppState::Playing`].
pub fn start(commands: &mut Commands) {
    let (level, map) = load();
    commands.insert_resource(DreidelRun::new(map));
    commands.insert_resource(GeneratedLevel(level));
    commands.insert_resource(AssistMode::Manual);
    commands.queue(|w: &mut World| w.resource_mut::<NextState<AppState>>().set(AppState::Playing));
}

pub(super) fn plugin(app: &mut App) {
    app.register_type::<DreidelRun>()
        .register_type::<Yavan>()
        .register_type::<Buddy>()
        .register_type::<TorahScroll>()
        .add_message::<ScrollCollected>()
        .add_message::<WrongCave>()
        .add_message::<DreidelSpun>();
    for s in [AppState::Title, AppState::LevelSelect, AppState::FreePlaySetup] {
        app.add_systems(OnEnter(s), leave);
    }
    app.add_systems(Startup, dev_start)
        .add_systems(
            FixedUpdate,
            spawn_things
                .in_set(GameSet::Prepare)
                .run_if(resource_exists::<DreidelRun>.and_then(not(any_with_component::<Buddy>))),
        )
        .add_systems(FixedUpdate, march.in_set(GameSet::World).run_if(resource_exists::<DreidelRun>))
        .add_systems(
            FixedUpdate,
            (collect_scrolls, caves).chain().in_set(GameSet::Interact).run_if(resource_exists::<DreidelRun>),
        )
        .add_systems(FixedUpdate, dreidel.in_set(GameSet::Follow).run_if(resource_exists::<DreidelRun>));
}

/// Leaving the level: the story gets its levels and assists back.
fn leave(mut commands: Commands, run: Option<Res<DreidelRun>>, mut mode: ResMut<AssistMode>) {
    if run.is_some() {
        commands.remove_resource::<DreidelRun>();
        commands.remove_resource::<GeneratedLevel>();
        *mode = AssistMode::Story;
    }
}

/// Where a body `half` tall-and-wide stands in cell (col, row) (its centre).
fn stand(level: &Level, col: usize, row: usize, half: Vec2) -> Vec2 {
    let c = level.tile_center(col, row);
    Vec2::new(c.x, c.y - TILE / 2.0 + half.y)
}

/// A fresh load (or restart): the scrolls, the Yevanim, the dreidel and Rabbi Shimon. The
/// gathered scrolls go back to none.
fn spawn_things(
    mut commands: Commands,
    active: Option<Res<super::ActiveLevel>>,
    mut run: ResMut<DreidelRun>,
    player: Query<&Pos, With<Player>>,
) {
    let (Some(active), Ok(nat)) = (active, player.single()) else { return };
    let level = &active.level;
    run.scrolls = 0;
    run.in_cave = false;
    run.wrong_cave = false;
    for &(col, row) in &run.map.scrolls {
        commands.spawn((
            Name::new("TorahScroll"),
            LevelEntity,
            TorahScroll,
            Transform::from_translation(level.tile_center(col, row).extend(2.0)),
        ));
    }
    for (i, &(col, row)) in run.map.yevanim.iter().enumerate() {
        let p = stand(level, col, row, YAVAN_SIZE / 2.0);
        commands.spawn((
            Name::new("Yavan"),
            LevelEntity,
            Yavan { dir: if i % 2 == 0 { -1.0 } else { 1.0 }, stare: 0.0 },
            Pos(p),
            PrevPos(p),
            Transform::from_translation(p.extend(3.0)),
        ));
    }
    if let Some((col, row)) = run.map.rashbi {
        commands.spawn((
            Name::new("Rashbi"),
            LevelEntity,
            Rashbi,
            Transform::from_translation(super::cell_floor(level, col, row).extend(1.6)),
        ));
    }
    let at = nat.0 + Vec2::new(-14.0, 2.0);
    commands.spawn((Name::new("Dreidel"), LevelEntity, Buddy::default(), Pos(at), PrevPos(at), Transform::from_translation(at.extend(4.0))));
}

/// The Yevanim march, turning at walls and ledges, and stand staring while the dreidel spins.
fn march(time: Res<Time>, active: Res<super::ActiveLevel>, mut q: Query<(&mut Yavan, &mut Pos)>) {
    let dt = time.delta_secs();
    let level = &active.level;
    for (mut y, mut pos) in &mut q {
        if y.stare > 0.0 {
            y.stare = (y.stare - dt).max(0.0);
            continue;
        }
        let next = pos.0.x + y.dir * YAVAN_SPEED * dt;
        let front = next + y.dir * YAVAN_SIZE.x / 2.0;
        let (col, row) = level.cell_at(Vec2::new(front, pos.0.y));
        let wall = level.tile(col, row).is_solid() || level.tile(col, row - 1).is_solid();
        let foot = level.tile(col, row + 1);
        let ledge = !(foot.is_solid() || foot == Tile::OneWay);
        if wall || ledge {
            y.dir = -y.dir;
        } else {
            pos.0.x = next;
        }
    }
}

fn overlap(a: Vec2, ah: Vec2, b: Vec2, bh: Vec2) -> bool {
    (a.x - b.x).abs() < ah.x + bh.x && (a.y - b.y).abs() < ah.y + bh.y
}

type Alive = (With<Player>, Without<Dead>, Without<Finished>);

fn collect_scrolls(
    mut commands: Commands,
    player: Query<(&Pos, &Body), Alive>,
    scrolls: Query<(Entity, &Transform), With<TorahScroll>>,
    mut run: ResMut<DreidelRun>,
    mut collected: MessageWriter<ScrollCollected>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let Ok((pos, body)) = player.single() else { return };
    for (e, tf) in &scrolls {
        let c = tf.translation.truncate();
        if overlap(pos.0, body.half, c, Vec2::splat(SCROLL_BOX / 2.0)) {
            commands.entity(e).despawn();
            run.scrolls += 1;
            collected.write(ScrollCollected { pos: c, count: run.scrolls });
            sfx.write(PlaySfx(Sfx::Secret));
        }
    }
}

/// Which cave Nat's in, and the wrong one.
fn caves(
    active: Res<super::ActiveLevel>,
    player: Query<&Pos, With<Player>>,
    mut run: ResMut<DreidelRun>,
    mut wrong: MessageWriter<WrongCave>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let Ok(pos) = player.single() else { return };
    let (col, row) = active.level.cell_at(pos.0);
    let in_cave = run.map.cave_at(col, row).is_some();
    let in_wrong = run.map.in_wrong_cave(col, row);
    if run.in_cave != in_cave {
        run.in_cave = in_cave;
    }
    if run.wrong_cave != in_wrong {
        run.wrong_cave = in_wrong;
        if in_wrong {
            run.wrong_caves += 1;
            wrong.write(WrongCave);
            sfx.write(PlaySfx(Sfx::Crash));
        }
    }
}

/// The dreidel: follows Nat, and spins for the nearest Yavan coming his way.
#[allow(clippy::type_complexity)]
fn dreidel(
    time: Res<Time>,
    active: Res<super::ActiveLevel>,
    nat: Query<(&Pos, &super::PlayerControl, Has<Dead>), (With<Player>, Without<Buddy>, Without<Yavan>)>,
    mut buddy: Query<(&mut Buddy, &mut Pos), (Without<Player>, Without<Yavan>)>,
    mut yevanim: Query<(Entity, &mut Yavan, &Pos), (Without<Player>, Without<Buddy>)>,
    mut spun: MessageWriter<DreidelSpun>,
    mut sfx: MessageWriter<PlaySfx>,
) {
    let dt = time.delta_secs();
    let (Ok((nat, ctl, dead)), Ok((mut b, mut pos))) = (nat.single(), buddy.single_mut()) else { return };
    let level = &active.level;
    match b.state {
        BuddyState::Follow => {
            // Just behind Nat, a little up: it hovers along, bobbing.
            let want = nat.0 + Vec2::new(-ctl.facing * 16.0, 4.0);
            let k = 1.0 - (-8.0 * dt).exp();
            let d = (want - pos.0) * k;
            pos.0 += d;
            if dead {
                return;
            }
            // The nearest Yavan coming for Nat (not already staring), close enough.
            let near = yevanim
                .iter()
                .filter(|(_, y, p)| !y.distracted() && (p.0.x - nat.0.x).abs() <= SPOT_RANGE && (p.0.y - nat.0.y).abs() <= SPOT_RANGE_Y)
                .min_by(|a, b| a.2.0.distance(nat.0).total_cmp(&b.2.0.distance(nat.0)));
            if let Some((target, _, yp)) = near {
                // Its spot: a tile in front of him, on his floor (between him and Nat).
                let side = (nat.0.x - yp.0.x).signum();
                let side = if side == 0.0 { 1.0 } else { side };
                let mut to = Vec2::new(yp.0.x + side * TILE, yp.0.y - YAVAN_SIZE.y / 2.0 + 7.0);
                // Not into a wall: else right at his feet.
                let (c, r) = level.cell_at(to);
                if level.tile(c, r).is_solid() {
                    to.x = yp.0.x;
                }
                b.state = BuddyState::Hop { from: pos.0, to, target, t: 0.0 };
            }
        }
        BuddyState::Hop { from, to, target, t } => {
            let t = t + dt;
            let f = (t / HOP_TIME).min(1.0);
            pos.0 = from.lerp(to, f) + Vec2::Y * (f * (1.0 - f) * 4.0 * 20.0);
            // He's already turning to look.
            if let Ok((_, mut y, _)) = yevanim.get_mut(target) {
                y.stare = y.stare.max(SPIN_TIME + STARE_AFTER);
            }
            b.state = if f >= 1.0 {
                spun.write(DreidelSpun { pos: to });
                sfx.write(PlaySfx(Sfx::Boing));
                BuddyState::Spin { target, left: SPIN_TIME }
            } else {
                BuddyState::Hop { from, to, target, t }
            };
        }
        BuddyState::Spin { target, left } => {
            let left = left - dt;
            if let Ok((_, mut y, _)) = yevanim.get_mut(target) {
                y.stare = y.stare.max(left.max(0.0) + STARE_AFTER);
            }
            b.state = if left <= 0.0 {
                b.spins += 1;
                BuddyState::Tired { letter: (b.spins * 3 % 4) as u8, left: TIRED_TIME }
            } else {
                BuddyState::Spin { target, left }
            };
        }
        BuddyState::Tired { letter, left } => {
            let left = left - dt;
            // Toppled where it spun; then it hurries back to Nat.
            if left <= TIRED_TIME * 0.4 {
                let k = 1.0 - (-6.0 * dt).exp();
                let d = (nat.0 + Vec2::new(-ctl.facing * 16.0, 4.0) - pos.0) * k;
                pos.0 += d;
            }
            b.state = if left <= 0.0 { BuddyState::Follow } else { BuddyState::Tired { letter, left } };
        }
    }
}

/// `NATHAN_DREIDEL=1 cargo run`, or `?dreidel=1` on the web: straight into the dreidel level.
fn dev_start(mut commands: Commands) {
    if asked_for() {
        start(&mut commands);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn asked_for() -> bool {
    std::env::var("NATHAN_DREIDEL").is_ok_and(|v| !v.is_empty() && v != "0")
}

#[cfg(target_arch = "wasm32")]
fn asked_for() -> bool {
    web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|s| s.trim_start_matches('?').split('&').any(|kv| kv == "dreidel=1"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_level_parses_with_its_marks() {
        let (level, map) = load();
        assert!(level.solo, "the dreidel is Nat's only buddy");
        assert_eq!(level.world, 6, "the mountains");
        assert!(map.scrolls.len() as u32 >= map.needed, "enough scrolls to light the menorah");
        assert!(map.needed == SCROLLS_NEEDED);
        assert!(!map.yevanim.is_empty());
        assert!(map.caves.len() >= 6, "caves to go into");
        let wrong = map.wrong_cave.expect("one cave is the wrong one");
        let (c, r) = map.rashbi.expect("Rabbi Shimon's in it");
        assert!(DreidelMap::inside(wrong, c as i32, r as i32));
        // The marks are gone from the grid: scrolls and Yevanim stand in empty cells.
        for &(c, r) in map.scrolls.iter().chain(&map.yevanim) {
            assert_eq!(level.tile(c as i32, r as i32), Tile::Empty, "({c}, {r})");
        }
        // Every scroll is in a cave, and no scroll's in the wrong one.
        for &(c, r) in &map.scrolls {
            assert!(map.cave_at(c as i32, r as i32).is_some(), "scroll at ({c}, {r}) isn't in a cave");
            assert!(!map.in_wrong_cave(c as i32, r as i32), "a scroll in the wrong cave");
        }
    }

    #[test]
    fn marks_parse() {
        let src = "name: T\nworld: 6\nsolo: nat\nscrolls: 1\ncave@1,0 3,1\nwrongcave@4,0 5,1\nrashbi@5,1\n---\n.t...Y\nP...#.G\n#######\n";
        let (level, map) = parse(src).unwrap();
        assert_eq!(map.scrolls, vec![(1, 0)]);
        assert_eq!(map.yevanim, vec![(5, 0)]);
        assert_eq!(map.caves, vec![[1, 0, 3, 1], [4, 0, 5, 1]]);
        assert_eq!(map.wrong_cave, Some([4, 0, 5, 1]));
        assert_eq!(map.needed, 1);
        assert_eq!(level.width, 7);
        assert!(map.in_wrong_cave(5, 1) && !map.in_wrong_cave(3, 1));
        assert!(parse(&src.replace("scrolls: 1", "scrolls: 2")).is_err(), "too few scrolls");
        assert!(parse(&src.replace("rashbi@5,1", "rashbi@1,1")).is_err(), "Rabbi Shimon outside his cave");
    }
}
