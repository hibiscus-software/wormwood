/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Keeps the HUD's resources current from the game: the compass and the
//! minimap from the main camera, the status block from the world clock and
//! the weather. The season comes from the climate, i.e. from the date. The
//! minimap's sheet is drawn once from the world (`map_sheet`), and its
//! range follows the scroll wheel while the map key is held. The aim
//! point is given its one owner (`aim`), the condition panel the state of
//! the vehicle being inspected, and the driving groups the vehicle the
//! keys drive.

use bevy::{prelude::*, transform::TransformSystems, window::PrimaryWindow};

use super::{
    aim::{AimExample, Claims, HudAim, Owner, owner},
    body::{HudBody, Stamina},
    compass::{CompassHeading, heading_from_forward},
    condition::{Entry, HudCondition, Section, Tone},
    drive::{HudDrive, Shifter, Slot, Strip},
    map_sheet,
    minimap::HudMinimap,
    selector::{Line, Offers},
    status::{HudStatus, Season, Weather},
};
use crate::{
    app::{AppState, PauseState},
    core::{Settings, time::WorldClock},
    input::{Actions, KeyBindings},
    inventory::{Definitions as ItemDefs, Items, ammo::Work},
    player::{
        Player,
        interact::{Interact, Offer, Subject, Target},
        rounds::Handling,
        seat::Seated,
        vitals::{
            VitalsRules,
            needs::{Boosts, Vitals},
            using::{UseSaid, Using},
        },
    },
    render::MainCamera,
    vehicle::{
        AtTheWheel, Cab, Definitions, EngineState, Panels, Parts, PartsState, Vehicle,
        VehicleControls,
        controls::gate,
        definition::powertrain::Lean,
        parts::{
            PartWorkEnded,
            status::{Standing, condition},
        },
    },
    weather::{
        WeatherState,
        climate::{self, ClimateNow},
    },
    world::{
        map::MapDef,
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
        (heading, status, minimap, aim, body, drive, inspect).after(TransformSystems::Propagate),
    )
    .add_systems(Update, draw_sheet.run_if(in_state(AppState::InGame)));
}

/// How long what came of something is said, seconds: the guide's most.
const SAID_FOR: f32 = 2.0;
/// How long a refusal that came by message is said, seconds.
const REFUSED_FOR: f32 = 1.5;

/// What was said a moment ago and is still worth showing, and what the
/// aim point was on, to tell when that is over.
#[derive(Default)]
struct Said {
    /// What came of the last thing done, and until when it is said.
    result: Option<(String, f32)>,
    /// Why the last use of an item was refused, and until when.
    refusal: Option<(String, f32)>,
    /// Whether the window had the focus a frame ago.
    focused: bool,
    /// What the look last rested on.
    subject: Option<Subject>,
    /// Something was being done last frame.
    working: bool,
}

/// The states the game may be in (absent in a headless test).
type GameStates<'w> = (
    Option<Res<'w, State<AppState>>>,
    Option<Res<'w, State<PauseState>>>,
);

/// The items and what they are, and what vehicles are made of (absent
/// in a headless test).
type Catalogues<'w> = (
    Option<Res<'w, Items>>,
    Option<Res<'w, ItemDefs>>,
    Option<Res<'w, Definitions>>,
);

/// What the player is doing with the interact key and with an item.
type Doing<'a> = (&'a Interact, Option<&'a Using>, Option<&'a Handling>);

/// What the interact key would do to `target`, as one phrase: "Close
/// hood", "Pick up Gauze". A lying thing keeps its name as it is
/// written; a panel's is a common noun and joins the verb. Anything else
/// already says what it is in its verb ("Fit battery", "Ignition on").
fn phrase(target: &Target, offer: &Offer) -> String {
    let named = match target.subject {
        Subject::Item(_) => Some(target.name.clone()),
        Subject::Part { .. } if offer.id == "toggle" => Some(target.name.to_lowercase()),
        Subject::Part { .. } => None,
    };
    match named {
        Some(name) if !name.is_empty() => format!("{} {name}", offer.verb),
        _ => offer.verb.clone(),
    }
}

/// The lines the HUD shows for `target`: one phrase when the key can do
/// one thing, the bare verbs when the selector lists several.
fn offers(target: &Target, highlight: usize, key: KeyCode) -> Offers {
    let lines = match target.offers.as_slice() {
        [only] => vec![Line {
            text: phrase(target, only),
            blocked: only.blocked.clone(),
        }],
        several => several
            .iter()
            .map(|offer| Line {
                text: offer.verb.clone(),
                blocked: offer.blocked.clone(),
            })
            .collect(),
    };
    Offers {
        key,
        lines,
        highlight,
    }
}

/// The aim point: whether the look rests on something that can be used,
/// and which of work, a refusal, an offer or a result has the space
/// about it. Each has its say here and [`aim::owner`] picks one, once a
/// frame, before anything is laid out.
#[allow(clippy::too_many_arguments)]
fn aim(
    time: Res<Time<Real>>,
    (bindings, settings): (Res<KeyBindings>, Res<Settings>),
    (app, pause): GameStates,
    window: Option<Single<&Window, With<PrimaryWindow>>>,
    (items, item_defs, defs): Catalogues,
    vehicles: Query<&Vehicle>,
    player: Option<Single<Doing, With<Player>>>,
    example: Option<Res<AimExample>>,
    (mut said, mut ended): (MessageReader<UseSaid>, MessageReader<PartWorkEnded>),
    mut memory: Local<Said>,
    mut hud: ResMut<HudAim>,
) {
    let now = time.elapsed_secs();
    let memory = &mut *memory;
    let (interact, using, handling) = match player.as_deref() {
        Some((interact, using, handling)) => (
            Some(*interact),
            using.and_then(|using| using.0),
            handling.and_then(|handling| handling.0),
        ),
        None => (None, None, None),
    };

    // What is being done: work on a vehicle's parts, or an item in use.
    let work = interact
        .and_then(|interact| interact.work.as_ref())
        .map(|work| (work.step.share, work.step.text.clone()))
        .or_else(|| {
            let using = using?;
            let label = items
                .as_ref()
                .zip(item_defs.as_ref())
                .and_then(|(items, defs)| Some(defs.get(items.get(using.item)?.def).label.clone()));
            Some((
                Some(using.progress()),
                label.map_or("Using".to_owned(), |label| format!("Using {label}")),
            ))
        })
        // Rounds going into a magazine or coming out, one at a time.
        .or_else(|| {
            let job = handling?;
            let what = match job.work {
                Work::Load { .. } => "Loading",
                Work::Unload { .. } => "Unloading",
            };
            Some((
                Some(job.progress()),
                format!("{what} {} of {}", job.moved, job.total),
            ))
        });
    // Nothing is offered while something is being done or picked up.
    let busy = work.is_some() || interact.is_some_and(|interact| interact.pick_up.is_some());
    let target = interact
        .and_then(|interact| interact.target.as_ref())
        .filter(|_| !busy);
    let subject = target.map(|target| target.subject);

    // A new job and a new target end what was being said.
    if (work.is_some() && !memory.working) || (subject.is_some() && subject != memory.subject) {
        memory.result = None;
        memory.refusal = None;
    }
    memory.working = work.is_some();
    if subject.is_some() {
        memory.subject = subject;
    }
    for UseSaid { text, refused } in said.read() {
        let line = Some((text.clone(), now));
        if *refused {
            memory.refusal = line.map(|(text, now)| (text, now + REFUSED_FOR));
        } else {
            memory.result = line.map(|(text, now)| (text, now + SAID_FOR));
        }
    }
    for ended in ended.read() {
        let text = vehicles
            .get(ended.vehicle)
            .ok()
            .zip(defs.as_ref())
            .and_then(|(vehicle, defs)| defs.get(vehicle.def).fittings.as_ref())
            .and_then(|fittings| ended.job.ended(fittings, ended.done));
        if let Some(text) = text {
            memory.result = Some((text, now + SAID_FOR));
        }
    }
    // Nothing is carried over a pause, a menu or a window losing the
    // focus (losing it: a film's window never has it).
    let focused = window.is_none_or(|window| window.focused);
    let lost = memory.focused && !focused;
    memory.focused = focused;
    let away = !(app.is_none_or(|state| *state.get() == AppState::InGame)
        && pause.is_none_or(|state| *state.get() == PauseState::Running))
        || lost;
    for line in [&mut memory.result, &mut memory.refusal] {
        if away || line.as_ref().is_some_and(|(_, until)| now >= *until) {
            *line = None;
        }
    }

    let claims = Claims {
        work,
        refusal: interact
            .and_then(|interact| interact.refused.as_ref())
            .map(|refusal| refusal.text.clone())
            .or_else(|| memory.refusal.as_ref().map(|(text, _)| text.clone())),
        offers: target.map(|target| {
            offers(
                target,
                interact.map_or(0, |interact| interact.highlight),
                bindings.interact,
            )
        }),
        result: memory.result.as_ref().map(|(text, _)| text.clone()),
    };
    let mut next = HudAim {
        // Usable: at least one thing the key could do now.
        target: target
            .is_some_and(|target| target.offers.iter().any(|offer| offer.blocked.is_none())),
        owner: owner(claims, settings.interface.interaction_prompts),
    };
    // With nothing of the game's to show, the debug module's example.
    if let Some(example) = example
        && !next.target
        && next.owner == Owner::Nothing
    {
        next = example.0.clone();
        if !settings.interface.interaction_prompts && next.offers() {
            next.owner = Owner::Nothing;
        }
    }
    hud.set_if_neq(next);
}

/// The body's stamina.
fn body(
    rules: Option<Res<VitalsRules>>,
    player: Option<Single<(&Vitals, &Boosts)>>,
    mut hud: ResMut<HudBody>,
) {
    let next = HudBody {
        stamina: player.as_ref().zip(rules).map(|(player, rules)| {
            let (vitals, boosts) = **player;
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
    if *hud != next {
        *hud = next;
    }
}

/// Where the player stands, when not in a seat.
type OnFoot<'w, 's> = Single<'w, 's, &'static GlobalTransform, (With<Player>, Without<Seated>)>;

/// The condition of the vehicle being inspected: the nearest whose hood
/// is up, for a player on foot at its engine.
fn inspect(
    defs: Option<Res<Definitions>>,
    player: Option<OnFoot>,
    vehicles: Query<(
        &Vehicle,
        &GlobalTransform,
        &Parts,
        &Panels,
        Option<&PartsState>,
    )>,
    mut hud: ResMut<HudCondition>,
) {
    let sections = defs.zip(player).and_then(|(defs, player)| {
        let at = player.translation();
        vehicles
            .iter()
            .filter_map(|(vehicle, place, fitted, panels, state)| {
                let def = defs.get(vehicle.def);
                let status = &def.fittings.as_ref()?.status;
                let panel = def.rig.fittings.status_panel?;
                let filler = Vec3::from(def.fittings.as_ref()?.fluids.coolant_at);
                let away = place.transform_point(filler).distance(at);
                (panels.fraction(panel) >= status.open_from && away <= status.within)
                    .then_some((away, def, fitted, state))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, def, fitted, state)| {
                condition(def, fitted, state.is_some_and(|state| state.overheating))
                    .into_iter()
                    .map(|group| Section {
                        title: group.title.to_owned(),
                        entries: group
                            .lines
                            .into_iter()
                            .map(|line| Entry {
                                tone: match line.standing {
                                    Standing::Fitted => Tone::Fitted,
                                    Standing::Missing | Standing::Failed => Tone::Missing,
                                    Standing::Flat | Standing::Worn => Tone::Poor,
                                    Standing::Level => Tone::Level,
                                },
                                name: line.name,
                                value: line.value,
                            })
                            .collect(),
                    })
                    .collect::<Vec<_>>()
            })
            .filter(|sections| !sections.is_empty())
    });
    if hud.0 != sections {
        hud.0 = sections;
    }
}

/// Draws the map of the world, once it and its trees are there.
fn draw_sheet(
    heightmap: Option<Res<Heightmap>>,
    ground: Option<Res<GroundMap>>,
    stand: Option<Res<Stand>>,
    map: Option<Res<MapDef>>,
    mut images: ResMut<Assets<Image>>,
    mut hud: ResMut<HudMinimap>,
) {
    if hud.sheet.is_some() {
        return;
    }
    let (Some(heightmap), Some(ground), Some(stand)) = (heightmap, ground, stand) else {
        return;
    };
    if !stand.planned() {
        return;
    }
    let _span = crate::core::profile::span("ui::hud::feed::draw_sheet");
    hud.sheet = Some(map_sheet::sheet(
        &heightmap,
        &ground,
        &stand.plants,
        map.as_deref(),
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

/// The vehicle the keys drive: the shifter while its key is held, and
/// the readout, from the seat and from outside.
#[allow(clippy::too_many_arguments)]
fn drive(
    (actions, bindings, settings): (Res<Actions>, Res<KeyBindings>, Res<Settings>),
    at: Res<AtTheWheel>,
    defs: Res<Definitions>,
    vehicles: Query<(&Vehicle, &Cab, &EngineState, &VehicleControls)>,
    mut hud: ResMut<HudDrive>,
) {
    let found = at
        .vehicle()
        .and_then(|vehicle| vehicles.get(vehicle).ok())
        .and_then(|(vehicle, cab, state, controls)| {
            let chassis = defs.get(vehicle.def).chassis.as_ref()?;
            Some((chassis, cab, state, controls))
        });
    let Some((chassis, cab, state, controls)) = found else {
        hud.set_if_neq(HudDrive::default());
        return;
    };
    let interface = &settings.interface;
    // The shifter goes with the HUD unless the setting lets it through.
    let held = actions.vehicle.shifter && (interface.show_hud || interface.shifter_with_hud_off);
    let shifter = cab.knob.filter(|_| held).map(|knob| {
        let shape = gate::Shape::of(&chassis.dash.gear);
        // Across is positive to the left and fore negative forward: on
        // the screen x is to the right and y up.
        let span = (shape.ends.1 - shape.ends.0).max(1e-3);
        let middle = 0.5 * (shape.ends.0 + shape.ends.1);
        let boxed = |lean: Lean| {
            Vec2::new(
                -(lean.across - middle) / (0.5 * span),
                -(lean.fore - shape.neutral.fore) / shape.throw,
            )
        };
        let engine = &chassis.powertrain.engine;
        let top = engine.limit_rpm + engine.limit_band_rpm;
        Shifter {
            slots: shape
                .slots
                .iter()
                .map(|slot| Slot {
                    label: slot.gear.name(),
                    end: boxed(shape.rest(slot.gear)),
                })
                .collect(),
            channel: (-1.0, 1.0),
            neutral: 0.0,
            knob: boxed(knob),
            engaged: state.gear.name(),
            // A gear the gate stops the knob short of is asked for too.
            asked: cab.stopped.unwrap_or(controls.gear).name(),
            rpm: state.rpm / top,
            limit: engine.limit_rpm / top,
            four_wheel_drive: state.four_wheel_drive,
            low_range: state.low_range,
            front_key: bindings.vehicle.front_axle,
            range_key: bindings.vehicle.range,
            // The gate's own reason is said while the knob is held
            // against it, not after another gear has gone in.
            refusal: cab
                .refused
                .as_ref()
                .filter(|refused| {
                    cab.stopped.is_some() || refused.text != chassis.controls.gate.too_fast
                })
                .map(|refused| refused.text.clone()),
        }
    });
    // The readout shows from the driver's eyes as well as from outside
    // (Cody, after V6 and again after U1, which had followed the guide
    // and kept it to the view from outside).
    let strip = (interface.show_hud && interface.driving_readout).then(|| Strip {
        kmh: (state.speed.abs() * 3.6).round() as u32,
        gear: state.gear.name(),
        lights: cab.head,
        handbrake: controls.handbrake,
        four_wheel_drive: state.four_wheel_drive,
        low_range: state.low_range,
    });
    hud.set_if_neq(HudDrive { shifter, strip });
}
