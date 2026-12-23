/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The loading screens (`docs/ui/menus/WORMWOOD_MENUS.md`, "Loading";
//! docs/decisions/0025-menus-loading-presence.md).
//!
//! From the first frame the boot field is up, needing only the badge and
//! the font. Once the world screen's own picture has loaded it takes
//! over, and stays until the five checks of [`checks`] have all passed:
//! only then does play begin (`PauseState::Running`), and with it the
//! clock, the keys, the HUD and the sound. The world is drawn underneath
//! all the while, so that its pipelines compile behind the screen and the
//! last check, a frame of it drawn, can pass.
//!
//! One [`Loader`] decides what the screen says and when it lets go; the
//! bar is the share, in bytes, of the world's required files that have
//! loaded (`core::loading`).

mod checks;
mod screen;

use bevy::prelude::*;

use super::{
    loader::{Count, Event, Loader, Ready, Request, Ticket},
    settings::key_name,
};
use crate::{
    app::PauseState,
    core::{loading::RequiredAssets, profile},
    input::KeyBindings,
    ui::theme::UiAssets,
};
use screen::{Art, Bar, BootPart, HintKey, LoadingPart, PercentLabel, Root, StageLabel};

/// The load in hand. There while a loading screen is up.
#[derive(Resource)]
struct Loading {
    loader: Loader,
    ticket: Ticket,
    request: Request,
    /// Whether the world had been entered by the frame before this one:
    /// everything it asks for on entering has then been counted.
    entered: bool,
    /// The count of drawn frames at which everything but the last check
    /// was first ready with no pipeline waiting.
    quiet_since: Option<u64>,
    /// What the screen says, to change it only when it changes.
    said: Option<Event>,
}

/// The two labels of the world screen, and which is the stage's.
type Labels<'w, 's> =
    Query<'w, 's, (&'static mut Text, Has<StageLabel>), Or<(With<StageLabel>, With<PercentLabel>)>>;

pub struct LoadingScreenPlugin;

impl Plugin for LoadingScreenPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Art>()
            .add_systems(Startup, open)
            .add_systems(
                Update,
                (
                    seal,
                    drive,
                    name_key.run_if(resource_changed::<KeyBindings>),
                    screen::show_badge,
                    screen::draw_bars,
                )
                    .chain()
                    .run_if(resource_exists::<Loading>),
            )
            .add_systems(OnExit(PauseState::Entering), close);
    }
}

/// Puts the boot field up and starts the boot.
fn open(mut commands: Commands, ui: Res<UiAssets>, art: Res<Art>) {
    screen::spawn_boot(&mut commands, &ui, &art);
    let mut loader = Loader::default();
    let request = Request::Boot;
    let ticket = loader.begin(request);
    commands.insert_resource(Loading {
        loader,
        ticket,
        request,
        entered: false,
        quiet_since: None,
        said: None,
    });
}

/// Whether an asset has loaded, or failed: either way it is not waited
/// for.
fn settled<A: Asset>(asset_server: &AssetServer, handle: &Handle<A>) -> bool {
    asset_server
        .get_load_state(handle)
        .is_some_and(|state| state.is_loaded() || state.is_failed())
}

/// Gathers what is ready, asks the loader, and does what it says.
/// What the world asks for on entering has been taken in by the frame
/// after: from then the bar's total stands. (A system of its own: `drive`
/// reads the list through the checks, and cannot also write it.)
fn seal(loading: Res<Loading>, mut required: ResMut<RequiredAssets>) {
    if loading.request == Request::Boot || !loading.entered || required.sealed() {
        return;
    }
    required.seal();
    let (_, bytes) = required.bytes();
    info!(
        "loading: {} required files, {:.0} MiB",
        required.len(),
        bytes as f64 / (1024.0 * 1024.0)
    );
}

#[expect(
    clippy::too_many_arguments,
    reason = "the one place that reads the load and writes the screen"
)]
fn drive(
    mut commands: Commands,
    mut loading: ResMut<Loading>,
    world: checks::World,
    (asset_server, ui, art, bindings): (
        Res<AssetServer>,
        Res<UiAssets>,
        Res<Art>,
        Res<KeyBindings>,
    ),
    (root, boot_parts): (Single<Entity, With<Root>>, Query<Entity, With<BootPart>>),
    mut labels: Labels,
    mut bars: Query<&mut Bar>,
    mut next: ResMut<NextState<PauseState>>,
) {
    let loading = &mut *loading;
    let (ready, count) = match loading.request {
        // The boot waits for what the screens are drawn with. Nothing is
        // saved yet, so the list of saves is known at once: it is empty.
        Request::Boot => (
            Ready {
                menu_assets: settled(&asset_server, &art.badge)
                    && settled(&asset_server, &art.landscape)
                    && settled(&asset_server, &ui.font_semibold)
                    && settled(&asset_server, &ui.font_regular),
                save_index: true,
                ..default()
            },
            None,
        ),
        _ => {
            loading.entered = world.entered();
            let required = world.required();
            let (done, total) = required.bytes();
            (
                world.ready(&mut loading.quiet_since),
                required.sealed().then_some(Count { done, total }),
            )
        }
    };
    // Nothing the game loads stops it from being played when it is
    // missing, so no failure is a required one.
    let event = loading.loader.update(loading.ticket, ready, count, false);
    if loading.said == Some(event) {
        return;
    }
    loading.said = Some(event);
    match event {
        Event::Ignore => {}
        Event::Draw { stage, percent } => say(&mut labels, &mut bars, stage, percent),
        Event::Complete(Request::Boot) => {
            for part in &boot_parts {
                commands.entity(part).despawn();
            }
            screen::spawn_world(
                &mut commands,
                *root,
                &ui,
                &art,
                asset_server.is_loaded(&art.landscape),
                &key_name(bindings.check_hud).to_uppercase(),
            );
            profile::mark("boot done: world loading screen up");
            loading.request = Request::NewGame;
            loading.ticket = loading.loader.begin(loading.request);
        }
        Event::Complete(_) => {
            say(&mut labels, &mut bars, "PREPARING WORLD", Some(100));
            let progress = world.progress();
            info!(
                "loading: world ready ({} pipelines compiled, {} failed, {} frames drawn)",
                progress.ready, progress.failed, progress.frames
            );
            // The screen comes down when play begins (`close`).
            next.set(PauseState::Running);
        }
        Event::Failed(request) => {
            error!("loading: {request:?} failed");
        }
    }
}

/// Writes the stage and the percentage, and fills the bar.
fn say(labels: &mut Labels, bars: &mut Query<&mut Bar>, stage: &str, percent: Option<u8>) {
    for (mut text, is_stage) in labels {
        let wanted = if is_stage {
            stage.to_owned()
        } else {
            percent.map_or(String::new(), |percent| format!("{percent}%"))
        };
        if text.0 != wanted {
            text.0 = wanted;
        }
    }
    for mut bar in bars {
        bar.set_if_neq(Bar(percent));
    }
}

/// Keeps the hint's key the one the HUD check is bound to.
fn name_key(bindings: Res<KeyBindings>, mut keys: Query<&mut Text, With<HintKey>>) {
    let name = key_name(bindings.check_hud).to_uppercase();
    for mut text in &mut keys {
        if text.0 != name {
            text.0.clone_from(&name);
        }
    }
}

/// Play has begun: takes the screen, and its camera, away.
fn close(mut commands: Commands, parts: Query<Entity, With<LoadingPart>>) {
    for part in &parts {
        commands.entity(part).despawn();
    }
    commands.remove_resource::<Loading>();
    profile::mark("loading screen lifted: play begins");
}
