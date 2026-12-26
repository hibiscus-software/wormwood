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
};
use crate::inventory::{
    Definitions, Items, ammo,
    defs::{ActionDef, DefId, FireMode},
    fitting,
    instance::{Holder, ItemId, Known, Location},
    model::{Assembly, PlayCycle, PlayStroke, contacts},
};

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

/// What the parts fitted to a weapon make of a shot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figures {
    /// The share of a load's listed speed its bullet leaves with.
    pub velocity_factor: f32,
    /// The weapon's own share of the group, minutes of angle; nothing
    /// if no part of it says.
    pub accuracy_moa: Option<f32>,
    pub suppressed: bool,
    /// Metres at which the sights are zeroed.
    pub zero_m: f32,
}

/// The figures of a weapon as it is put together: the shares of speed
/// of its parts multiplied, their accuracies added as squares.
pub fn figures(items: &Items, defs: &Definitions, weapon: ItemId) -> Figures {
    let mut figures = Figures {
        velocity_factor: 1.0,
        accuracy_moa: None,
        suppressed: false,
        zero_m: 50.0,
    };
    let mut squares = 0.0;
    for part in fitting::parts(items, defs, weapon) {
        let Some(def) = items.get(part).map(|item| defs.get(item.def)) else {
            continue;
        };
        if let Some(action) = def
            .weapon
            .as_ref()
            .and_then(|weapon| weapon.action.as_ref())
        {
            figures.zero_m = action.zero_m;
        }
        let Some(part) = def.part.as_ref() else {
            continue;
        };
        figures.velocity_factor *= part.velocity_factor.unwrap_or(1.0);
        figures.suppressed |= part.suppressor;
        if let Some(moa) = part.accuracy_moa {
            squares += moa * moa;
            figures.accuracy_moa = Some(squares.sqrt());
        }
    }
    figures
}

/// The width of the group a weapon shoots with a load, minutes of
/// angle: the weapon's and the load's, added as squares.
pub fn group_moa(figures: &Figures, load_moa: f32) -> f32 {
    figures.accuracy_moa.unwrap_or(0.0).hypot(load_moa)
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
    #[expect(dead_code, reason = "worked by the reload takes (handoff W4, step 4)")]
    PullBack,
    #[expect(dead_code, reason = "worked by the reload takes (handoff W4, step 4)")]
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

/// Does one thing to a weapon's action and says what came of it.
/// Nothing for what has no action.
pub fn work(
    items: &mut Items,
    defs: &Definitions,
    triggers: &mut Triggers,
    weapon: ItemId,
    ask: Ask,
) -> Vec<Did> {
    let (Some(parts), Some(mut action)) = (
        parts(items, defs, weapon),
        read(items, defs, triggers, weapon),
    ) else {
        return Vec::new();
    };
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
    did
}

/// Lets time pass for a weapon's action: the shots of a held trigger,
/// each with the seconds into the step at which it left.
pub fn tick(
    items: &mut Items,
    defs: &Definitions,
    triggers: &mut Triggers,
    weapon: ItemId,
    seconds: f32,
) -> Vec<(f32, Did)> {
    let (Some(parts), Some(mut action)) = (
        parts(items, defs, weapon),
        read(items, defs, triggers, weapon),
    ) else {
        return Vec::new();
    };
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
    }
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
    if asked.is_empty() && held.is_empty() {
        return;
    }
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
        let did = work(store, &defs, &mut triggers, weapon, ask);
        changed = true;
        done.extend(did.into_iter().map(|did| (weapon, holder, 0.0, did)));
    }
    for weapon in held {
        let Some(holder) = raised(store, weapon) else {
            // Put away with the trigger held: it is let go.
            work(store, &defs, &mut triggers, weapon, Ask::Release);
            changed = true;
            continue;
        };
        let did = tick(store, &defs, &mut triggers, weapon, dt);
        changed |= !did.is_empty();
        done.extend(
            did.into_iter()
                .map(|(into, did)| (weapon, holder, into, did)),
        );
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
                let speed = ammo.velocity_ms * figures.velocity_factor;
                let Some((_, placed, _, Some(bore), line)) = shown else {
                    continue;
                };
                let own = departure(&rules, bore, line, figures.zero_m, ammo.bc_g7, speed);
                let sigma =
                    flight::sigma(group_moa(&figures, ammo.accuracy_moa), rules.group_share);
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
        .add_systems(FixedUpdate, run.before(BulletsFly));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{
        defs::DefId,
        fitting::{Builds, assemble},
        instance::{Chamber, Location},
    };

    struct Bench {
        items: Items,
        defs: Definitions,
        triggers: Triggers,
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
                rifle,
                magazine,
                ball,
                tracer,
            }
        }

        fn ask(&mut self, ask: Ask) -> Vec<Did> {
            work(
                &mut self.items,
                &self.defs,
                &mut self.triggers,
                self.rifle,
                ask,
            )
        }

        fn tick(&mut self, seconds: f32) -> Vec<Did> {
            tick(
                &mut self.items,
                &self.defs,
                &mut self.triggers,
                self.rifle,
                seconds,
            )
            .into_iter()
            .map(|(_, did)| did)
            .collect()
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
