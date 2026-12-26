/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A weapon instance and its action (handoff W4). The action
//! ([`super::action`]) is read from the instance (its chamber, and the
//! moving parts the data names for the hammer, the bolt and the rest),
//! worked, and written back, so that the model's parts follow it and
//! `WeaponPartMoved` tells of each. What is only of the moment (the
//! trigger held, the time since the last shot) is kept beside it in
//! [`Triggers`].

use std::collections::HashMap;

use avian3d::prelude::LinearVelocity;
use bevy::{ecs::system::SystemParam, prelude::*};

use super::{
    WeaponPartMoved,
    action::{self, Action, Bolt, Did, Hammer},
    aim::SightLine,
    ballistics::{
        Rules,
        cases::{Cases, Thrown},
        flight,
        world::{Bullets, BulletsFly, Launch},
    },
    held::HeldRifle,
    muzzle::Bore,
    wear::{self, Kept, WearSystems, WearTuning, Wearing},
};
use crate::inventory::{
    Definitions, Items, ammo,
    defs::{ActionDef, DefId, FireMode},
    fitting::{self, figures, group_moa},
    instance::{Chamber, Holder, ItemId, Known, Location},
    model::{Assembly, PlayCycle, PlayStroke, contacts},
};
use crate::weather::WeatherState;

/// The contact point the cases leave by (`items/weapons.ron`).
const PORT: &str = "ejection_port";

/// A hand does something to the action of a weapon. Only a weapon that
/// is up in somebody's hands is worked.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkAction {
    pub weapon: ItemId,
    pub ask: Ask,
}

/// A shot left a weapon. The bullet is already on its way
/// (`ballistics`); the flash, the recoil and the report hang on this
/// (W5, W7).
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct ShotFired {
    pub weapon: ItemId,
    /// The round's definition.
    pub load: DefId,
    /// Where the muzzle was, and the way the bullet left it.
    pub muzzle: Vec3,
    pub direction: Vec3,
    /// A suppressor is fitted.
    pub suppressed: bool,
    pub holder: Holder,
}

/// The hammer fell on an empty chamber.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DryFire {
    pub weapon: ItemId,
}

/// Something left the ejection port: a fired case, or a round that was
/// never fired (`live`), which lies on the ground as an item.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct CaseEjected {
    pub weapon: ItemId,
    pub load: DefId,
    pub live: bool,
    /// Where the port was; nothing for a weapon that is not shown.
    pub port: Option<Vec3>,
}

/// The bolt took a round into the chamber.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundChambered {
    pub weapon: ItemId,
    pub load: DefId,
}

/// The bolt was caught open on an empty magazine.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoltLockedBack {
    pub weapon: ItemId,
}

/// The bolt went forward off the catch.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoltReleased {
    pub weapon: ItemId,
}

/// What an action holds between calls that is not the weapon's own.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    trigger: bool,
    since: f32,
}

/// The trigger and the clock of every weapon that has been worked.
#[derive(Resource, Default, Debug)]
pub struct Triggers(HashMap<ItemId, Held>);

impl Triggers {
    /// Whether a weapon's trigger is held.
    #[cfg(test)]
    pub fn held(&self, weapon: ItemId) -> bool {
        self.0.get(&weapon).is_some_and(|held| held.trigger)
    }

    /// Lets go of what no longer exists.
    pub fn keep(&mut self, items: &Items) {
        self.0.retain(|weapon, _| items.get(*weapon).is_some());
    }
}

/// What a hand does to a weapon's action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Press,
    Release,
    /// The charging handle, pulled and let go.
    Charge,
    /// The same in two halves, as a take has them.
    PullBack,
    LetGo,
    /// The bolt catch.
    BoltRelease,
}

/// The parts of a weapon's tree its action works: each state as the
/// part it is on and its place among that part's states.
struct Parts<'a> {
    def: &'a ActionDef,
    hammer: Option<(ItemId, u8)>,
    trigger: Option<(ItemId, u8)>,
    bolt_catch: Option<(ItemId, u8)>,
    bolt: Option<(ItemId, u8)>,
    /// The magazine in the well.
    magazine: Option<ItemId>,
}

fn parts<'a>(items: &Items, defs: &'a Definitions, weapon: ItemId) -> Option<Parts<'a>> {
    let item = items.get(weapon)?;
    let base = defs.get(item.def);
    let def = base.weapon.as_ref()?.action.as_ref()?;
    let state =
        |id: &str| fitting::find_state(items, defs, weapon, id).map(|(part, at, _)| (part, at));
    let well = base.slots.iter().position(|slot| slot.id == def.magazine);
    Some(Parts {
        def,
        hammer: state(&def.hammer),
        trigger: state(&def.trigger),
        bolt_catch: state(&def.bolt_catch),
        bolt: state(&def.bolt),
        magazine: well.and_then(|slot| fitting::in_slot(items, weapon, slot as u8)),
    })
}

/// The magazine fitted to a weapon's well.
pub fn magazine(items: &Items, defs: &Definitions, weapon: ItemId) -> Option<ItemId> {
    parts(items, defs, weapon)?.magazine
}

/// A weapon's rate of fire, rounds a minute.
#[cfg(test)]
pub fn rate(items: &Items, defs: &Definitions, weapon: ItemId) -> Option<f32> {
    Some(parts(items, defs, weapon)?.def.rate_rpm)
}

fn value(items: &Items, state: Option<(ItemId, u8)>) -> u8 {
    state
        .and_then(|(part, at)| items.get(part)?.states.get(usize::from(at)).copied())
        .unwrap_or(0)
}

/// The action of a weapon as its instance and its parts have it.
pub fn read(
    items: &Items,
    defs: &Definitions,
    triggers: &Triggers,
    weapon: ItemId,
) -> Option<Action> {
    let parts = parts(items, defs, weapon)?;
    let held = triggers.0.get(&weapon).copied();
    let rest = Action::default();
    let bolt = if value(items, parts.bolt_catch) == 1 {
        Bolt::Locked
    } else if value(items, parts.bolt) == 1 {
        Bolt::Back
    } else {
        Bolt::Forward
    };
    Some(Action {
        chamber: items.get(weapon)?.chamber,
        bolt,
        hammer: if value(items, parts.hammer) == 1 {
            Hammer::Down
        } else {
            Hammer::Cocked
        },
        mode: fitting::fire_mode(items, defs, weapon).unwrap_or(FireMode::Safe),
        trigger: held.is_some_and(|held| held.trigger),
        since: held.map_or(rest.since, |held| held.since),
    })
}

/// Writes an action back: the chamber, the parts that stand for it, and
/// what is of the moment.
fn write(
    items: &mut Items,
    triggers: &mut Triggers,
    weapon: ItemId,
    parts: &Parts,
    action: &Action,
) {
    items.set_chamber(weapon, action.chamber);
    let put = |items: &mut Items, state: Option<(ItemId, u8)>, value: bool| {
        if let Some((part, at)) = state {
            fitting::put_state(items, part, at, u8::from(value));
        }
    };
    put(items, parts.hammer, action.hammer == Hammer::Down);
    put(items, parts.trigger, action.trigger);
    put(items, parts.bolt_catch, action.bolt == Bolt::Locked);
    put(items, parts.bolt, action.bolt != Bolt::Forward);
    triggers.0.insert(
        weapon,
        Held {
            trigger: action.trigger,
            since: action.since,
        },
    );
}

/// What is known of the chamber after the action has been worked by
/// hand: whoever charges a weapon or lets its bolt go sees what goes in.
fn seen(items: &mut Items, weapon: ItemId, did: &[Did]) {
    let looked = did.iter().any(|did| {
        matches!(
            did,
            Did::Chambered { .. } | Did::Ejected { .. } | Did::LockedBack | Did::Released
        )
    });
    if looked {
        items.set_known(
            weapon,
            Known::Counted {
                rounds: 0,
                since: 0,
            },
        );
    }
}

/// How many shots left in what an action did.
fn shots(did: &[Did]) -> u16 {
    did.iter()
        .filter(|did| matches!(did, Did::Fired { .. }))
        .count() as u16
}

/// What an action did leaves behind it in the weapon: the heat, the
/// wear and the fouling of its shots (`wear::fired`), and the wear of
/// the magazine a round was taken from.
fn after<'a>(
    items: &mut Items,
    defs: &Definitions,
    worn: &mut Wearing,
    weapon: ItemId,
    did: impl Iterator<Item = &'a Did>,
) {
    for did in did {
        match did {
            Did::Fired { load } => wear::fired(items, defs, worn, weapon, *load),
            Did::Chambered { .. } => wear::fed(items, defs, worn.tuning, weapon),
            _ => {}
        }
    }
}

/// The part for which a weapon will not fire (`wear::unfit`).
pub fn unfit(
    items: &Items,
    defs: &Definitions,
    tuning: &WearTuning,
    weapon: ItemId,
) -> Option<wear::Role> {
    wear::unfit(
        items,
        tuning,
        &wear::Fitted::of(items, defs, tuning, weapon),
    )
}

/// Does one thing to a weapon's action and says what came of it.
/// Nothing for what has no action.
pub fn work(
    items: &mut Items,
    defs: &Definitions,
    triggers: &mut Triggers,
    worn: &mut Wearing,
    weapon: ItemId,
    ask: Ask,
) -> Vec<Did> {
    let (Some(parts), Some(mut action)) = (
        parts(items, defs, weapon),
        read(items, defs, triggers, weapon),
    ) else {
        return Vec::new();
    };
    // With a barrel or an upper that is worn out the trigger is dead.
    if ask == Ask::Press && unfit(items, defs, worn.tuning, weapon).is_some() {
        return Vec::new();
    }
    let rate = parts.def.rate_rpm;
    let mut act = |feed: action::Feed| match ask {
        Ask::Press => action.press(feed, rate, &mut action::none),
        Ask::Release => {
            action.release();
            Vec::new()
        }
        Ask::Charge => action.charge(feed, &mut action::none),
        Ask::PullBack => action.pull_back(&mut action::none),
        Ask::LetGo => action.let_go(feed, &mut action::none),
        Ask::BoltRelease => action.bolt_release(feed, &mut action::none),
    };
    let did = match parts.magazine {
        Some(magazine) => items.feed(magazine, |rounds| act(Some(rounds))),
        None => None,
    }
    .unwrap_or_else(|| act(None));
    write(items, triggers, weapon, &parts, &action);
    if !matches!(ask, Ask::Press | Ask::Release) {
        seen(items, weapon, &did);
    }
    items.forget(weapon, shots(&did));
    after(items, defs, worn, weapon, did.iter());
    did
}

/// Lets time pass for a weapon's action: the shots of a held trigger,
/// each with the seconds into the step at which it left.
pub fn tick(
    items: &mut Items,
    defs: &Definitions,
    triggers: &mut Triggers,
    worn: &mut Wearing,
    weapon: ItemId,
    seconds: f32,
) -> Vec<(f32, Did)> {
    let (Some(parts), Some(mut action)) = (
        parts(items, defs, weapon),
        read(items, defs, triggers, weapon),
    ) else {
        return Vec::new();
    };
    // Worn out, it does not fire; only its clock runs.
    if unfit(items, defs, worn.tuning, weapon).is_some() {
        if let Some(held) = triggers.0.get_mut(&weapon) {
            held.since = (held.since + seconds).min(action::IDLE);
        }
        return Vec::new();
    }
    let rate = parts.def.rate_rpm;
    let before = action;
    let mut act = |feed: action::Feed| action.tick(seconds, feed, rate, &mut action::none);
    let did = match parts.magazine {
        Some(magazine) if before.trigger => items.feed(magazine, |rounds| act(Some(rounds))),
        _ => None,
    }
    .unwrap_or_else(|| act(None));
    // A step in which nothing happened changes nothing but the clock.
    if did.is_empty() {
        if let Some(held) = triggers.0.get_mut(&weapon) {
            held.since = action.since;
        }
    } else {
        write(items, triggers, weapon, &parts, &action);
        let did: Vec<Did> = did.iter().map(|(_, did)| *did).collect();
        items.forget(weapon, shots(&did));
        after(items, defs, worn, weapon, did.iter());
    }
    did
}

/// Lets a round chambered in a hot barrel fire by itself, by the chance
/// of it in `seconds` (handoff W6). It fires through the action, so the
/// next round is chambered behind it, in a barrel that is hotter still.
pub fn cook(
    items: &mut Items,
    defs: &Definitions,
    triggers: &mut Triggers,
    worn: &mut Wearing,
    weapon: ItemId,
    seconds: f32,
) -> Vec<Did> {
    let (Some(parts), Some(mut action)) = (
        parts(items, defs, weapon),
        read(items, defs, triggers, weapon),
    ) else {
        return Vec::new();
    };
    if action.bolt != Bolt::Forward || !matches!(action.chamber, Chamber::Live(_)) {
        return Vec::new();
    }
    let air = worn.air.temperature;
    let state = worn.kept.of(weapon, air);
    let chance = worn.tuning.heat.cook_chance(state.heat.barrel, seconds);
    if chance <= 0.0 || state.dice.roll() >= chance {
        return Vec::new();
    }
    let mut act = |feed: action::Feed| action.cook_off(feed, &mut action::none);
    let did = match parts.magazine {
        Some(magazine) => items.feed(magazine, |rounds| act(Some(rounds))),
        None => None,
    }
    .unwrap_or_else(|| act(None));
    write(items, triggers, weapon, &parts, &action);
    items.forget(weapon, shots(&did));
    after(items, defs, worn, weapon, did.iter());
    did
}

/// A weapon up in somebody's hands, as it is shown.
type Shown<'a> = (
    &'a HeldRifle,
    &'a GlobalTransform,
    &'a Assembly,
    Option<&'a Bore>,
    Option<&'a SightLine>,
);

/// Everything that is told of an action.
#[derive(SystemParam)]
pub struct Told<'w> {
    shot: MessageWriter<'w, ShotFired>,
    dry: MessageWriter<'w, DryFire>,
    case: MessageWriter<'w, CaseEjected>,
    chambered: MessageWriter<'w, RoundChambered>,
    locked: MessageWriter<'w, BoltLockedBack>,
    released: MessageWriter<'w, BoltReleased>,
    cycle: MessageWriter<'w, PlayCycle>,
    stroke: MessageWriter<'w, PlayStroke>,
    moved: MessageWriter<'w, WeaponPartMoved>,
}

/// The way a bullet of this speed leaves a weapon so that it crosses
/// the line of sight at the zero, in the weapon's own space; along the
/// bore for a weapon with no line of sight.
pub fn departure(
    rules: &Rules,
    bore: &Bore,
    line: Option<&SightLine>,
    zero_m: f32,
    bc_g7: f32,
    speed: f32,
) -> Vec3 {
    let along = (bore.muzzle - bore.pivot).normalize_or(Vec3::NEG_Z);
    line.and_then(|line| {
        flight::zeroed(
            &rules.sky(),
            bc_g7,
            speed,
            bore.muzzle,
            line.eye,
            line.along,
            zero_m,
        )
    })
    // A line of sight that looks nowhere near the bore is no zero.
    .filter(|way| way.dot(along) > 0.99)
    .unwrap_or(along)
}

/// Works the actions of the weapons in hand: what was asked of them,
/// and the shots of every held trigger, on the fixed step.
#[allow(clippy::too_many_arguments)]
fn run(
    time: Res<Time>,
    (defs, rules): (Res<Definitions>, Res<Rules>),
    mut items: ResMut<Items>,
    mut triggers: ResMut<Triggers>,
    mut asks: MessageReader<WorkAction>,
    rifles: Query<Shown>,
    shooters: Query<(Entity, &Holder, Option<&LinearVelocity>)>,
    (mut bullets, mut cases): (ResMut<Bullets>, ResMut<Cases>),
    (wear, mut kept, weather): (Res<WearTuning>, ResMut<Kept>, Option<Res<WeatherState>>),
    mut told: Told,
) {
    let dt = time.delta_secs();
    let asked: Vec<WorkAction> = asks.read().copied().collect();
    let held: Vec<ItemId> = triggers
        .0
        .iter()
        .filter(|(_, held)| held.trigger)
        .map(|(weapon, _)| *weapon)
        .collect();
    // The clocks run whether or not anything is held.
    for held in triggers.0.values_mut().filter(|held| !held.trigger) {
        held.since = (held.since + dt).min(10.0);
    }
    // The weapons hot enough for a chambered round to fire by itself.
    let hot = if wear.heat.cook_off {
        kept.hot(wear.heat.cook_per_s.0.0)
    } else {
        Vec::new()
    };
    if asked.is_empty() && held.is_empty() && hot.is_empty() {
        return;
    }
    let mut worn = Wearing {
        tuning: &wear,
        kept: kept.bypass_change_detection(),
        air: wear::air(weather.as_deref()),
    };
    // Nothing is marked as changed unless something happens.
    let store = items.bypass_change_detection();
    let mut changed = false;
    let raised = |store: &Items, weapon: ItemId| match store.get(weapon).map(|item| item.loc) {
        Some(Location::Raised(holder, _)) => Some(holder),
        _ => None,
    };
    let mut done: Vec<(ItemId, Holder, f32, Did)> = Vec::new();
    for WorkAction { weapon, ask } in asked {
        let Some(holder) = raised(store, weapon) else {
            continue;
        };
        // Charged with the bolt forward, the handle is seen to go.
        let forward = read(store, &defs, &triggers, weapon)
            .is_some_and(|action| action.bolt == Bolt::Forward);
        if ask == Ask::Charge && forward {
            let cycle = parts(store, &defs, weapon).and_then(|parts| {
                fitting::parts(store, &defs, weapon)
                    .into_iter()
                    .find_map(|part| {
                        let def = defs.get(store.get(part)?.def);
                        let index = def
                            .cycles()
                            .iter()
                            .position(|cycle| cycle.id == parts.def.charge)?;
                        Some((part, index as u8, def.cycles()[index].label.clone()))
                    })
            });
            if let Some((item, cycle, what)) = cycle {
                told.cycle.write(PlayCycle { item, cycle });
                told.moved.write(WeaponPartMoved {
                    weapon,
                    what,
                    to: "Cycled".to_owned(),
                });
            }
        }
        let did = work(store, &defs, &mut triggers, &mut worn, weapon, ask);
        changed = true;
        done.extend(did.into_iter().map(|did| (weapon, holder, 0.0, did)));
    }
    for weapon in held {
        let Some(holder) = raised(store, weapon) else {
            // Put away with the trigger held: it is let go.
            work(store, &defs, &mut triggers, &mut worn, weapon, Ask::Release);
            changed = true;
            continue;
        };
        let did = tick(store, &defs, &mut triggers, &mut worn, weapon, dt);
        changed |= !did.is_empty();
        done.extend(
            did.into_iter()
                .map(|(into, did)| (weapon, holder, into, did)),
        );
    }
    for weapon in hot {
        let did = cook(store, &defs, &mut triggers, &mut worn, weapon, dt);
        if did.is_empty() {
            continue;
        }
        changed = true;
        // In a slot or a pack the round is gone and the barrel hotter,
        // and that is all: nothing there shows a shot.
        if let Some(holder) = raised(store, weapon) {
            done.extend(did.into_iter().map(|did| (weapon, holder, dt, did)));
        }
    }
    for (weapon, holder, into, did) in done {
        let shown = rifles
            .iter()
            .find(|(held, ..)| held.weapon.is_some_and(|(shown, _)| shown == weapon));
        let shooter = shooters.iter().find(|(_, who, _)| **who == holder);
        match did {
            Did::Fired { load } => {
                let figures = figures(store, &defs, weapon);
                let Some(ammo) = defs.get(load).ammo.as_ref() else {
                    continue;
                };
                // What the weapon's heat and its barrel's wear make of
                // the shot.
                let shoots = wear::shoots(store, &defs, &wear, worn.kept, weapon);
                let speed = ammo.velocity_ms * figures.velocity_factor * shoots.speed;
                let Some((_, placed, _, Some(bore), line)) = shown else {
                    continue;
                };
                let own = departure(&rules, bore, line, figures.zero_m, ammo.bc_g7, speed);
                let sigma = flight::sigma(
                    group_moa(&figures, ammo.accuracy_moa) * shoots.group,
                    rules.group_share,
                );
                let (u, v) = bullets.rolls();
                let own = flight::scattered(own, sigma, u, v);
                let way = placed
                    .affine()
                    .transform_vector3(own)
                    .normalize_or(Vec3::NEG_Z);
                let muzzle = placed.transform_point(bore.muzzle);
                bullets.launch(
                    &defs,
                    Launch {
                        load,
                        muzzle,
                        way,
                        speed,
                        shooter: shooter.map(|(entity, ..)| entity),
                        lead: dt - into,
                    },
                );
                told.shot.write(ShotFired {
                    weapon,
                    load,
                    muzzle,
                    direction: way,
                    suppressed: figures.suppressed,
                    holder,
                });
                // The bolt is seen to go back and come forward.
                if let Some(parts) = parts(store, &defs, weapon)
                    && let Some((item, state)) = parts.bolt
                {
                    told.stroke.write(PlayStroke {
                        item,
                        state,
                        seconds: parts.def.stroke_seconds,
                    });
                }
            }
            Did::DryFire => {
                told.dry.write(DryFire { weapon });
            }
            Did::Ejected { load, live } => {
                let port = shown.and_then(|(_, placed, assembly, bore, _)| {
                    let reach = contacts(&assembly.spec, &defs)
                        .into_iter()
                        .find(|reach| reach.name == PORT)?;
                    let at = placed.affine() * reach.at;
                    let along = bore.map_or(Vec3::NEG_Z, |bore| {
                        (bore.muzzle - bore.pivot).normalize_or(Vec3::NEG_Z)
                    });
                    Some((
                        Vec3::from(at.translation),
                        at.transform_vector3(Vec3::Y).normalize_or(Vec3::X),
                        placed.rotation(),
                        -placed
                            .affine()
                            .transform_vector3(along)
                            .normalize_or(Vec3::NEG_Z),
                    ))
                });
                if live {
                    // It is not lost: it lies in front of whoever held it.
                    ammo::let_fall(store, &defs, holder, load, 1);
                    changed = true;
                } else if let Some((at, out, turned, back)) = port {
                    cases.throw(Thrown {
                        at: at + out * 0.01,
                        turned,
                        out,
                        back,
                        case: defs
                            .get(load)
                            .ammo
                            .as_ref()
                            .map(|ammo| ammo.case)
                            .unwrap_or_default(),
                        carried: shooter
                            .and_then(|(.., velocity)| velocity)
                            .map_or(Vec3::ZERO, |velocity| velocity.0),
                    });
                }
                told.case.write(CaseEjected {
                    weapon,
                    load,
                    live,
                    port: port.map(|(at, ..)| at),
                });
            }
            Did::Chambered { load } => {
                told.chambered.write(RoundChambered { weapon, load });
            }
            Did::LockedBack => {
                told.locked.write(BoltLockedBack { weapon });
            }
            Did::Released => {
                told.released.write(BoltReleased { weapon });
            }
            // W6 tells of these.
            Did::Faulted(..) => {}
        }
    }
    if changed {
        triggers.keep(store);
        worn.kept.keep(store);
        items.set_changed();
    }
}

pub(super) fn build(app: &mut App) {
    app.add_message::<WorkAction>()
        .add_message::<ShotFired>()
        .add_message::<DryFire>()
        .add_message::<CaseEjected>()
        .add_message::<RoundChambered>()
        .add_message::<BoltLockedBack>()
        .add_message::<BoltReleased>()
        .init_resource::<Triggers>()
        .add_systems(FixedUpdate, run.after(WearSystems).before(BulletsFly));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inventory::{
            defs::DefId,
            fitting::{Builds, assemble},
            instance::{Chamber, Location},
        },
        weapon::{heat::Air, wear::Fitted},
    };

    /// The air the bench is in, degrees C.
    const AIR: f32 = 9.0;

    struct Bench {
        items: Items,
        defs: Definitions,
        triggers: Triggers,
        wear: WearTuning,
        kept: Kept,
        rifle: ItemId,
        magazine: ItemId,
        ball: DefId,
        tracer: DefId,
    }

    impl Bench {
        /// The default build with thirty rounds in its magazine, the
        /// top five tracer, and nothing in the chamber.
        fn new() -> Self {
            Self::at(Location::World)
        }

        fn at(place: Location) -> Self {
            let defs = Definitions::from_repository();
            let builds = Builds::from_repository(&defs);
            let mut items = Items::default();
            let rifle = assemble(&mut items, &defs, &builds.0[0], place);
            let magazine = magazine(&items, &defs, rifle).unwrap();
            let ball = defs.find("AMMO_556X45_M855").unwrap();
            let tracer = defs.find("AMMO_556X45_M856").unwrap();
            items.fill_magazine(magazine, ball, 25);
            items.feed(magazine, |rounds| rounds.extend([tracer; 5]));
            Self {
                items,
                defs,
                triggers: Triggers::default(),
                wear: WearTuning::from_repository(),
                kept: Kept::default(),
                rifle,
                magazine,
                ball,
                tracer,
            }
        }

        fn ask(&mut self, ask: Ask) -> Vec<Did> {
            let mut worn = Wearing {
                tuning: &self.wear,
                kept: &mut self.kept,
                air: Air::still(AIR),
            };
            work(
                &mut self.items,
                &self.defs,
                &mut self.triggers,
                &mut worn,
                self.rifle,
                ask,
            )
        }

        fn tick(&mut self, seconds: f32) -> Vec<Did> {
            let mut worn = Wearing {
                tuning: &self.wear,
                kept: &mut self.kept,
                air: Air::still(AIR),
            };
            tick(
                &mut self.items,
                &self.defs,
                &mut self.triggers,
                &mut worn,
                self.rifle,
                seconds,
            )
            .into_iter()
            .map(|(_, did)| did)
            .collect()
        }

        fn cook(&mut self, seconds: f32) -> Vec<Did> {
            let mut worn = Wearing {
                tuning: &self.wear,
                kept: &mut self.kept,
                air: Air::still(AIR),
            };
            cook(
                &mut self.items,
                &self.defs,
                &mut self.triggers,
                &mut worn,
                self.rifle,
                seconds,
            )
        }

        fn barrel(&self) -> f32 {
            self.kept
                .get(self.rifle)
                .map_or(AIR, |worn| worn.heat.barrel)
        }

        fn selector(&mut self, value: u8) {
            assert!(fitting::preset(
                &mut self.items,
                &self.defs,
                self.rifle,
                "selector",
                value
            ));
        }

        fn state(&self, id: &str) -> u8 {
            fitting::find_state(&self.items, &self.defs, self.rifle, id)
                .unwrap()
                .2
        }

        fn left(&self) -> usize {
            self.items.get(self.magazine).unwrap().rounds.len()
        }

        fn chamber(&self) -> Chamber {
            self.items.get(self.rifle).unwrap().chamber
        }

        fn fired(did: &[Did]) -> usize {
            did.iter()
                .filter(|did| matches!(did, Did::Fired { .. }))
                .count()
        }
    }

    /// A rifle as it is made: on Safe, hammer cocked, bolt forward,
    /// chamber empty. Charged, the top round is in the chamber and the
    /// charge is told of the bolt's part.
    #[test]
    fn a_new_rifle_is_charged() {
        let mut bench = Bench::new();
        let action = read(&bench.items, &bench.defs, &bench.triggers, bench.rifle).unwrap();
        assert_eq!(action, Action::default());
        assert_eq!(rate(&bench.items, &bench.defs, bench.rifle), Some(700.0));
        // On Safe the trigger does nothing, not even a click.
        assert!(bench.ask(Ask::Press).is_empty());
        bench.ask(Ask::Release);
        assert_eq!(
            bench.ask(Ask::Charge),
            [Did::Chambered { load: bench.tracer }]
        );
        assert_eq!(
            (bench.chamber(), bench.left()),
            (Chamber::Live(bench.tracer), 29)
        );
        assert_eq!(
            bench.items.get(bench.rifle).unwrap().known,
            Known::Counted {
                rounds: 0,
                since: 0
            }
        );
        // Charged again, the live round comes out as a live round.
        let did = bench.ask(Ask::Charge);
        assert_eq!(
            did[0],
            Did::Ejected {
                load: bench.tracer,
                live: true
            }
        );
        assert_eq!(bench.left(), 28);
    }

    /// Semi through the instance: a shot a press; the parts follow (the
    /// trigger while it is held); the magazine's count is lost track of
    /// a round at a time.
    #[test]
    fn semi_through_the_parts() {
        let mut bench = Bench::new();
        bench.selector(1);
        bench.ask(Ask::Charge);
        bench.items.moved.clear();
        let did = bench.ask(Ask::Press);
        assert_eq!(Bench::fired(&did), 1);
        assert_eq!((bench.state("trigger"), bench.state("hammer")), (1, 0));
        assert!(bench.triggers.held(bench.rifle));
        // Told once: the trigger went back.
        assert_eq!(bench.items.moved.len(), 1);
        assert!(bench.tick(0.5).is_empty());
        bench.ask(Ask::Release);
        assert_eq!(bench.state("trigger"), 0);
        assert_eq!(
            (bench.chamber(), bench.left()),
            (Chamber::Live(bench.tracer), 28)
        );
        assert_eq!(
            bench.items.get(bench.magazine).unwrap().known,
            Known::Counted {
                rounds: 25,
                since: 2
            }
        );
    }

    /// Auto to the last round: thirty shots, tracer first, then the bolt
    /// is on the catch and the parts show it; a fresh magazine's worth
    /// and the catch, and it fires again.
    #[test]
    fn auto_runs_dry_and_locks_back() {
        let mut bench = Bench::new();
        bench.selector(2);
        bench.ask(Ask::Charge);
        let mut did = bench.ask(Ask::Press);
        for _ in 0..(64 * 4) {
            did.extend(bench.tick(1.0 / 64.0));
        }
        let loads: Vec<DefId> = did
            .iter()
            .filter_map(|did| match did {
                Did::Fired { load } => Some(*load),
                _ => None,
            })
            .collect();
        assert_eq!(loads.len(), 30);
        assert!(loads[..5].iter().all(|load| *load == bench.tracer));
        assert!(loads[5..].iter().all(|load| *load == bench.ball));
        assert_eq!(did.last(), Some(&Did::LockedBack));
        assert_eq!((bench.chamber(), bench.left()), (Chamber::Empty, 0));
        assert_eq!(
            (
                bench.state("bolt_catch"),
                bench.state("bolt"),
                bench.state("hammer")
            ),
            (1, 1, 0)
        );
        // Still held on a locked bolt: nothing, however long.
        assert!(bench.tick(2.0).is_empty());
        bench.ask(Ask::Release);
        assert!(
            bench.ask(Ask::BoltRelease).is_empty(),
            "the follower holds the catch"
        );
        bench.items.fill_magazine(bench.magazine, bench.ball, 3);
        let did = bench.ask(Ask::BoltRelease);
        assert_eq!(did, [Did::Chambered { load: bench.ball }, Did::Released]);
        assert_eq!((bench.state("bolt_catch"), bench.state("bolt")), (0, 0));
        let mut did = bench.ask(Ask::Press);
        for _ in 0..64 {
            did.extend(bench.tick(1.0 / 64.0));
        }
        assert_eq!(Bench::fired(&did), 3);
    }

    /// Without a magazine the chambered round fires and the bolt closes
    /// on nothing; the next press clicks and the hammer's part falls.
    #[test]
    fn no_magazine_one_shot_and_a_click() {
        let mut bench = Bench::new();
        bench.selector(1);
        bench.ask(Ask::Charge);
        fitting::remove(&mut bench.items, bench.magazine).unwrap();
        assert_eq!(magazine(&bench.items, &bench.defs, bench.rifle), None);
        assert_eq!(Bench::fired(&bench.ask(Ask::Press)), 1);
        bench.ask(Ask::Release);
        bench.tick(0.5);
        assert_eq!(bench.ask(Ask::Press), [Did::DryFire]);
        assert_eq!(bench.state("hammer"), 1);
        bench.ask(Ask::Release);
        bench.ask(Ask::Charge);
        assert_eq!(bench.state("hammer"), 0);
        // The loose magazine kept what it had.
        assert_eq!(bench.left(), 29);
    }

    /// A magazine on Auto heats the barrel by about five degrees a
    /// shot, the same at any step; nothing but a shot heats it.
    #[test]
    fn firing_heats_the_barrel() {
        let mut after = Vec::new();
        for hertz in [30.0_f32, 64.0, 144.0] {
            let mut bench = Bench::new();
            bench.selector(2);
            bench.ask(Ask::Charge);
            assert_eq!(bench.barrel(), AIR, "charging heats nothing");
            let mut fired = Bench::fired(&bench.ask(Ask::Press));
            for _ in 0..(hertz as usize * 4) {
                fired += Bench::fired(&bench.tick(1.0 / hertz));
            }
            assert_eq!(fired, 30);
            after.push(bench.barrel());
        }
        // Thirty shots of M855 and M856, 5.17 degrees each.
        assert!((after[1] - AIR - 30.0 * 5.17).abs() < 0.5, "{after:?}");
        assert!(after.iter().all(|heat| (heat - after[1]).abs() < 1e-3));
    }

    /// A round left chambered in a very hot barrel fires by itself in
    /// time, the action cycles and the barrel is hotter for it; with
    /// cook-off turned off in the data it never does; and the same
    /// weapon does the same again.
    #[test]
    fn a_hot_barrel_cooks_a_round_off() {
        let run = |cook_off: bool| {
            let mut bench = Bench::new();
            bench.wear.heat.cook_off = cook_off;
            bench.ask(Ask::Charge);
            bench.kept.of(bench.rifle, AIR).heat.barrel = 480.0;
            let mut went = Vec::new();
            for step in 0..(64 * 600) {
                let did = bench.cook(1.0 / 64.0);
                if Bench::fired(&did) > 0 {
                    assert!(matches!(
                        did.last(),
                        Some(Did::Chambered { .. } | Did::LockedBack)
                    ));
                    went.push(step);
                }
            }
            (went, bench.left(), bench.barrel())
        };
        let (went, left, barrel) = run(true);
        // On Safe, nobody near the trigger: it ran away to the last
        // round all the same, each shot making the next likelier.
        assert_eq!((went.len(), left), (30, 0), "{went:?}");
        assert!(barrel > 480.0 + 29.0 * 5.0, "{barrel}");
        assert_eq!(run(true).0, went, "the same weapon, the same again");
        let (went, left, barrel) = run(false);
        assert!(went.is_empty() && left == 29 && barrel == 480.0);
        // Under the threshold nothing is even drawn.
        let mut bench = Bench::new();
        bench.ask(Ask::Charge);
        bench.kept.of(bench.rifle, AIR).heat.barrel = 349.0;
        let dice = bench.kept.get(bench.rifle).unwrap().dice;
        for _ in 0..640 {
            assert!(bench.cook(1.0 / 64.0).is_empty());
        }
        assert_eq!(bench.kept.get(bench.rifle).unwrap().dice, dice);
    }

    /// Firing wears the barrel, the upper and the magazine and fouls
    /// the rifle; with the barrel worn out the trigger is dead, held or
    /// pressed, and the round stays where it is.
    #[test]
    fn firing_wears_and_a_worn_out_barrel_does_not_fire() {
        let mut bench = Bench::new();
        bench.selector(2);
        bench.ask(Ask::Charge);
        let fitted = Fitted::of(&bench.items, &bench.defs, &bench.wear, bench.rifle);
        let lost = |bench: &Bench, part: Option<ItemId>| {
            100.0 - bench.items.get(part.unwrap()).unwrap().condition
        };
        let mut fired = Bench::fired(&bench.ask(Ask::Press));
        for _ in 0..16 {
            fired += Bench::fired(&bench.tick(1.0 / 64.0));
        }
        assert_eq!(fired, 3);
        assert!((lost(&bench, fitted.barrel) - 3.0 * 0.004).abs() < 1e-4);
        assert!((lost(&bench, fitted.upper) - 3.0 * 0.003).abs() < 1e-4);
        // The round charged in and one behind each shot.
        assert!((lost(&bench, fitted.magazine) - 4.0 * 0.002).abs() < 1e-4);
        let fouling = bench.kept.get(bench.rifle).unwrap().fouling;
        assert!((fouling - 3.0 * 0.0012).abs() < 1e-6);
        // Worn out under a held trigger: it stops.
        bench.items.set_condition(fitted.barrel.unwrap(), 4.0);
        let left = bench.left();
        for _ in 0..64 {
            assert!(bench.tick(1.0 / 64.0).is_empty());
        }
        bench.ask(Ask::Release);
        assert!(bench.ask(Ask::Press).is_empty());
        bench.ask(Ask::Release);
        assert_eq!(bench.left(), left);
        assert!(matches!(bench.chamber(), Chamber::Live(_)));
        assert_eq!(
            unfit(&bench.items, &bench.defs, &bench.wear, bench.rifle),
            Some(wear::Role::Barrel)
        );
        // Repaired, it fires.
        bench.items.set_condition(fitted.barrel.unwrap(), 100.0);
        assert_eq!(Bench::fired(&bench.ask(Ask::Press)), 1);
    }

    /// The shot that takes the barrel to 700 degrees ruins it.
    #[test]
    fn a_barrel_at_700_degrees_is_ruined() {
        let mut bench = Bench::new();
        bench.selector(1);
        bench.ask(Ask::Charge);
        let barrel = Fitted::of(&bench.items, &bench.defs, &bench.wear, bench.rifle)
            .barrel
            .unwrap();
        let condition = |bench: &Bench| bench.items.get(barrel).unwrap().condition;
        bench.kept.of(bench.rifle, AIR).heat.barrel = 690.5;
        assert_eq!(Bench::fired(&bench.ask(Ask::Press)), 1);
        // Worn by the one hot shot, and no more than that.
        assert!(condition(&bench) > 99.9, "{}", bench.barrel());
        bench.ask(Ask::Release);
        bench.tick(0.5);
        assert_eq!(Bench::fired(&bench.ask(Ask::Press)), 1);
        assert!(bench.barrel() >= 700.0);
        assert_eq!(condition(&bench), 0.0);
    }

    /// The whole of it in an app: a rifle up in somebody's hands is
    /// charged and fired, and the bullet is in the air from its muzzle
    /// along its bore, a case is thrown, and each thing is told; a
    /// live round charged out lies on the ground.
    #[test]
    fn a_shot_from_a_held_rifle() {
        use std::time::Duration;

        use avian3d::prelude::*;
        use bevy::{mesh::MeshPlugin, time::TimeUpdateStrategy};

        use crate::{
            inventory::{instance::WeaponSlot, model::Spec, model::assembly},
            physics::FIXED_HZ,
            weapon::ballistics::{self, cases::SpentCase},
        };

        let holder = Holder(1);
        let slot = WeaponSlot::Sling;
        let mut bench = Bench::at(Location::Slung(holder, slot));
        bench.selector(1);
        assert_eq!(bench.items.raise(holder, slot), Some(bench.rifle));
        let spec = Spec::of(&bench.items, &bench.defs, bench.rifle);
        let bore = Bore::of(&spec, &bench.defs).unwrap();
        let (rifle, tracer, ball) = (bench.rifle, bench.tracer, bench.ball);

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            MeshPlugin,
            bevy::world_serialization::WorldSerializationPlugin,
            PhysicsPlugins::default(),
        ))
        .insert_resource(Time::<Fixed>::from_hz(FIXED_HZ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
            1.0 / FIXED_HZ,
        )))
        .insert_resource(ballistics::Rules::from_repository())
        .insert_resource(crate::character::health::HealthRules::from_repository())
        .insert_resource(bench.defs)
        .insert_resource(bench.items)
        .insert_resource(bench.wear)
        .init_resource::<Kept>()
        .add_message::<PlayCycle>()
        .add_message::<PlayStroke>()
        .add_message::<WeaponPartMoved>();
        ballistics::world::build(&mut app);
        ballistics::cases::build(&mut app);
        build(&mut app);
        app.finish();
        app.cleanup();
        // Shoulder high, pointing east (the rifle's -Z turned to +X).
        let placed = Transform::from_xyz(10.0, 1.4, 5.0)
            .with_rotation(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2));
        let shooter = app.world_mut().spawn((holder, Transform::default())).id();
        app.world_mut().spawn((
            HeldRifle {
                holder: shooter,
                weapon: Some((rifle, slot)),
                up: 1.0,
            },
            assembly(spec, Some(rifle), placed),
            bore,
        ));
        app.update();
        let ask = |app: &mut App, ask: Ask| {
            app.world_mut()
                .write_message(WorkAction { weapon: rifle, ask });
            app.update();
        };
        fn told<M: Message>(app: &mut App) -> Vec<M> {
            app.world_mut()
                .resource_mut::<Messages<M>>()
                .drain()
                .collect()
        }
        ask(&mut app, Ask::Charge);
        assert_eq!(
            told::<RoundChambered>(&mut app),
            [RoundChambered {
                weapon: rifle,
                load: tracer
            }]
        );
        assert_eq!(
            told::<PlayCycle>(&mut app).len(),
            1,
            "the handle is seen to go"
        );
        // Charged again: the live round lies on the ground, no case.
        ask(&mut app, Ask::Charge);
        let out = told::<CaseEjected>(&mut app);
        assert_eq!(out.len(), 1);
        assert!(out[0].live && out[0].load == tracer && out[0].port.is_some());
        {
            let items = app.world().resource::<Items>();
            assert_eq!(items.drops.len(), 1);
            let fallen = items.get(items.drops[0].0).unwrap();
            assert_eq!(
                (fallen.def, fallen.count, items.drops[0].1),
                (tracer, 1, holder)
            );
        }
        // The next round went in behind it.
        assert_eq!(told::<RoundChambered>(&mut app).len(), 1);
        // Fired: one bullet from the muzzle, eastward along the bore.
        ask(&mut app, Ask::Press);
        let shots = told::<ShotFired>(&mut app);
        assert_eq!(shots.len(), 1);
        let shot = shots[0];
        assert_eq!(
            (shot.weapon, shot.load, shot.holder),
            (rifle, tracer, holder)
        );
        assert!(!shot.suppressed, "the default build has no suppressor on");
        let muzzle = placed.transform_point(bore.muzzle);
        assert!(
            shot.muzzle.distance(muzzle) < 1e-4,
            "{} against {muzzle}",
            shot.muzzle
        );
        assert!(shot.muzzle.x > 10.3, "the muzzle is ahead of the receiver");
        // Within the group and the zero's lift of the bore: half a degree.
        assert!(shot.direction.dot(Vec3::X) > 0.9999, "{}", shot.direction);
        assert_eq!(
            told::<PlayStroke>(&mut app).len(),
            1,
            "the bolt is seen to go"
        );
        let cases = told::<CaseEjected>(&mut app);
        assert!(cases.len() == 1 && !cases[0].live);
        // To the rifle's right, which is south of a rifle pointing east.
        assert!(cases[0].port.unwrap().z > 5.0);
        assert_eq!(told::<RoundChambered>(&mut app).len(), 1);
        {
            let world = app.world_mut();
            let bullets = world.resource::<ballistics::world::Bullets>();
            let flying: Vec<_> = bullets.flying().collect();
            assert_eq!(flying.len(), 1);
            // The load's listed speed, 0.895 of it from this barrel, and
            // a step's worth of air since.
            let speed = flying[0].velocity.length();
            let left = flying[0].round.listed_ms * 0.895;
            assert!(speed < left && speed > left - 30.0, "{speed} of {left}");
            assert!(flying[0].at.x > 10.0 + 12.0 && flying[0].shooter == Some(shooter));
            assert_eq!(flying[0].round.load, tracer);
            assert_eq!(world.query::<&SpentCase>().iter(world).count(), 1);
        }
        // Held on Semi: nothing more. Let go and put away with the
        // trigger held on Auto: it is let go.
        for _ in 0..30 {
            app.update();
            assert!(told::<ShotFired>(&mut app).is_empty());
        }
        ask(&mut app, Ask::Release);
        app.world_mut()
            .resource_scope(|world, mut items: Mut<Items>| {
                let defs = world.resource::<Definitions>();
                assert!(fitting::preset(&mut items, defs, rifle, "selector", 2));
            });
        ask(&mut app, Ask::Press);
        let mut burst = told::<ShotFired>(&mut app);
        for _ in 0..12 {
            app.update();
            burst.extend(told::<ShotFired>(&mut app));
        }
        // A fifth of a second at 700 a minute: the first and two more.
        assert_eq!(burst.len(), 3, "{burst:?}");
        assert!(
            burst
                .iter()
                .skip(2)
                .all(|shot| shot.load == tracer || shot.load == ball)
        );
        assert!(
            app.world_mut()
                .resource_mut::<Items>()
                .sling(holder)
                .is_some()
        );
        for _ in 0..30 {
            app.update();
            assert!(told::<ShotFired>(&mut app).is_empty());
        }
        assert!(!app.world().resource::<Triggers>().held(rifle));
    }
}
