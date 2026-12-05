//! The dreidel level (`game::dreidel`), headless: the level's caves, scrolls and menorah are
//! all within Nat's reach; the menorah stays dark till the scrolls are in; the Yevanim splat
//! Nat unless the dreidel's spinning for them; the wrong cave.

use std::time::Duration;

use bevy::{input::InputPlugin, prelude::*, state::app::StatesPlugin, time::TimeUpdateStrategy};
use leafwing_input_manager::prelude::*;
use nat_han_adventures::{
    events::{DeathCause, PlayerDied},
    game::dreidel::{self, Buddy, BuddyState, DreidelRun, TorahScroll, WrongCave, Yavan},
    game::{AssistMode, GeneratedLevel, Player, Pos, RestartLevel},
    level::{TILE, validate},
    state::AppState,
};

const DT: f64 = 1.0 / 60.0;
const RIGHT: KeyCode = KeyCode::ArrowRight;
const LEFT: KeyCode = KeyCode::ArrowLeft;

#[derive(Resource, Default)]
struct Seen {
    deaths: Vec<DeathCause>,
    wrong: u32,
}

fn game(src: &str) -> App {
    let (level, map) = dreidel::parse(src).expect("test level parses");
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(DT)))
        .add_plugins(nat_han_adventures::gameplay)
        .init_resource::<Seen>()
        .add_systems(Last, |mut s: ResMut<Seen>, mut d: MessageReader<PlayerDied>, mut w: MessageReader<WrongCave>| {
            s.deaths.extend(d.read().map(|m| m.cause));
            s.wrong += w.read().count() as u32;
        });
    app.finish();
    app.cleanup();
    app.update();
    app.insert_resource(DreidelRun::new(map));
    app.insert_resource(GeneratedLevel(level));
    app.insert_resource(AssistMode::Manual);
    app.world_mut().resource_mut::<NextState<AppState>>().set(AppState::Playing);
    for _ in 0..4 {
        app.update();
    }
    app
}

fn step(app: &mut App, secs: f32) {
    for _ in 0..(secs as f64 / DT).round() as usize {
        app.update();
    }
}

fn nat(app: &mut App) -> Vec2 {
    app.world_mut().query_filtered::<&Pos, With<Player>>().single(app.world()).unwrap().0
}

fn run(app: &App) -> &DreidelRun {
    app.world().resource::<DreidelRun>()
}

fn state(app: &App) -> AppState {
    *app.world().resource::<State<AppState>>().get()
}

/// Every scroll, the menorah and Rabbi Shimon's cave are in Nat's reach (plain jumps and toots:
/// no band mode, no buddy boost), and there are enough scrolls to spare a couple.
#[test]
fn everything_in_the_mountains_is_within_reach() {
    let (level, map) = dreidel::load();
    for &(c, r) in &map.scrolls {
        assert!(validate::reachable_plain(&level, (c as i32, r as i32)), "the scroll at ({c}, {r}) is out of reach");
    }
    let (gc, gr) = level.goal;
    assert!(validate::reachable_plain(&level, (gc as i32, gr as i32)), "the menorah is out of reach");
    let (rc, rr) = map.rashbi.unwrap();
    assert!(validate::reachable_plain(&level, (rc as i32, rr as i32)), "the wrong cave is out of reach");
    assert!(map.scrolls.len() as u32 >= map.needed + 2, "a couple of scrolls to spare");
    // A cave for each of most scrolls: they're spread out, not piled in one.
    let caves: std::collections::HashSet<_> = map.scrolls.iter().filter_map(|&(c, r)| map.cave_at(c as i32, r as i32)).collect();
    assert!(caves.len() >= 6, "scrolls in {} caves", caves.len());
}

const GOAL: &str = "name: T
world: 6
solo: nat
scrolls: 1
cave@1,0 2,2
---
.t.......
.........
.....P.G.
#########
";

/// The menorah won't light till the scrolls are in; then it ends the level.
#[test]
fn the_menorah_waits_for_the_scrolls() {
    let mut app = game(GOAL);
    RIGHT.press(app.world_mut());
    step(&mut app, 1.0);
    RIGHT.release(app.world_mut());
    step(&mut app, 0.3);
    assert_eq!(state(&app), AppState::Playing, "it lit with no scrolls");
    assert!(nat(&mut app).x > 7.0 * TILE, "Nat walked onto it");
    // Fetch the scroll (it's up in its cave: hand it over), then back onto the menorah.
    app.world_mut().resource_mut::<DreidelRun>().scrolls = 1;
    LEFT.press(app.world_mut());
    step(&mut app, 0.25);
    LEFT.release(app.world_mut());
    RIGHT.press(app.world_mut());
    step(&mut app, 0.5);
    assert_eq!(state(&app), AppState::LevelComplete, "the scrolls are in: lit");
}

const SCROLL: &str = "name: T
world: 6
solo: nat
scrolls: 1
cave@0,1 9,2
---
.........G
..........
.P....t...
##########
";

/// A scroll counts once; a restart puts it back and the count back to none.
#[test]
fn scrolls_count_and_a_restart_puts_them_back() {
    let mut app = game(SCROLL);
    RIGHT.press(app.world_mut());
    step(&mut app, 1.0);
    RIGHT.release(app.world_mut());
    assert_eq!(run(&app).scrolls, 1);
    assert!(run(&app).unlocked());
    let left = app.world_mut().query_filtered::<(), With<TorahScroll>>().iter(app.world()).count();
    assert_eq!(left, 0, "picked up");
    app.world_mut().write_message(RestartLevel);
    step(&mut app, 0.2);
    assert_eq!(run(&app).scrolls, 0, "a restart starts over");
    let left = app.world_mut().query_filtered::<(), With<TorahScroll>>().iter(app.world()).count();
    assert_eq!(left, 1, "and puts the scroll back");
}

const PATROL: &str = "name: T
world: 6
solo: nat
scrolls: 0
---
..................G
...................
..P..........Y.....
###################
";

/// Standing still with a Yavan marching up: the dreidel hops over and spins, he stops and
/// stares, and Nat's safe.
#[test]
fn the_dreidel_distracts_a_yavan() {
    let mut app = game(PATROL);
    let mut stared = false;
    for _ in 0..(8.0 / DT) as usize {
        app.update();
        let y = *app.world_mut().query::<&Yavan>().single(app.world()).unwrap();
        stared |= y.distracted();
    }
    assert!(stared, "the Yavan never stopped to watch");
    assert!(app.world().resource::<Seen>().deaths.is_empty(), "Nat was caught: {:?}", app.world().resource::<Seen>().deaths);
}

/// With the dreidel worn out, a Yavan that reaches Nat splats him.
#[test]
fn a_yavan_splats_nat_when_the_dreidel_is_spent() {
    let mut app = game(PATROL);
    let mut q = app.world_mut().query::<&mut Buddy>();
    q.single_mut(app.world_mut()).unwrap().state = BuddyState::Tired { letter: 0, left: 1000.0 };
    // He marches left from col 13 to Nat at col 2: 11 tiles at YAVAN_SPEED.
    step(&mut app, 11.0 * TILE / dreidel::YAVAN_SPEED + 1.0);
    assert_eq!(app.world().resource::<Seen>().deaths.first(), Some(&DeathCause::Yavan));
}

const WRONG: &str = "name: T
world: 6
solo: nat
scrolls: 0
wrongcave@6,0 9,2
rashbi@8,2
---
G.........#
..........#
.P........#
###########
";

/// Into the wrong cave: WRONG CAVE (the band plays Bar Yochai while he's in it); out again.
#[test]
fn the_wrong_cave() {
    let mut app = game(WRONG);
    assert!(!run(&app).wrong_cave);
    RIGHT.press(app.world_mut());
    step(&mut app, 0.8);
    RIGHT.release(app.world_mut());
    step(&mut app, 0.1);
    assert!(run(&app).wrong_cave, "Nat's at {:?}", nat(&mut app));
    assert_eq!(app.world().resource::<Seen>().wrong, 1);
    LEFT.press(app.world_mut());
    step(&mut app, 0.8);
    assert!(!run(&app).wrong_cave, "out again");
    assert_eq!(run(&app).wrong_caves, 1);
}
