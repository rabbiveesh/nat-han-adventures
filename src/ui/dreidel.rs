//! The dreidel level's screens (`game::dreidel`): the scroll counter, the opening card, the
//! menorah lighting up, WRONG CAVE, and its own results card (CHAG SAMEACH!).

use bevy::prelude::*;
use leafwing_input_manager::prelude::*;

use super::{palette::*, *};
use crate::game::LevelRun;
use crate::game::dreidel::{DreidelRun, ScrollCollected};
use crate::input::Action;
use crate::state::AppState;

pub fn plugin(app: &mut App) {
    let on = resource_exists::<DreidelRun>;
    app.add_systems(OnEnter(AppState::Playing), spawn.run_if(on))
        .add_systems(Update, (counter, wrong_cave, scroll_toasts).run_if(in_state(AppState::Playing).and_then(on)))
        .add_systems(OnEnter(AppState::LevelComplete), card.run_if(on))
        .add_systems(Update, card_input.run_if(in_state(AppState::LevelComplete).and_then(on)));
}

#[derive(Component)]
struct ScrollCounter;

#[derive(Component)]
struct WrongCaveBanner;

fn spawn(mut commands: Commands, font: Res<UiFont>, sprites: Option<Res<Sprites>>, run: Res<DreidelRun>) {
    let f = &*font;
    // The scroll counter, top right under the HUD.
    commands
        .spawn((
            Name::new("ScrollCounter"),
            DespawnOnExit(AppState::Playing),
            Node { position_type: PositionType::Absolute, top: px(24.0), right: px(8.0), column_gap: px(4.0), align_items: AlignItems::Center, ..default() },
            GlobalZIndex(5),
        ))
        .with_children(|r| {
            r.spawn(icon(sprites.as_deref(), SpriteId::IconScroll, 8.0, 8.0));
            r.spawn((label(f, format!("0/{}", run.map.needed), 8.0, CREAM), ScrollCounter));
        });
    // WRONG CAVE, hidden till then.
    commands
        .spawn((
            Name::new("WrongCave"),
            WrongCaveBanner,
            DespawnOnExit(AppState::Playing),
            Node { top: px(40.0), ..fullscreen() },
            Visibility::Hidden,
            GlobalZIndex(15),
        ))
        .with_children(|root| {
            root.spawn(panel(Node { padding: UiRect::axes(px(16.0), px(10.0)), ..column(12.0, 6.0) })).with_children(|p| {
                p.spawn((label(f, "WRONG CAVE!", 24.0, GOLD), Blink(0.6)));
                p.spawn(label(f, "RABBI SHIMON BAR YOCHAI", 8.0, CREAM));
                p.spawn(label(f, "(WRONG CENTURY TOO)", 8.0, DIM_CREAM));
            });
        });
    spawn_toast(&mut commands, f, format!("FIND {} TORAH SCROLLS IN THE CAVES", run.map.needed), 5.0);
}

fn counter(run: Res<DreidelRun>, mut q: Query<(&mut Text, &mut TextColor), With<ScrollCounter>>) {
    for (mut t, mut c) in &mut q {
        let s = format!("{}/{}", run.scrolls.min(run.map.needed), run.map.needed);
        if t.0 != s {
            t.0 = s;
        }
        c.0 = if run.unlocked() { GOLD } else { CREAM };
    }
}

fn wrong_cave(run: Res<DreidelRun>, mut q: Query<&mut Visibility, With<WrongCaveBanner>>) {
    for mut v in &mut q {
        v.set_if_neq(if run.wrong_cave { Visibility::Inherited } else { Visibility::Hidden });
    }
}

fn scroll_toasts(mut commands: Commands, font: Res<UiFont>, run: Res<DreidelRun>, mut got: MessageReader<ScrollCollected>) {
    for s in got.read() {
        if s.count == run.map.needed {
            spawn_toast(&mut commands, &font, "THE MENORAH CAN BE LIT! TO THE SUMMIT!", 4.0);
        } else if s.count < run.map.needed {
            spawn_toast(&mut commands, &font, format!("TORAH SCROLL! {} TO GO", run.map.needed - s.count), 2.0);
        }
    }
}

fn card(mut commands: Commands, font: Res<UiFont>, sprites: Option<Res<Sprites>>, run: Res<DreidelRun>, level: Res<LevelRun>) {
    let f = &*font;
    commands
        .spawn((Name::new("DreidelCard"), DespawnOnExit(AppState::LevelComplete), fullscreen(), BackgroundColor(OVERLAY), GlobalZIndex(10)))
        .with_children(|root| {
            root.spawn(panel(Node { min_width: px(240.0), padding: UiRect::axes(px(16.0), px(12.0)), ..column(16.0, 8.0) })).with_children(|p| {
                p.spawn(icon(sprites.as_deref(), SpriteId::MenorahLit, 32.0, 32.0));
                p.spawn(label(f, "THE MENORAH IS LIT!", 16.0, GOLD));
                p.spawn((label(f, "CHAG SAMEACH!", 8.0, CREAM), Node { margin: UiRect::bottom(px(8.0)), ..default() }));
                p.spawn(label(f, format!("TORAH SCROLLS {}/{}", run.scrolls, run.map.scrolls.len()), 8.0, CREAM));
                p.spawn(label(f, format!("DREIDELS {}/{}", level.nuggets, level.nuggets_total), 8.0, CREAM));
                p.spawn(label(f, format!("TIME {}", format_time(level.time)), 8.0, CREAM));
                p.spawn(label(f, format!("SPLATS {}", level.deaths), 8.0, CREAM));
                if run.wrong_caves > 0 {
                    p.spawn(label(f, "VISITED THE WRONG CAVE", 8.0, DIM_CREAM));
                }
                p.spawn((label(f, "ENTER:BACK TO THE TITLE", 8.0, DIM_CREAM), Node { margin: UiRect::top(px(8.0)), ..default() }));
            });
        });
}

fn card_input(action: Single<&ActionState<Action>>, mut next: ResMut<NextState<AppState>>, mut sfx_w: MessageWriter<PlaySfx>) {
    if action.just_pressed(&Action::Confirm) || action.just_pressed(&Action::Back) {
        sfx(&mut sfx_w, Sfx::MenuSelect);
        next.set(AppState::Title);
    }
}
