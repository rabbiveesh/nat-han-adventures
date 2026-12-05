//! The dreidel level's look (`game::dreidel`): scrolls, Yevanim, the dreidel, Rabbi Shimon's
//! cave, the caves' back walls, the menorah (lit once the scrolls are in) and the little
//! dreidel coins.

use bevy::prelude::*;
use bevy::sprite::Anchor;

use super::{FrameAnim, sprite};
use crate::art::{SpriteId, Sprites};
use crate::game::dreidel::{Buddy, BuddyState, DreidelRun, Rashbi, TorahScroll, YAVAN_SIZE, Yavan};
use crate::game::{ActiveLevel, Goal, LevelEntity};
use crate::level::{TILE, Tile};

pub(super) fn plugin(app: &mut App) {
    app.add_observer(scroll_sprite)
        .add_observer(yavan_sprite)
        .add_observer(buddy_sprite)
        .add_observer(rashbi_sprite)
        .add_systems(Update, cave_walls.run_if(resource_exists::<Sprites>.and_then(resource_exists::<DreidelRun>)))
        .add_systems(
            PostUpdate,
            (animate_yevanim, animate_buddy, light_menorah)
                .in_set(super::VisualSet::Animate)
                .run_if(resource_exists::<Sprites>.and_then(resource_exists::<DreidelRun>)),
        );
}

/// The sprite child of a Yavan or the dreidel.
#[derive(Component, Debug, Clone, Copy)]
struct DreidelArt;

/// A cave's back wall tile.
#[derive(Component, Debug, Clone, Copy)]
struct CaveWall;

fn scroll_sprite(add: On<Add, TorahScroll>, q: Query<&Transform>, sprites: Option<Res<Sprites>>, mut commands: Commands) {
    let Some(sprites) = sprites else { return };
    let offset = q.get(add.entity).map_or(0.0, |t| t.translation.x * 0.013);
    commands.entity(add.entity).insert((sprite(&sprites, SpriteId::TorahScroll), FrameAnim { id: SpriteId::TorahScroll, fps: 3.0, offset }));
}

fn yavan_sprite(add: On<Add, Yavan>, sprites: Option<Res<Sprites>>, mut commands: Commands) {
    let Some(sprites) = sprites else { return };
    // His box is YAVAN_SIZE; the art is 16x24 with his feet on its bottom row.
    let y = -YAVAN_SIZE.y / 2.0 + 12.0;
    commands.entity(add.entity).insert(Visibility::default()).with_children(|p| {
        p.spawn((DreidelArt, sprite(&sprites, SpriteId::YavanWalk), Transform::from_xyz(0.0, y, 0.0)));
    });
}

fn buddy_sprite(add: On<Add, Buddy>, sprites: Option<Res<Sprites>>, mut commands: Commands) {
    let Some(sprites) = sprites else { return };
    commands.entity(add.entity).insert(Visibility::default()).with_children(|p| {
        p.spawn((DreidelArt, sprite(&sprites, SpriteId::DreidelSpin), Transform::default()));
    });
}

/// Rabbi Shimon and his son, the carob tree behind them.
fn rashbi_sprite(add: On<Add, Rashbi>, q: Query<&Transform>, sprites: Option<Res<Sprites>>, mut commands: Commands) {
    let (Some(sprites), Ok(tf)) = (sprites, q.get(add.entity)) else { return };
    let at = tf.translation;
    commands.entity(add.entity).insert((sprite(&sprites, SpriteId::Rashbi), Anchor::BOTTOM_CENTER, FrameAnim { id: SpriteId::Rashbi, fps: 0.4, offset: 0.0 }));
    commands.spawn((
        Name::new("Carob"),
        LevelEntity,
        sprite(&sprites, SpriteId::Carob),
        Anchor::BOTTOM_CENTER,
        Transform::from_xyz(at.x + 2.5 * TILE, at.y, 1.2),
    ));
}

/// The caves' back walls: dark rock behind every open cell of a cave, over the sky.
fn cave_walls(
    mut commands: Commands,
    sprites: Res<Sprites>,
    run: Res<DreidelRun>,
    active: Option<Res<ActiveLevel>>,
    walls: Query<(), With<CaveWall>>,
    buddy: Query<(), With<Buddy>>,
) {
    // Once a level is loaded (the dreidel's there), and not yet drawn.
    let Some(active) = active else { return };
    if !walls.is_empty() || buddy.is_empty() {
        return;
    }
    let level = &active.level;
    for &[c0, r0, c1, r1] in &run.map.caves {
        for row in r0..=r1 {
            for col in c0..=c1 {
                if level.tile(col as i32, row as i32) == Tile::Solid {
                    continue;
                }
                commands.spawn((
                    Name::new("CaveWall"),
                    LevelEntity,
                    CaveWall,
                    sprite(&sprites, SpriteId::CaveBack),
                    Transform::from_translation(level.tile_center(col, row).extend(-50.0)),
                ));
            }
        }
    }
}

fn animate_yevanim(
    time: Res<Time>,
    sprites: Res<Sprites>,
    q: Query<(&Yavan, &Children)>,
    mut art: Query<&mut Sprite, With<DreidelArt>>,
) {
    let t = time.elapsed_secs();
    for (y, kids) in &q {
        for &k in kids {
            let Ok(mut s) = art.get_mut(k) else { continue };
            let (id, fps) = if y.distracted() { (SpriteId::YavanStare, 3.0) } else { (SpriteId::YavanWalk, 5.0) };
            let img = sprites.frame(id, (t * fps) as usize);
            if s.image != img {
                s.image = img;
            }
            s.flip_x = y.dir < 0.0;
        }
    }
}

fn animate_buddy(
    time: Res<Time>,
    sprites: Res<Sprites>,
    q: Query<(&Buddy, &Children)>,
    mut art: Query<(&mut Sprite, &mut Transform), With<DreidelArt>>,
) {
    let t = time.elapsed_secs();
    for (b, kids) in &q {
        for &k in kids {
            let Ok((mut s, mut tf)) = art.get_mut(k) else { continue };
            let (img, bob) = match b.state {
                // Twirling along, bobbing.
                BuddyState::Follow => (sprites.frame(SpriteId::DreidelSpin, (t * 5.0) as usize), ((t * 6.0).sin() * 1.5).round()),
                BuddyState::Hop { .. } => (sprites.frame(SpriteId::DreidelSpin, (t * 10.0) as usize), 0.0),
                // Spinning like mad, a hop now and then.
                BuddyState::Spin { left, .. } => (sprites.frame(SpriteId::DreidelSpin, (t * 16.0) as usize), ((left * 9.0).sin().abs() * 2.0).round()),
                BuddyState::Tired { letter, .. } => (sprites.frame(SpriteId::DreidelDown, letter as usize), 0.0),
            };
            if s.image != img {
                s.image = img;
            }
            tf.translation.y = bob;
        }
    }
}

/// The menorah lights up once the scrolls are in.
fn light_menorah(run: Res<DreidelRun>, mut commands: Commands, goal: Query<(Entity, Option<&FrameAnim>), With<Goal>>) {
    let Ok((e, anim)) = goal.single() else { return };
    let want = if run.unlocked() { SpriteId::MenorahLit } else { SpriteId::MenorahDark };
    if anim.is_none_or(|a| a.id != want) {
        commands.entity(e).insert(FrameAnim { id: want, fps: 6.0, offset: 0.0 });
    }
}
