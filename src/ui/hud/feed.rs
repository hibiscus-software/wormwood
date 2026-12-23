/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Keeps the HUD's resources current from the game: the compass and the
//! minimap from the main camera, the status block from the world clock and
//! the weather. The season comes from the climate, i.e. from the date. The
//! minimap's sheet is drawn once from the world (`map_sheet`), and its
//! range follows the scroll wheel while the map key is held. The prompt
//! at the aim point says what the interact key would do.

use bevy::{prelude::*, transform::TransformSystems};

use super::{
    aim::{HudPrompt, Prompt},
    body::{HudBody, Stamina},
    compass::{CompassHeading, heading_from_forward},
    map_sheet,
    minimap::HudMinimap,
    selector::{HudSelector, Selector},
    status::{HudStatus, Season, Weather},
};
use crate::{
    app::AppState,
    core::time::WorldClock,
    input::{Actions, KeyBindings},
    player::{
        interact::Interact,
        vitals::{
            VitalsRules,
            needs::{Boosts, Vitals},
            using::{UseSaid, Using},
        },
    },
    render::MainCamera,
    weather::{
        WeatherState,
        climate::{self, ClimateNow},
    },
    world::{
        terrain::{Heightmap, ground::GroundMap},
        vegetation::placement::Stand,
    },
};

/// Cover from which the sky reads as overcast rather than clear.
const OVERCAST_COVER: f32 = 0.5;
/// Rate from which it is raining or snowing, mm/h.
const PRECIPITATION_RATE: f32 = 0.2;
/// Standing fog from which the HUD shows fog (about 1.5 km visibility).
const FOG_DENSITY: f32 = 2.0e-3;
/// Convective energy of a thunderstorm.
const STORM_ENERGY: f32 = 0.6;
/// The minimap's range, metres from the centre of the dial to its rim:
/// the nearest and the farthest the wheel reaches.
const MAP_RANGE: (f32, f32) = (40.0, 320.0);
/// One notch of the wheel changes the range by this factor.
const MAP_ZOOM_STEP: f32 = 1.2;

pub(super) fn build(app: &mut App) {
    app.add_systems(
        PostUpdate,
        (heading, status, minimap, prompt, body).after(TransformSystems::Propagate),
    )
    .add_systems(Update, draw_sheet.run_if(in_state(AppState::InGame)));
}

/// The prompt beside the aim point: what the interact key would do, or
/// why the last press did nothing; and the selector, when it could do
/// more than one thing. Written only when what it says
/// changes, so that nothing else's prompt is overwritten with none.
fn prompt(
    bindings: Res<KeyBindings>,
    player: Option<Single<&Interact>>,
    mut said: Local<Option<Prompt>>,
    mut hud: ResMut<HudPrompt>,
    mut list: ResMut<HudSelector>,
) {
    let interact = player.as_deref();
    let refusal = interact.and_then(|interact| interact.refused.as_ref());
    let offer = interact
        .filter(|interact| interact.pick_up.is_none())
        .and_then(|interact| {
            let target = interact.target.as_ref()?;
            Some((target, target.offers.get(interact.highlight)?))
        });
    // More than one thing to do: the selector lists them, and gives way
    // to a refusal for as long as that is said.
    let choices = offer
        .filter(|(target, _)| refusal.is_none() && target.offers.len() > 1)
        .map(|(target, _)| Selector {
            key: bindings.interact,
            lines: target
                .offers
                .iter()
                .map(|offer| offer.verb.clone())
                .collect(),
            highlight: interact.map_or(0, |interact| interact.highlight),
        });
    if list.0 != choices {
        list.0 = choices.clone();
    }
    let offer = offer.filter(|_| choices.is_none());
    let now = match (refusal, offer) {
        (Some(refusal), _) => Some(Prompt {
            key: bindings.interact,
            verb: refusal.text.clone(),
            name: String::new(),
            refused: true,
        }),
        (None, Some((target, offer))) => Some(Prompt {
            key: bindings.interact,
            verb: offer.verb.clone(),
            name: target.name.clone(),
            refused: false,
        }),
        (None, None) => None,
    };
    if *said != now {
        hud.0 = now.clone();
        *said = now;
    }
}

/// How long what came of a use is said, seconds.
const SAID_FOR: f32 = 2.0;

/// The ring of the item being used, what came of the last use, and the
/// body's stamina.
fn body(
    time: Res<Time<Real>>,
    rules: Option<Res<VitalsRules>>,
    player: Option<Single<(&Using, &Vitals, &Boosts)>>,
    mut said: MessageReader<UseSaid>,
    mut until: Local<f32>,
    mut hud: ResMut<HudBody>,
) {
    let now = time.elapsed_secs();
    let mut next = HudBody {
        using: player
            .as_ref()
            .and_then(|player| player.0.0)
            .map(|using| using.progress()),
        said: hud.said.clone().filter(|_| now < *until),
        stamina: player.as_ref().zip(rules).map(|(player, rules)| {
            let (_, vitals, boosts) = **player;
            let pool = vitals.pool(rules.needs(), boosts);
            Stamina {
                share: if pool > 0.0 {
                    vitals.stamina / pool
                } else {
                    0.0
                },
                spent: vitals.spent,
            }
        }),
    };
    if let Some(UseSaid(text)) = said.read().last() {
        next.said = Some(text.clone());
        *until = now + SAID_FOR;
    }
    // A new use starts with nothing said.
    if next.using.is_some() && hud.using.is_none() {
        next.said = None;
    }
    if *hud != next {
        *hud = next;
    }
}

/// Draws the map of the world, once it and its trees are there.
fn draw_sheet(
    heightmap: Option<Res<Heightmap>>,
    ground: Option<Res<GroundMap>>,
    stand: Option<Res<Stand>>,
    mut images: ResMut<Assets<Image>>,
    mut hud: ResMut<HudMinimap>,
) {
    if hud.sheet.is_some() {
        return;
    }
    let (Some(heightmap), Some(ground), Some(stand)) = (heightmap, ground, stand) else {
        return;
    };
    let _span = crate::core::profile::span("ui::hud::feed::draw_sheet");
    hud.sheet = Some(map_sheet::sheet(
        &heightmap,
        &ground,
        &stand.plants,
        &mut images,
    ));
}

/// Where the camera stands and looks, and how far the dial reaches.
fn minimap(
    camera: Option<Single<&GlobalTransform, With<MainCamera>>>,
    actions: Res<Actions>,
    mut hud: ResMut<HudMinimap>,
) {
    let mut next = hud.clone();
    if actions.map_zoom != 0.0 {
        // Wheel up brings the map closer.
        let range = next.range * MAP_ZOOM_STEP.powf(-actions.map_zoom);
        next.range = range.clamp(MAP_RANGE.0, MAP_RANGE.1);
    }
    if let Some(camera) = camera {
        let at = camera.translation();
        next.position = at.xz();
        let forward = camera.forward();
        // Looking straight up or down there is no heading; keep the last one.
        if forward.xz().length_squared() >= 1e-6 {
            next.heading = heading_from_forward(*forward);
        }
        // Eastings from the west edge of the sheet, northings from its
        // south edge; without a sheet, from the world's origin.
        next.grid = match &next.sheet {
            Some(sheet) => Vec2::new(
                at.x - sheet.world_min.x,
                sheet.world_min.y + sheet.world_size.y - at.z,
            ),
            None => Vec2::new(at.x, -at.z),
        };
    }
    hud.set_if_neq(next);
}

/// Where the main camera looks: north is -Z, east +X.
fn heading(
    camera: Option<Single<&GlobalTransform, With<MainCamera>>>,
    mut compass: ResMut<CompassHeading>,
) {
    let Some(camera) = camera else {
        return;
    };
    let forward = camera.forward();
    // Looking straight up or down there is no heading; keep the last one.
    if forward.xz().length_squared() < 1e-6 {
        return;
    }
    let value = CompassHeading(heading_from_forward(*forward));
    compass.set_if_neq(value);
}

fn status(
    clock: Res<WorldClock>,
    weather: Option<Res<WeatherState>>,
    climate: Option<Res<ClimateNow>>,
    mut hud: ResMut<HudStatus>,
) {
    let local = clock.local();
    let weather = weather.map_or(Weather::Clear, |state| {
        let now = &*state;
        if now.storm_energy >= STORM_ENERGY && now.precipitation >= PRECIPITATION_RATE {
            Weather::Storm
        } else if now.precipitation >= PRECIPITATION_RATE {
            if now.snow_fraction > 0.5 {
                Weather::Snow
            } else {
                Weather::Rain
            }
        } else if now.fog_density >= FOG_DENSITY {
            Weather::Fog
        } else if now.cloud_cover >= OVERCAST_COVER {
            Weather::Overcast
        } else {
            Weather::Clear
        }
    });
    let value = HudStatus {
        hour: local.hour() as u8,
        minute: local.minute() as u8,
        day: local.day as u8,
        month: local.month as u8,
        weather,
        season: match climate.map_or(climate::Season::of_month(local.month), |c| c.season) {
            climate::Season::Winter => Season::Winter,
            climate::Season::Spring => Season::Spring,
            climate::Season::Summer => Season::Summer,
            climate::Season::Autumn => Season::Autumn,
        },
    };
    hud.set_if_neq(value);
}
