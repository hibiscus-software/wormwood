/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Weapons as things that are used (handoff W1 onwards). What a weapon is
//! made of and how it is put together is the inventory's
//! (`inventory::fitting`, `inventory::model`); here the rest of the game
//! is told when something on a weapon moves, and the debug panel that
//! moves it is kept. A rifle is shown in a character's hands as its
//! rifle takes have it ([`held`]); aiming and firing come with W3 and
//! W4.

pub mod action;
pub mod aim;
pub mod ballistics;
pub mod carry;
mod debug;
pub mod effects;
pub mod faults;
pub mod fire;
pub mod grip;
pub mod heat;
pub mod held;
#[cfg(test)]
mod measure;
pub mod modding;
pub mod muzzle;
pub mod reach;
mod readout;
pub mod recoil;
pub mod reload;
pub mod shoulder;
pub mod stuck;
pub mod sway;
pub mod trigger;
pub mod wear;
mod wear_debug;

use bevy::prelude::*;

pub(crate) use debug::TabDrawn;

use crate::inventory::{
    Definitions, Items,
    defs::{DefId, weapon::FireMode},
    fitting,
    instance::{Holder, ItemId, WeaponSlot},
    model::{ModelSystems, PlayCycle},
    placement::Reject,
};

/// Something on a weapon moved to a new place: a stock was folded, a
/// sight raised, the selector turned, the bolt drawn back. Written once
/// for each change as it begins; sounds hang on it (W7).
#[derive(Message, Clone, Debug, PartialEq)]
pub struct WeaponPartMoved {
    /// The weapon, or the loose part or group, it is part of.
    pub weapon: ItemId,
    /// What moved: the state's name ("Stock hinge"), or the cycle's
    /// ("Charge").
    pub what: String,
    /// Where it is now ("Folded"); for a cycle, "Cycled".
    pub to: String,
}

/// A holder took the weapon of a slot up into the hands (handoff W3).
/// Written as the weapon starts on its way; sounds hang on it (W7).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponRaised {
    pub holder: Holder,
    pub weapon: ItemId,
    pub slot: WeaponSlot,
}

/// A holder put the weapon in the hands back in its slot. Written as it
/// starts on its way.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponSlung {
    pub holder: Holder,
    pub weapon: ItemId,
    pub slot: WeaponSlot,
}

/// A holder began to bring the weapon in the hands to the eye (handoff
/// W3); sounds hang on it (W7).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AimStarted {
    pub holder: Holder,
    pub weapon: ItemId,
}

/// A holder began to lower the weapon from the eye, or had to.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AimEnded {
    pub holder: Holder,
    pub weapon: ItemId,
}

/// A holder turned the selector of the weapon in the hands (handoff
/// W3). Written as the lever turns. Nothing reads the mode yet.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct FireModeChanged {
    pub holder: Holder,
    pub weapon: ItemId,
    pub mode: FireMode,
}

/// A round went into a magazine by hand (handoff W4); sounds hang on it
/// (W7).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundLoaded {
    pub magazine: ItemId,
    /// The round's definition.
    pub load: DefId,
}

/// A round came out of a magazine by hand.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundUnloaded {
    pub magazine: ItemId,
    pub load: DefId,
}

/// The corrections laid over the takes with a weapon in the hands. All
/// on in play; the Weapon tab turns each off to show what it does.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Corrections {
    /// The hands are solved onto the weapon's contact points.
    pub hands: bool,
    /// The grips go to where the fitted parts have them.
    pub grips: bool,
    /// At the eye the rifle is placed with its sight line on the view.
    pub sight_line: bool,
    /// The view goes to the aiming eye as the weapon comes up.
    pub view_offset: bool,
    /// The rifle is drawn back and tipped up from what is in its way.
    pub muzzle: bool,
    /// The rifle comes to a hand that reaches for a part of it.
    pub reach: bool,
    /// In first person the ready hold is low and to the right.
    pub ready: bool,
    /// A shot kicks the rifle and climbs the look (handoff W5).
    pub recoil: bool,
    /// The camera has its own kick and roll.
    pub view_kick: bool,
    /// The rifle moves with the breath while it is aimed.
    pub sway: bool,
    /// The rifle rides the step.
    pub bob: bool,
    /// The rifle trails a view that turns.
    pub lag: bool,
    /// A shot has its flash and the light of it.
    pub flash: bool,
    /// A shot leaves smoke.
    pub smoke: bool,
    /// A strike throws dust and bits and leaves its hole.
    pub impacts: bool,
}

impl Default for Corrections {
    fn default() -> Self {
        Self {
            hands: true,
            grips: true,
            sight_line: true,
            view_offset: true,
            muzzle: true,
            reach: true,
            ready: true,
            recoil: true,
            view_kick: true,
            sway: true,
            bob: true,
            lag: true,
            flash: true,
            smoke: true,
            impacts: true,
        }
    }
}

/// Something came so far into the way of the muzzle of the weapon in a
/// holder's hands that it cannot be aimed (handoff W3).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MuzzleBlocked {
    pub holder: Holder,
    pub weapon: ItemId,
}

/// When what moved is told.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WeaponSystems;

pub struct WeaponPlugin;

impl Plugin for WeaponPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<WeaponPartMoved>()
            .add_message::<WeaponRaised>()
            .add_message::<WeaponSlung>()
            .add_message::<AimStarted>()
            .add_message::<AimEnded>()
            .add_message::<FireModeChanged>()
            .add_message::<MuzzleBlocked>()
            .add_message::<RoundLoaded>()
            .add_message::<RoundUnloaded>()
            .init_resource::<Corrections>()
            .insert_resource(carry::CarryTuning::load())
            .insert_resource(sway::SwayTuning::load())
            .add_systems(
                Update,
                (stand_sights, tell)
                    .chain()
                    .in_set(WeaponSystems)
                    .before(ModelSystems),
            );
        modding::build(app);
        ballistics::build(app);
        wear::build(app);
        faults::build(app);
        stuck::build(app);
        fire::build(app);
        reload::build(app);
        aim::build(app);
        held::build(app);
        recoil::build(app);
        effects::build(app);
        muzzle::build(app);
        grip::build(app);
        shoulder::build(app);
        debug::build(app);
        readout::build(app);
        wear_debug::build(app);
    }
}

/// What a state change of an instance is called.
fn named(items: &Items, defs: &Definitions, moved: (ItemId, u8, u8)) -> Option<WeaponPartMoved> {
    let (id, state, value) = moved;
    let state = defs
        .get(items.get(id)?.def)
        .states()
        .get(usize::from(state))?;
    Some(WeaponPartMoved {
        weapon: items.whole(id),
        what: state.label.clone(),
        to: state.values.get(usize::from(value))?.clone(),
    })
}

/// Keeps the states that nobody works where they stand by themselves:
/// the folding sights of a weapon are up while it has no optic, and
/// down with one, or off a weapon.
fn stand_sights(mut items: ResMut<Items>, defs: Res<Definitions>) {
    if items.is_changed() && fitting::stand_states(items.bypass_change_detection(), &defs) {
        items.set_changed();
    }
}

/// Tells of every state the inventory has changed since last frame.
fn tell(
    mut items: ResMut<Items>,
    defs: Res<Definitions>,
    mut told: MessageWriter<WeaponPartMoved>,
) {
    if items.moved.is_empty() {
        return;
    }
    let moved = std::mem::take(&mut items.moved);
    told.write_batch(
        moved
            .into_iter()
            .filter_map(|moved| named(&items, &defs, moved)),
    );
}

/// Plays one of an instance's cycles, if its states allow it, on every
/// model of it, and tells of it.
pub fn cycle(
    items: &mut Items,
    defs: &Definitions,
    id: ItemId,
    cycle: u8,
    play: &mut MessageWriter<PlayCycle>,
    told: &mut MessageWriter<WeaponPartMoved>,
) -> Result<(), Reject> {
    fitting::cycle(items, defs, id, cycle)?;
    play.write(PlayCycle { item: id, cycle });
    let label = items
        .get(id)
        .and_then(|item| defs.get(item.def).cycles().get(usize::from(cycle)))
        .map(|cycle| cycle.label.clone());
    if let Some(what) = label {
        told.write(WeaponPartMoved {
            weapon: items.whole(id),
            what,
            to: "Cycled".to_owned(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::{
        fitting::{Builds, assemble, parts, set_state},
        instance::{Holder, Location},
        model::{self, Assembly, PartModel, Spec, assembly},
        storage::Ground,
    };

    const WHO: Holder = Holder(0);

    /// The shipped data and a full rifle in reach, in an app with the
    /// model and weapon systems; nothing where the models are not on
    /// disk.
    fn app() -> Option<(App, ItemId)> {
        let defs = Definitions::from_repository();
        if defs
            .iter()
            .any(|(_, def)| def.assembles() && defs.rig_of(def).is_none())
        {
            eprintln!("skipped: the weapon models are not on disk (git lfs pull)");
            return None;
        }
        let builds = Builds::from_repository(&defs);
        let mut items = Items::default();
        let rifle = assemble(&mut items, &defs, &builds.0[1], Location::World);
        let mut ground = Ground::default();
        ground.admit(&items, &defs, rifle);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(defs)
            .insert_resource(items)
            .add_message::<WeaponPartMoved>();
        model::build_for_tests(&mut app);
        app.add_systems(Update, tell.before(ModelSystems));
        app.world_mut().spawn((WHO, ground));
        Some((app, rifle))
    }

    fn part(app: &App, rifle: ItemId, id: &str) -> ItemId {
        let (items, defs) = (
            app.world().resource::<Items>(),
            app.world().resource::<Definitions>(),
        );
        let def = defs.find(id).unwrap();
        parts(items, defs, rifle)
            .into_iter()
            .find(|part| items.get(*part).unwrap().def == def)
            .unwrap()
    }

    fn set(app: &mut App, id: ItemId, state: &str, value: u8) -> Result<(), Reject> {
        let world = app.world_mut();
        let holder = world
            .query_filtered::<Entity, With<Ground>>()
            .single(world)
            .unwrap();
        let mut ground = world.entity_mut(holder).take::<Ground>().unwrap();
        let done = world.resource_scope(|world, mut items: Mut<Items>| {
            let defs = world.resource::<Definitions>();
            let state = defs.get(items.get(id).unwrap().def).state(state).unwrap();
            set_state(&mut items, defs, &mut ground, WHO, id, state, value)
        });
        world.entity_mut(holder).insert(ground);
        done
    }

    fn told(app: &mut App) -> Vec<WeaponPartMoved> {
        app.world_mut()
            .resource_mut::<Messages<WeaponPartMoved>>()
            .drain()
            .collect()
    }

    /// Each change of a state is told once, by the names in the data.
    #[test]
    fn every_change_is_told() {
        let Some((mut app, rifle)) = app() else {
            return;
        };
        let adapter = part(&app, rifle, "MOD_STOCKADPT_SIG_1913_LPT");
        set(&mut app, adapter, "hinge", 1).unwrap();
        set(&mut app, rifle, "selector", 2).unwrap();
        // Nothing changed: nothing told.
        set(&mut app, rifle, "selector", 2).unwrap();
        app.update();
        let said = told(&mut app);
        let line = |what: &str, to: &str| WeaponPartMoved {
            weapon: rifle,
            what: what.to_owned(),
            to: to.to_owned(),
        };
        assert_eq!(
            said,
            [line("Stock hinge", "Folded"), line("Selector", "Auto")]
        );
        app.update();
        assert!(told(&mut app).is_empty());
    }

    /// The model is the tree: a scene for each part, gone when the part
    /// comes off and back when it goes on, the rest left as they were.
    #[test]
    fn the_model_keeps_step_with_the_tree() {
        let Some((mut app, rifle)) = app() else {
            return;
        };
        let spec = {
            let world = app.world();
            Spec::of(
                world.resource::<Items>(),
                world.resource::<Definitions>(),
                rifle,
            )
        };
        let shown = app
            .world_mut()
            .spawn(assembly(spec, Some(rifle), Transform::IDENTITY))
            .id();
        app.update();
        let models = |app: &mut App| -> Vec<Entity> {
            let world = app.world_mut();
            let mut found: Vec<Entity> = world
                .query_filtered::<(Entity, &ChildOf), With<PartModel>>()
                .iter(world)
                .filter(|(_, parent)| parent.parent() == shown)
                .map(|(entity, _)| entity)
                .collect();
            found.sort();
            found
        };
        let all = models(&mut app);
        assert_eq!(all.len(), 14, "a scene for each part of the full build");

        // The compensator comes off with the suppressor on it: two
        // scenes go, the other twelve are the same entities as before.
        let pws = part(&app, rifle, "MOD_MUZZLE_PWS_FRC_TRIAD");
        let barrel = part(&app, rifle, "MOD_BARREL_BRN180_556_13P9IN");
        fitting::remove(&mut app.world_mut().resource_mut::<Items>(), pws).unwrap();
        app.update();
        let fewer = models(&mut app);
        assert_eq!(fewer.len(), 12);
        assert!(
            fewer.iter().all(|entity| all.contains(entity)),
            "none was rebuilt"
        );

        // Back on: two new scenes, the twelve untouched.
        app.world_mut()
            .resource_scope(|world, mut items: Mut<Items>| {
                let defs = world.resource::<Definitions>();
                let (on, slot) = fitting::first_slot(&items, defs, rifle, pws).unwrap();
                assert_eq!(on, barrel);
                fitting::fit(&mut items, defs, on, slot, pws).unwrap();
            });
        app.update();
        let again = models(&mut app);
        assert_eq!(again.len(), 14);
        assert!(fewer.iter().all(|entity| again.contains(entity)));

        // A state that changes moves its part and rebuilds nothing; the
        // stock, on the hinge's socket, is carried round with it.
        let stock_at = |app: &mut App| {
            let world = app.world_mut();
            let stock = world.resource::<Definitions>().find("MOD_STOCK_MAGPUL_CTR");
            let spec = world.get::<Assembly>(shown).unwrap().spec.clone();
            let index = spec.parts.iter().position(|part| Some(part.def) == stock);
            let ours: Vec<(usize, bool, Vec3)> = world
                .query::<(&PartModel, &ChildOf, &Transform)>()
                .iter(world)
                .filter(|(_, parent, _)| parent.parent() == shown)
                .map(|(model, _, at)| (model.index(), model.busy(), at.translation))
                .collect();
            let busy = ours.iter().any(|(_, busy, _)| *busy);
            let at = ours
                .iter()
                .find(|(part, ..)| Some(*part) == index)
                .map(|(.., at)| *at)
                .unwrap();
            (at, busy)
        };
        let (open, busy) = stock_at(&mut app);
        assert!(!busy);
        let adapter = part(&app, rifle, "MOD_STOCKADPT_SIG_1913_LPT");
        set(&mut app, adapter, "hinge", 1).unwrap();
        app.update();
        assert_eq!(models(&mut app), again, "folding rebuilds nothing");
        // The fold takes 0.55 s: step the clock through it.
        let mut travelled = 0.0;
        let mut last = open;
        for _ in 0..400 {
            std::thread::sleep(std::time::Duration::from_millis(2));
            app.update();
            let (now, busy) = stock_at(&mut app);
            travelled += now.distance(last);
            last = now;
            if !busy && travelled > 0.0 {
                break;
            }
        }
        let (folded, busy) = stock_at(&mut app);
        assert!(!busy, "the fold ends");
        assert!(
            folded.x < open.x - 0.03 && folded.z < open.z - 0.05,
            "{open} to {folded}"
        );
        // It swung there: the path is longer than the straight line.
        assert!(travelled > open.distance(folded) * 1.2, "{travelled}");
    }

    /// A cycle is played when its states allow it and refused when they
    /// do not, and what it leaves behind is told.
    #[test]
    fn a_cycle_is_played_and_told() {
        let Some((mut app, rifle)) = app() else {
            return;
        };
        fn pull(
            mut items: ResMut<Items>,
            defs: Res<Definitions>,
            mut play: MessageWriter<PlayCycle>,
            mut said: MessageWriter<WeaponPartMoved>,
            mut results: Local<Vec<Result<(), Reject>>>,
            mut out: ResMut<Pulled>,
        ) {
            let weapon = items
                .iter()
                .find(|item| defs.get(item.def).weapon.is_some())
                .map(|item| item.id)
                .unwrap();
            results.push(cycle(&mut items, &defs, weapon, 0, &mut play, &mut said));
            out.0 = results.clone();
        }
        #[derive(Resource, Default)]
        struct Pulled(Vec<Result<(), Reject>>);
        app.init_resource::<Pulled>()
            .add_systems(Update, pull.before(tell));
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<Pulled>().0,
            [Ok(()), Err(Reject::NotReady)]
        );
        let said = told(&mut app);
        let whats: Vec<(&str, &str)> = said
            .iter()
            .map(|line| (line.what.as_str(), line.to.as_str()))
            .collect();
        assert_eq!(whats, [("Pull and let go", "Cycled"), ("Hammer", "Fallen")]);
        assert!(said.iter().all(|line| line.weapon == rifle));
    }
}
