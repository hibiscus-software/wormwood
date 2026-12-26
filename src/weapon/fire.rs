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
    action::{self, Action, Bolt, Did, Hammer, Malfunction, Step},
    aim::SightLine,
    ballistics::{
        Rules,
        cases::{Cases, Thrown},
        flight,
        world::{Bullets, BulletsFly, Launch},
    },
    faults::{Draw, Odds, StoppageCleared, WeaponStopped, WeaponUnfit},
    held::HeldRifle,
    muzzle::Bore,
    wear::{self, Fitted, Kept, WearSystems, WearTuning, Wearing},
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
pub const PORT: &str = "ejection_port";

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
    /// What has stopped it, and the rounds a double feed wedged.
    stopped: Option<Malfunction>,
    jam: [Option<DefId>; 2],
}

/// The trigger, the clock and the stoppage of every weapon that has
/// been worked.
#[derive(Resource, Default, Debug)]
pub struct Triggers(HashMap<ItemId, Held>);

impl Triggers {
    /// Whether a weapon's trigger is held.
    #[cfg(test)]
    pub fn held(&self, weapon: ItemId) -> bool {
        self.0.get(&weapon).is_some_and(|held| held.trigger)
    }

    /// What has stopped a weapon.
    pub fn stopped(&self, weapon: ItemId) -> Option<Malfunction> {
        self.0.get(&weapon).and_then(|held| held.stopped)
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
    read_from(items, defs, triggers, weapon, &parts(items, defs, weapon)?)
}

/// The same, of a weapon whose parts are known.
fn read_from(
    items: &Items,
    defs: &Definitions,
    triggers: &Triggers,
    weapon: ItemId,
    parts: &Parts,
) -> Option<Action> {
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
        stopped: held.and_then(|held| held.stopped),
        jam: held.map_or(rest.jam, |held| held.jam),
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
            stopped: action.stopped,
            jam: action.jam,
        },
    );
}

/// What is known of the chamber after the action has been worked by
/// hand: whoever charges a weapon or lets its bolt go sees what goes in.
fn seen(items: &mut Items, weapon: ItemId, did: &[Did]) {
    let looked = did.iter().any(|did| {
        matches!(
            did,
            Did::Chambered { .. }
                | Did::Ejected { .. }
                | Did::Dud { .. }
                | Did::LockedBack
                | Did::Released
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
/// wear and the fouling of its shots (`wear::fired`), the wear of the
/// magazine a round was taken from, and what is remembered of its
/// stoppages.
fn after<'a>(
    items: &mut Items,
    defs: &Definitions,
    worn: &mut Wearing,
    weapon: ItemId,
    did: impl Iterator<Item = &'a Did>,
) {
    for did in did {
        match did {
            Did::Fired { load } => {
                wear::fired(items, defs, worn, weapon, *load);
                worn.kept.of(weapon, worn.air.temperature).shots += 1;
            }
            Did::Chambered { .. } => wear::fed(items, defs, worn.tuning, weapon),
            Did::Faulted(_, kind) => worn.kept.of(weapon, worn.air.temperature).stopped(*kind),
            Did::Cleared(_) => worn.kept.of(weapon, worn.air.temperature).cleared(),
            _ => {}
        }
    }
}

/// Keeps what the cooling needs of an action as it was left: whether
/// the bolt is on the catch.
fn left(worn: &mut Wearing, weapon: ItemId, action: &Action) {
    let open = action.bolt == Bolt::Locked;
    // Nothing is kept of a weapon only because it was handled.
    if let Some(kept) = worn.kept.get_mut(weapon) {
        kept.open = open;
    }
}

/// The part for which a weapon will not fire (`wear::unfit`).
pub fn unfit(
    items: &Items,
    defs: &Definitions,
    tuning: &WearTuning,
    weapon: ItemId,
) -> Option<wear::Role> {
    wear::unfit(items, tuning, &Fitted::of(items, defs, tuning, weapon))
}

/// The chances of each stoppage on a weapon's next shot, as it stands
/// (`faults::FaultTuning::odds`).
pub fn odds(
    items: &Items,
    defs: &Definitions,
    tuning: &WearTuning,
    kept: &Kept,
    weapon: ItemId,
) -> Odds {
    let fitted = Fitted::of(items, defs, tuning, weapon);
    let chamber = items.get(weapon).map(|item| item.chamber);
    odds_of(items, defs, tuning, kept, (weapon, &fitted), chamber)
}

fn odds_of(
    items: &Items,
    defs: &Definitions,
    tuning: &WearTuning,
    kept: &Kept,
    (weapon, fitted): (ItemId, &Fitted),
    chamber: Option<Chamber>,
) -> Odds {
    let mut state = wear::state(items, kept, fitted, weapon);
    if let Some(Chamber::Live(load)) = chamber {
        state.load = tuning.load_stoppage(defs, load);
    }
    tuning.faults.odds(&state)
}

/// How an action is to be worked.
enum Way {
    Ask(Ask),
    /// Time passes.
    Tick(f32),
    /// The chambered round fires by itself.
    CookOff,
}

/// Works an action with the magazine in the well as its feed and the
/// weapon's own chances as its faults (`faults::Draw`), and says what
/// it did, each with the seconds into the step at which it happened.
fn act(
    items: &mut Items,
    defs: &Definitions,
    worn: &mut Wearing,
    (weapon, parts, fitted): (ItemId, &Parts, &Fitted),
    action: &mut Action,
    way: Way,
) -> Vec<(f32, Did)> {
    let tuning = worn.tuning;
    let odds = odds_of(
        items,
        defs,
        tuning,
        worn.kept,
        (weapon, fitted),
        Some(action.chamber),
    );
    let dud = |load: DefId| tuning.dud(defs, load);
    let dependable = worn.kept.dependable;
    let kept = worn.kept.of(weapon, worn.air.temperature);
    let mut draw = Draw {
        odds: &odds,
        dice: &mut kept.dice,
        force: &mut kept.force,
        retried: &mut kept.retried,
        // A hand on the handle brings on nothing new.
        firing: matches!(way, Way::Ask(Ask::Press) | Way::Tick(_) | Way::CookOff),
        dependable,
        dud: &dud,
    };
    let mut faults = |step: Step, action: &Action| draw.ask(step, action);
    let rate = parts.def.rate_rpm;
    let at_once = |did: Vec<Did>| did.into_iter().map(|did| (0.0, did)).collect();
    let mut act = |feed: action::Feed| match way {
        Way::Ask(Ask::Press) => at_once(action.press(feed, rate, &mut faults)),
        Way::Ask(Ask::Release) => {
            action.release();
            Vec::new()
        }
        Way::Ask(Ask::Charge) => at_once(action.charge(feed, &mut faults)),
        Way::Ask(Ask::PullBack) => at_once(action.pull_back(feed, &mut faults)),
        Way::Ask(Ask::LetGo) => at_once(action.let_go(feed, &mut faults)),
        Way::Ask(Ask::BoltRelease) => at_once(action.bolt_release(feed, &mut faults)),
        Way::Tick(seconds) => action.tick(seconds, feed, rate, &mut faults),
        Way::CookOff => at_once(action.cook_off(feed, &mut faults)),
    };
    match parts.magazine {
        Some(magazine) => items.feed(magazine, |rounds| act(Some(rounds))),
        None => None,
    }
    .unwrap_or_else(|| act(None))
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
    let Some(parts) = parts(items, defs, weapon) else {
        return Vec::new();
    };
    let Some(mut action) = read_from(items, defs, triggers, weapon, &parts) else {
        return Vec::new();
    };
    let fitted = Fitted::of(items, defs, worn.tuning, weapon);
    // With a barrel or an upper that is worn out the trigger is dead.
    if ask == Ask::Press && wear::unfit(items, worn.tuning, &fitted).is_some() {
        return Vec::new();
    }
    let did: Vec<Did> = act(
        items,
        defs,
        worn,
        (weapon, &parts, &fitted),
        &mut action,
        Way::Ask(ask),
    )
    .into_iter()
    .map(|(_, did)| did)
    .collect();
    write(items, triggers, weapon, &parts, &action);
    left(worn, weapon, &action);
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
    let Some(parts) = parts(items, defs, weapon) else {
        return Vec::new();
    };
    let Some(mut action) = read_from(items, defs, triggers, weapon, &parts) else {
        return Vec::new();
    };
    // With no shot due, and worn out, only its clock runs.
    let fitted = action
        .due(seconds, parts.def.rate_rpm)
        .then(|| Fitted::of(items, defs, worn.tuning, weapon))
        .filter(|fitted| wear::unfit(items, worn.tuning, fitted).is_none());
    let Some(fitted) = fitted else {
        if let Some(held) = triggers.0.get_mut(&weapon) {
            held.since = (held.since + seconds).min(action::IDLE);
        }
        return Vec::new();
    };
    let did = act(
        items,
        defs,
        worn,
        (weapon, &parts, &fitted),
        &mut action,
        Way::Tick(seconds),
    );
    // A step in which nothing happened changes nothing but the clock.
    if did.is_empty() {
        if let Some(held) = triggers.0.get_mut(&weapon) {
            held.since = action.since;
        }
    } else {
        write(items, triggers, weapon, &parts, &action);
        left(worn, weapon, &action);
        let did: Vec<Did> = did.iter().map(|(_, did)| *did).collect();
        items.forget(weapon, shots(&did));
        after(items, defs, worn, weapon, did.iter());
    }
    did
}

/// Lets a round chambered in a hot barrel fire by itself, by the chance
/// of it in `seconds` (handoff W6). It fires through the action, so the
/// next round is chambered behind it, in a barrel that is hotter still,
/// and it may stop the rifle as any shot may.
pub fn cook(
    items: &mut Items,
    defs: &Definitions,
    triggers: &mut Triggers,
    worn: &mut Wearing,
    weapon: ItemId,
    seconds: f32,
) -> Vec<Did> {
    // The draw first: it is nearly always no, and costs nothing.
    let air = worn.air.temperature;
    let state = worn.kept.of(weapon, air);
    let chance = worn.tuning.heat.cook_chance(state.heat.barrel, seconds);
    if chance <= 0.0 || state.dice.roll() >= chance {
        return Vec::new();
    }
    let Some(parts) = parts(items, defs, weapon) else {
        return Vec::new();
    };
    let Some(mut action) = read_from(items, defs, triggers, weapon, &parts) else {
        return Vec::new();
    };
    if action.stopped.is_some()
        || action.bolt != Bolt::Forward
        || !matches!(action.chamber, Chamber::Live(_))
    {
        return Vec::new();
    }
    let fitted = Fitted::of(items, defs, worn.tuning, weapon);
    let did: Vec<Did> = act(
        items,
        defs,
        worn,
        (weapon, &parts, &fitted),
        &mut action,
        Way::CookOff,
    )
    .into_iter()
    .map(|(_, did)| did)
    .collect();
    write(items, triggers, weapon, &parts, &action);
    left(worn, weapon, &action);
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
    stopped: MessageWriter<'w, WeaponStopped>,
    cleared: MessageWriter<'w, StoppageCleared>,
    unfit: MessageWriter<'w, WeaponUnfit>,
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
        // A press on a weapon that will not fire says why.
        if ask == Ask::Press && !triggers.0.get(&weapon).is_some_and(|held| held.trigger) {
            if let Some(part) = unfit(store, &defs, &wear, weapon) {
                told.unfit.write(WeaponUnfit { weapon, part });
            } else if let Some(kind) = triggers.stopped(weapon) {
                told.stopped.write(WeaponStopped {
                    weapon,
                    kind,
                    again: true,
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
        // A dud leaves the port as a case does: it is no round any more.
        let did = match did {
            Did::Dud { load } => Did::Ejected { load, live: false },
            did => did,
        };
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
            Did::Faulted(_, kind) => {
                told.stopped.write(WeaponStopped {
                    weapon,
                    kind,
                    again: false,
                });
            }
            Did::Stuck(kind) => {
                told.stopped.write(WeaponStopped {
                    weapon,
                    kind,
                    again: true,
                });
            }
            Did::Cleared(kind) => {
                told.cleared.write(StoppageCleared { weapon, kind });
            }
            Did::Dud { .. } => {}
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
        weapon::heat::Air,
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
                kept: Kept::dependable(),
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

    /// A stoppage on the weapon itself: forced, it is kept between
    /// calls and through the parts (the bolt's state is back for a
    /// stovepipe, which the model then shows part open), the trigger is
    /// dead, the handle clears it, it is remembered, and nothing of the
    /// kind happens to a rifle that is only charged by hand.
    #[test]
    fn a_stoppage_stays_on_the_weapon_until_it_is_cleared() {
        use crate::weapon::{faults, stuck};
        let mut bench = Bench::new();
        bench.selector(1);
        bench.ask(Ask::Charge);
        let left = bench.left();
        let kind = Malfunction::Stovepipe;
        bench.kept.of(bench.rifle, AIR).force = Some(kind);
        // Forced, not drawn: a charge by hand does not set it off.
        assert!(
            !bench
                .ask(Ask::Charge)
                .iter()
                .any(|did| matches!(did, Did::Faulted(..)))
        );
        let did = bench.ask(Ask::Press);
        assert_eq!(did.last(), Some(&Did::Faulted(Step::Eject, kind)));
        bench.ask(Ask::Release);
        assert_eq!(bench.triggers.stopped(bench.rifle), Some(kind));
        assert_eq!(bench.kept.get(bench.rifle).unwrap().force, None);
        assert_eq!((bench.state("bolt"), bench.state("bolt_catch")), (1, 0));
        assert_eq!(bench.chamber(), Chamber::Spent(bench.tracer));
        let action = read(&bench.items, &bench.defs, &bench.triggers, bench.rifle).unwrap();
        assert_eq!(action.stopped, Some(kind));
        let shows = faults::shown(&bench.wear.faults, &action);
        assert_eq!(shows.case, Some(bench.tracer));
        // The bolt's nodes are held that share of its travel back.
        let (_, held) = stuck::held_bolt(
            &bench.items,
            &bench.defs,
            &bench.triggers,
            &bench.wear.faults,
            bench.rifle,
        )
        .unwrap();
        assert_eq!(held.len(), 2, "the carrier and the handle");
        // Time and the trigger do nothing for it.
        for _ in 0..64 {
            assert!(bench.tick(1.0 / 64.0).is_empty());
        }
        assert!(bench.ask(Ask::Press).is_empty());
        bench.ask(Ask::Release);
        assert_eq!(bench.left(), left - 1, "only the second charge took one");
        // The handle throws the case clear and takes the next round in.
        let did = bench.ask(Ask::Charge);
        assert!(did.contains(&Did::Cleared(kind)));
        assert!(matches!(did.last(), Some(Did::Chambered { .. })));
        assert_eq!(bench.triggers.stopped(bench.rifle), None);
        assert_eq!(bench.state("bolt"), 0);
        assert!(
            stuck::held_bolt(
                &bench.items,
                &bench.defs,
                &bench.triggers,
                &bench.wear.faults,
                bench.rifle
            )
            .is_none()
        );
        let worn = bench.kept.get(bench.rifle).unwrap();
        assert_eq!(worn.recent.iter().copied().collect::<Vec<_>>(), [(kind, 1)]);
        assert_eq!(Bench::fired(&bench.ask(Ask::Press)), 1);
        // A double feed's two rounds are kept out of the magazine until
        // it is cleared, with the magazine out.
        bench.ask(Ask::Release);
        bench.tick(0.5);
        let left = bench.left();
        bench.kept.of(bench.rifle, AIR).force = Some(Malfunction::DoubleFeed);
        bench.ask(Ask::Press);
        bench.ask(Ask::Release);
        assert_eq!(bench.left(), left - 2);
        assert_eq!(
            bench.ask(Ask::Charge),
            [Did::Stuck(Malfunction::DoubleFeed)]
        );
    }

    /// What the heat, the wear and the stoppages cost: twenty rifles
    /// firing on Auto, by the shot, and twenty hot rifles that are not
    /// fired, by the fixed step. Printed for the record
    /// (`cargo test heat_and_faults_cost -- --ignored --nocapture`).
    /// A timing, so it is run alone and not with the rest.
    #[test]
    #[ignore = "a timing: run it alone"]
    fn heat_and_faults_cost_little() {
        use std::time::Instant;
        const RIFLES: usize = 20;
        const STEP: f32 = 1.0 / 64.0;
        let mut bench = Bench::new();
        bench.kept = Kept::default();
        let builds = Builds::from_repository(&bench.defs);
        let mut rifles = vec![(bench.rifle, bench.magazine)];
        for _ in 1..RIFLES {
            let rifle = assemble(&mut bench.items, &bench.defs, &builds.0[0], Location::World);
            let magazine = magazine(&bench.items, &bench.defs, rifle).unwrap();
            rifles.push((rifle, magazine));
        }
        let air = Air::still(AIR);
        let ball = bench.ball;
        // The whole of a shot, through the action, with all of it on.
        let mut shots = 0;
        let mut stopped = 0;
        let mut spent = std::time::Duration::ZERO;
        const SECONDS: usize = 20;
        for (rifle, magazine) in &rifles {
            bench.rifle = *rifle;
            bench.selector(2);
            bench.items.fill_magazine(*magazine, ball, 30);
            bench.ask(Ask::Charge);
            bench.ask(Ask::Press);
        }
        for _ in 0..64 * SECONDS {
            for (rifle, magazine) in &rifles {
                let mut worn = Wearing {
                    tuning: &bench.wear,
                    kept: &mut bench.kept,
                    air,
                };
                let started = Instant::now();
                let did = tick(
                    &mut bench.items,
                    &bench.defs,
                    &mut bench.triggers,
                    &mut worn,
                    *rifle,
                    STEP,
                );
                spent += started.elapsed();
                shots += did
                    .iter()
                    .filter(|(_, did)| matches!(did, Did::Fired { .. }))
                    .count();
                // Kept firing and kept cool: topped up, cleared, cooled.
                bench.items.fill_magazine(*magazine, ball, 30);
                let state = bench.kept.of(*rifle, AIR);
                state.heat = crate::weapon::heat::Heat::at(200.0);
                bench.rifle = *rifle;
                if bench.triggers.stopped(*rifle).is_some() {
                    stopped += 1;
                    bench.triggers.0.get_mut(rifle).unwrap().stopped = None;
                    bench.ask(Ask::Release);
                    bench.ask(Ask::Charge);
                    bench.ask(Ask::Press);
                } else if !matches!(bench.chamber(), Chamber::Live(_)) {
                    bench.ask(Ask::Release);
                    bench.ask(Ask::Charge);
                    bench.ask(Ask::Press);
                }
            }
        }
        assert!(shots > 3000, "{shots}");
        println!(
            "{shots} shots from {RIFLES} rifles on Auto ({stopped} stoppages): {:.1} us a fixed \
             step for all of them, the whole of it (action, feed, heat, wear, fouling, the draws)",
            spent.as_secs_f64() * 1e6 / (64 * SECONDS) as f64
        );
        // Its parts alone.
        const TIMES: u32 = 20_000;
        let started = Instant::now();
        for at in 0..TIMES {
            let (rifle, _) = rifles[at as usize % RIFLES];
            let mut worn = Wearing {
                tuning: &bench.wear,
                kept: &mut bench.kept,
                air,
            };
            wear::fired(&mut bench.items, &bench.defs, &mut worn, rifle, ball);
            if at % 64 == 0 {
                bench.kept.of(rifle, AIR).heat = crate::weapon::heat::Heat::at(200.0);
            }
        }
        let fired = started.elapsed().as_secs_f64() * 1e6 / f64::from(TIMES);
        let started = Instant::now();
        let mut sum = 0.0;
        for at in 0..TIMES {
            let (rifle, _) = rifles[at as usize % RIFLES];
            sum += odds(&bench.items, &bench.defs, &bench.wear, &bench.kept, rifle).extract;
        }
        let drawn = started.elapsed().as_secs_f64() * 1e6 / f64::from(TIMES);
        assert!(sum > 0.0);
        println!(
            "of which the heat, the wear and the fouling of a shot {fired:.2} us, and the \
             chances of its stoppages {drawn:.2} us"
        );
        // The fixed step: twenty hot rifles cooling, and the cook-off's
        // draw for each.
        for (rifle, _) in &rifles {
            bench.kept.of(*rifle, AIR).heat = crate::weapon::heat::Heat::at(400.0);
        }
        const STEPS: u32 = 6400;
        let started = Instant::now();
        for _ in 0..STEPS {
            wear::cool_all(&mut bench.kept, &bench.wear, &air, &bench.items, STEP);
        }
        let cooled = started.elapsed().as_secs_f64() * 1e6 / f64::from(STEPS);
        for (rifle, _) in &rifles {
            bench.rifle = *rifle;
            bench.ask(Ask::Release);
            bench.kept.of(*rifle, AIR).heat = crate::weapon::heat::Heat::at(360.0);
        }
        let started = Instant::now();
        let mut cooked = 0;
        for _ in 0..STEPS {
            for rifle in bench.kept.hot(bench.wear.heat.cook_per_s.0.0) {
                bench.rifle = rifle;
                cooked += Bench::fired(&bench.cook(STEP));
            }
        }
        let cooking = started.elapsed().as_secs_f64() * 1e6 / f64::from(STEPS);
        println!(
            "a fixed step with {RIFLES} hot rifles: {cooled:.2} us to cool them, {cooking:.2} us \
             for the cook-off's draw ({cooked} cooked off)"
        );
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
        .insert_resource(Kept::dependable())
        .add_message::<PlayCycle>()
        .add_message::<WeaponStopped>()
        .add_message::<StoppageCleared>()
        .add_message::<WeaponUnfit>()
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
