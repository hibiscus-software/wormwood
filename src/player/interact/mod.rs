/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The player and the things around it: what it can reach, what it is
//! looking at, and the interact key.
//!
//! Everything the key can work on is found the same way. Each kind of
//! thing has a source, a system that looks along the line of sight and
//! puts what it finds among the [`Candidates`]: a [`Target`] with one
//! [`Offer`] for each thing the key could do to it. The nearest candidate
//! is the target. With one offer the prompt names it; with more the
//! selector lists them and the wheel moves the highlight; the key does
//! the highlighted one by running its [`Act`]. So a new kind of target (a
//! socket a part is fitted to) is a new source, and a new action on an
//! existing one is a line of data and an `Act`: nothing in the HUD or in
//! the key changes.
//!
//! Things lying about are the first source (here); the parts of vehicles
//! the second (`vehicles`). For an item the key asks the inventory for
//! the same action the Gear screen's menu would (`Take`, or `Equip` for a
//! pack), and the inventory checks reach and space again when the hand is
//! on the item. With no room, the prompt says so and the item stays.

pub mod vehicles;
pub mod work;

use std::{collections::HashMap, fmt, sync::Arc};

use avian3d::prelude::*;
use bevy::prelude::*;
use serde::Deserialize;

use crate::{
    app::PauseState,
    character::animation::Reach,
    core::tiered_textures::on_disk,
    input::{Actions, PointerFree},
    inventory::{
        Definitions, Items,
        actions::{ActionId, actions, commit},
        instance::{Holder, ItemId},
        placement::Reject,
        storage::{Ground, View},
        world::{HolderPose, Rules, WorldItem},
    },
    physics::GameLayer,
};

use super::{
    Eye, Locomotion, Player, PlayerLook, Posture, Stance, body::PlayerBody, carry::Carrying, seat,
    seat::Seated, stance::ease, vitals::using::Using,
};

/// The data file, under `assets/`.
const TUNING_FILE: &str = "data/interact.ron";

/// The player is the first holder.
pub const PLAYER_HOLDER: Holder = Holder(0);

/// The numbers of the interact key (`assets/data/interact.ron`).
#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InteractTuning {
    pub aim_slack: f32,
    pub refusal_seconds: f32,
    pub item_actions: Vec<ItemAction>,
    pub pack_actions: Vec<ItemAction>,
    pub get_out_hold: f32,
    pub body_kg: f32,
    pub pick_up: PickUpTuning,
}

/// One thing the key offers for an item on the ground.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemAction {
    pub action: ActionId,
    pub verb: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickUpTuning {
    pub seconds: f32,
    pub contact: f32,
    pub stoop: f32,
    pub bend_degrees: f32,
    pub stoop_below: f32,
}

impl InteractTuning {
    pub fn load() -> Self {
        let path = on_disk(TUNING_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let tuning: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        assert!(
            tuning.pick_up.seconds > 0.0
                && tuning.pick_up.contact > 0.0
                && tuning.pick_up.contact < 1.0
                && tuning.pick_up.stoop_below > 0.0,
            "{TUNING_FILE}: picking up takes time, contact is a share of it, and \
             stoop_below is a height"
        );
        assert!(
            !tuning.item_actions.is_empty()
                && !tuning.pack_actions.is_empty()
                && tuning.get_out_hold > 0.0
                && tuning.body_kg > 0.0,
            "{TUNING_FILE}: items and packs each need an action, getting out a hold \
             and a body a weight"
        );
        tuning
    }
}

#[cfg(test)]
impl InteractTuning {
    /// The data file as it is in the repository, for tests.
    pub fn from_repository() -> Self {
        Self::parse(
            include_str!("../../../assets/data/interact.ron"),
            TUNING_FILE,
        )
    }
}

/// Why the last press did nothing, shown in the prompt for a moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    pub text: String,
    /// When it stops being shown, on the game's clock.
    pub until: f32,
}

/// Something being picked up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PickUp {
    pub item: ItemId,
    /// What the hand does when it is there.
    action: ActionId,
    /// Where the item lay when the hand set off.
    pub at: Vec3,
    /// When it began, on the game's clock.
    pub started: f32,
    /// How long it lasts.
    pub seconds: f32,
    /// Whether the hand has been on the item yet.
    pub taken: bool,
}

/// Where the picking hand is wanted.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HandTarget {
    /// The place, in the world.
    pub at: Vec3,
    /// How far the hand has gone there: 0 at its side, 1 on the item.
    pub amount: f32,
    /// How low the item lies: 1 on the ground, 0 at `stoop_below` or
    /// higher.
    pub low: f32,
}

/// THE HAND-REACH HOOK. Says where the picking hand goes at `now`: out
/// to the item until the contact, then back. Today it feeds the
/// procedural reach (`character::animation::Reach`); when hands get
/// inverse kinematics (`HandTargets`, a later stage), that is fed from
/// here and nothing else in the pick-up changes.
pub fn pick_up_hand_target(
    pick_up: &PickUp,
    tuning: &PickUpTuning,
    feet: Vec3,
    now: f32,
) -> HandTarget {
    let through = ((now - pick_up.started) / pick_up.seconds).clamp(0.0, 1.0);
    let amount = if through < tuning.contact {
        ease(through / tuning.contact)
    } else {
        1.0 - ease((through - tuning.contact) / (1.0 - tuning.contact))
    };
    let above = pick_up.at.y - feet.y;
    HandTarget {
        at: pick_up.at,
        amount,
        low: (1.0 - above / tuning.stoop_below).clamp(0.0, 1.0),
    }
}

/// What doing an offer does. It is run with the whole world, once, when
/// the key is pressed on its line; an error is why it could not be done
/// after all, and is shown as a refusal.
pub trait Act: Send + Sync + 'static {
    fn run(&self, world: &mut World, who: Entity) -> Result<(), String>;
}

/// One thing the interact key can do to the target: a line of the
/// selector.
#[derive(Clone)]
pub struct Offer {
    /// Which of the target's actions it is, the same whatever its verb
    /// says at the moment ("toggle", "sit", "Take"): the selector
    /// remembers the last one chosen for each kind of target by it.
    pub id: String,
    /// Short and in sentence case: "Open", "Get in", "Pick up".
    pub verb: String,
    /// Why it cannot be done now. It is offered all the same, and
    /// pressing it says this.
    pub blocked: Option<String>,
    pub act: Arc<dyn Act>,
}

impl PartialEq for Offer {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.verb == other.verb && self.blocked == other.blocked
    }
}

impl fmt::Debug for Offer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Offer")
            .field("id", &self.id)
            .field("verb", &self.verb)
            .field("blocked", &self.blocked)
            .finish_non_exhaustive()
    }
}

/// What a target is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// Something lying in the world.
    Item(ItemId),
    /// One of a vehicle's `interactions`.
    Part { vehicle: Entity, interaction: usize },
}

/// Something the look rests on that the key can work on.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub subject: Subject,
    /// What sort of thing it is ("item", "door", "seat").
    pub kind: String,
    /// What the prompt calls it.
    pub name: String,
    /// At least one.
    pub offers: Vec<Offer>,
    /// How far along the look it is, metres.
    pub distance: f32,
}

/// What the sources found this frame. The nearest becomes the target.
#[derive(Component, Clone, Debug, Default)]
pub struct Candidates(pub Vec<Target>);

/// What the player is looking at within reach and what the interact key
/// is doing about it.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Interact {
    pub target: Option<Target>,
    /// The offer the key would do, an index into the target's.
    pub highlight: usize,
    pub refused: Option<Refusal>,
    pub pick_up: Option<PickUp>,
    /// Work on a vehicle's parts that is going on.
    pub work: Option<work::Work>,
    /// An item is being used: nothing is offered and the key waits.
    pub using: bool,
    /// The offer last chosen for each kind of target, by its id. Not
    /// saved: it starts empty every session.
    chosen: HashMap<String, String>,
    /// When the key went down, while seated: a tap acts, a hold gets out.
    held_since: Option<f32>,
}

impl Interact {
    /// Something is being done, and nothing is offered meanwhile.
    pub fn busy(&self) -> bool {
        self.pick_up.is_some() || self.work.is_some() || self.using
    }

    /// True while the selector is on screen with a choice in it, and the
    /// bare wheel is its: not while something is being done, nor while a
    /// refusal is said in its place. Otherwise the wheel is given back.
    pub fn selecting(&self) -> bool {
        !self.busy()
            && self.refused.is_none()
            && self
                .target
                .as_ref()
                .is_some_and(|target| target.offers.len() > 1)
    }

    /// Says why something could not be done.
    pub fn refuse(&mut self, text: impl Into<String>, now: f32, tuning: &InteractTuning) {
        let text = text.into();
        if !text.is_empty() {
            self.refused = Some(Refusal {
                text,
                until: now + tuning.refusal_seconds,
            });
        }
    }
}

/// Says why something the player asked for could not be done, from
/// anywhere that has the world.
pub fn refuse(world: &mut World, who: Entity, text: impl Into<String>) {
    let now = world.resource::<Time>().elapsed_secs();
    let tuning = world.resource::<InteractTuning>().clone();
    if let Some(mut interact) = world.get_mut::<Interact>(who) {
        interact.refuse(text, now, &tuning);
    }
}

/// The interact key was pressed on a pack while one is worn: the Gear
/// screen is to open, where the two can be swapped.
#[derive(Message, Clone, Copy, Debug)]
pub struct OpenGear;

/// What makes the player someone who carries things.
pub fn holder() -> impl Bundle {
    (
        PLAYER_HOLDER,
        Ground::default(),
        HolderPose::default(),
        Interact::default(),
        Candidates::default(),
    )
}

/// Says where the player's eyes and chest are and which way it looks.
pub(super) fn pose(
    rules: Res<Rules>,
    look: Res<PlayerLook>,
    mut player: Single<(&Transform, &Eye, &mut HolderPose), With<Player>>,
) {
    let (transform, eye, pose) = &mut *player;
    let chest = eye.point * Vec3::new(1.0, rules.chest_height, 1.0);
    **pose = HolderPose {
        eye: transform.transform_point(eye.point),
        chest: transform.transform_point(chest),
        feet: transform.translation,
        yaw: look.yaw,
    };
}

/// The item nearest the line of sight among `lying` (each an id and its
/// place), no farther along it than `limit` and no farther from it than
/// `slack`.
fn nearest_to_ray(
    origin: Vec3,
    direction: Vec3,
    limit: f32,
    slack: f32,
    lying: impl Iterator<Item = (ItemId, Vec3)>,
) -> Option<(ItemId, f32)> {
    lying
        .filter_map(|(id, at)| {
            let along = (at - origin).dot(direction);
            let off = (at - origin - direction * along).length();
            (along > 0.0 && along <= limit && off <= slack).then_some((off, id, along))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, id, along)| (id, along))
}

/// Starts picking an item up: the hand sets off, and the inventory is
/// asked when it is there.
struct PickUpAct {
    item: ItemId,
    action: ActionId,
    at: Vec3,
}

impl Act for PickUpAct {
    fn run(&self, world: &mut World, who: Entity) -> Result<(), String> {
        let now = world.resource::<Time>().elapsed_secs();
        let seconds = world.resource::<InteractTuning>().pick_up.seconds;
        let mut interact = world.get_mut::<Interact>(who).ok_or(String::new())?;
        interact.pick_up = Some(PickUp {
            item: self.item,
            action: self.action,
            at: self.at,
            started: now,
            seconds,
            taken: false,
        });
        interact.refused = None;
        Ok(())
    }
}

/// A pack on the ground while one is worn: the Gear screen opens, where
/// the two can be swapped.
struct OpenGearAct;

impl Act for OpenGearAct {
    fn run(&self, world: &mut World, _: Entity) -> Result<(), String> {
        world.write_message(OpenGear);
        Ok(())
    }
}

/// Puts down what is carried in both hands.
struct PutDownAct;

impl Act for PutDownAct {
    fn run(&self, world: &mut World, who: Entity) -> Result<(), String> {
        put_down(world, who)
    }
}

/// Stands what `who` carries in both hands on the ground ahead.
pub fn put_down(world: &mut World, who: Entity) -> Result<(), String> {
    let holder = *world.get::<Holder>(who).ok_or(String::new())?;
    let mut ground = world.get::<Ground>(who).cloned().unwrap_or_default();
    let done = world.resource_scope(|world, mut items: Mut<Items>| {
        let id = items.in_hands(holder).ok_or(String::new())?;
        let defs = world.resource::<Definitions>();
        commit(&mut items, defs, &mut ground, holder, id, ActionId::PutDown)
            .map_err(|reject| reject.text().to_owned())
    });
    if let Some(mut now) = world.get_mut::<Ground>(who) {
        *now = ground;
    }
    done
}

/// The line that puts down what is carried: the last of every target's
/// while the hands are full.
fn put_down_offer() -> Offer {
    Offer {
        id: "put down".to_owned(),
        verb: "Put down".to_owned(),
        blocked: None,
        act: Arc::new(PutDownAct),
    }
}

/// What the key offers for an item on the ground, from the data's lines:
/// those of them the item has at all (something carried only in the
/// hands has no "Pick up", something for the pocket no "Carry").
fn item_offers(view: &View, tuning: &InteractTuning, id: ItemId, at: Vec3) -> Vec<Offer> {
    let pack = view.is_pack(id);
    let lines = if pack {
        &tuning.pack_actions
    } else {
        &tuning.item_actions
    };
    let menu = actions(view, id);
    let full = view.items.in_hands(view.holder).is_some();
    lines
        .iter()
        .filter(|line| {
            let swap = pack && line.action == ActionId::Equip;
            menu.is_empty() || swap || menu.iter().any(|offered| offered.id == line.action)
        })
        .map(|line| {
            let swap = pack && line.action == ActionId::Equip && view.worn().is_some();
            let blocked = if swap {
                None
            } else {
                match menu.iter().find(|offered| offered.id == line.action) {
                    // With both hands full nothing more is picked up.
                    Some(_) if full => Some(Reject::HandsFull.text().to_owned()),
                    Some(offered) => offered.blocked.map(str::to_owned),
                    None => Some(Reject::OutOfReach.text().to_owned()),
                }
            };
            Offer {
                id: format!("{:?}", line.action),
                verb: line.verb.clone(),
                blocked,
                act: if swap {
                    Arc::new(OpenGearAct)
                } else {
                    Arc::new(PickUpAct {
                        item: id,
                        action: line.action,
                        at,
                    })
                },
            }
        })
        .collect()
}

/// The first source: the item the line of sight hits, or failing that
/// the one it passes closest to, among those in reach and not behind
/// anything.
#[allow(clippy::too_many_arguments)]
pub(super) fn look_for(
    spatial: SpatialQuery,
    rules: Res<Rules>,
    tuning: Res<InteractTuning>,
    look: Res<PlayerLook>,
    pointer: Res<PointerFree>,
    (items, defs): (Res<Items>, Res<Definitions>),
    lying: Query<(&WorldItem, &Transform)>,
    player: Single<(Entity, &Holder, &HolderPose, &Ground, &mut Candidates), With<Player>>,
) {
    let (entity, holder, pose, ground, mut candidates) = player.into_inner();
    if pointer.0 || ground.len() == 0 {
        return;
    }
    let direction = look.rotation() * Vec3::NEG_Z;
    let filter = SpatialQueryFilter::from_mask(GameLayer::interact_query_mask())
        .with_excluded_entities([entity]);
    // Reach is measured from the chest; the look sets out from the
    // eyes, that much farther from what lies on the ground.
    let reach = rules.reach + pose.eye.distance(pose.chest);
    let hit = Dir3::new(direction)
        .ok()
        .and_then(|dir| spatial.cast_ray(pose.eye, dir, reach, true, &filter));
    let found = hit
        .and_then(|hit| Some((lying.get(hit.entity).ok()?.0.0, hit.distance)))
        .or_else(|| {
            let limit = hit.map_or(reach, |hit| hit.distance + tuning.aim_slack);
            nearest_to_ray(
                pose.eye,
                direction,
                limit,
                tuning.aim_slack,
                lying.iter().map(|(item, at)| (item.0, at.translation)),
            )
        })
        .filter(|(id, _)| ground.contains(*id));
    let Some((id, distance)) = found else {
        return;
    };
    let Some(item) = items.get(id) else {
        return;
    };
    let view = View {
        items: &items,
        defs: &defs,
        ground,
        holder: *holder,
    };
    let at = lying
        .iter()
        .find(|(item, _)| item.0 == id)
        .map_or(Vec3::ZERO, |(_, at)| at.translation);
    candidates.0.push(Target {
        subject: Subject::Item(id),
        // Each kind of item remembers its own line: a jerrycan may be
        // carried and a wrench pocketed.
        kind: format!("item {}", defs.get(item.def).id),
        name: crate::inventory::fitting::name(view.items, &defs, id),
        offers: item_offers(&view, &tuning, id, at),
        distance,
    });
}

/// The highlight for a target: the offer it was on while the target stays
/// the same, the one last chosen for its kind when it is new, the first
/// otherwise.
fn highlight_for(
    before: Option<(&Target, usize)>,
    chosen: &HashMap<String, String>,
    target: &Target,
) -> usize {
    let same = before.filter(|(old, _)| old.subject == target.subject);
    let wanted = match same {
        Some((old, at)) => old.offers.get(at).map(|offer| &offer.id),
        None => chosen.get(&target.kind),
    };
    wanted
        .and_then(|id| target.offers.iter().position(|offer| &offer.id == id))
        .or(same.map(|(_, at)| at.min(target.offers.len().saturating_sub(1))))
        .unwrap_or(0)
}

/// The highlight after the wheel has turned `notches` (up is positive
/// and moves it up the list): one line a notch, stopping at the ends.
fn scrolled(highlight: usize, notches: f32, lines: usize) -> usize {
    let moved = highlight as i64 - notches.round() as i64;
    moved.clamp(0, lines.saturating_sub(1) as i64) as usize
}

/// Whether a refusal said of `before` still belongs on screen with the
/// look on `now`: not once it rests on something else. Looked away from
/// everything, it runs out its time and keeps nothing else alive.
fn refusal_stands(before: Option<&Target>, now: Option<&Target>) -> bool {
    match (before, now) {
        (Some(before), Some(now)) => before.subject == now.subject,
        (None, Some(_)) => false,
        (_, None) => true,
    }
}

/// A pause, a menu and a window losing the focus end a refusal: none is
/// left over to be read on coming back. (Losing it, not being without
/// it: a film's window never has the focus.)
pub(super) fn forget(
    pause: Option<Res<State<PauseState>>>,
    window: Option<Single<&Window, With<bevy::window::PrimaryWindow>>>,
    mut focused: Local<bool>,
    mut player: Single<&mut Interact, With<Player>>,
) {
    let now = window.is_none_or(|window| window.focused);
    let lost = *focused && !now;
    *focused = now;
    let away = pause.is_some_and(|state| *state.get() != PauseState::Running) || lost;
    if away && player.refused.is_some() {
        player.refused = None;
    }
}

type Chooser<'a> = (
    &'a mut Candidates,
    &'a mut Interact,
    &'a Carrying,
    Option<&'a Seated>,
    Option<&'a Using>,
);

/// Makes the nearest candidate the target and keeps the highlight on the
/// same offer.
pub(super) fn choose(player: Single<Chooser, With<Player>>) {
    let (mut candidates, mut interact, carrying, seated, using) = player.into_inner();
    let using = using.is_some_and(|using| using.0.is_some());
    if interact.using != using {
        interact.using = using;
    }
    let mut target = candidates
        .0
        .drain(..)
        .filter(|target| !target.offers.is_empty())
        .min_by(|a, b| a.distance.total_cmp(&b.distance));
    // With both hands full the last line of anything puts it down.
    if carrying.0.is_some()
        && seated.is_none()
        && let Some(target) = target.as_mut()
    {
        target.offers.push(put_down_offer());
    }
    let highlight = target.as_ref().map_or(0, |target| {
        let before = interact
            .target
            .as_ref()
            .map(|old| (old, interact.highlight));
        highlight_for(before, &interact.chosen, target)
    });
    if interact.target != target {
        // A refusal is about what was looked at when it was said.
        if interact.refused.is_some() && !refusal_stands(interact.target.as_ref(), target.as_ref())
        {
            interact.refused = None;
        }
        interact.target = target;
    }
    if interact.highlight != highlight {
        interact.highlight = highlight;
    }
}

/// The interact key and the wheel: moves the highlight, and does the
/// highlighted offer or says why not. In a seat a tap does that and a
/// hold gets out.
pub(super) fn press(
    mut commands: Commands,
    actions_now: Res<Actions>,
    time: Res<Time>,
    tuning: Res<InteractTuning>,
    player: Single<(Entity, &mut Interact, &Carrying, Option<&Seated>), With<Player>>,
) {
    let (who, mut interact, carrying, seated) = player.into_inner();
    let now = time.elapsed_secs();
    if interact
        .refused
        .as_ref()
        .is_some_and(|refusal| now >= refusal.until)
    {
        interact.refused = None;
    }
    if interact.selecting() && actions_now.scroll != 0.0 {
        let lines = interact.target.as_ref().map_or(0, |t| t.offers.len());
        let highlight = scrolled(interact.highlight, actions_now.scroll, lines);
        if interact.highlight != highlight {
            interact.highlight = highlight;
        }
    }
    let pressed = match seated {
        None => {
            interact.held_since = None;
            actions_now.interact
        }
        // Being carried to or from the seat, the key waits.
        Some(seated) if !seated.riding() => {
            interact.held_since = None;
            false
        }
        Some(_) => {
            if actions_now.interact {
                interact.held_since = Some(now);
            }
            match interact.held_since {
                // Let go before the hold was up: a tap.
                Some(_) if !actions_now.interact_held => {
                    interact.held_since = None;
                    true
                }
                Some(since) if now - since >= tuning.get_out_hold => {
                    interact.held_since = None;
                    commands.queue(move |world: &mut World| {
                        if let Err(why) = seat::get_out(world, who) {
                            refuse(world, who, why);
                        }
                    });
                    false
                }
                _ => false,
            }
        }
    };
    if !pressed || interact.busy() {
        return;
    }
    let Some((kind, offer)) = interact.target.as_ref().and_then(|target| {
        Some((
            target.kind.clone(),
            target.offers.get(interact.highlight)?.clone(),
        ))
    }) else {
        // Nothing to work on: what is carried is put down.
        if carrying.0.is_some() && seated.is_none() {
            commands.queue(move |world: &mut World| {
                if let Err(why) = put_down(world, who) {
                    refuse(world, who, why);
                }
            });
        }
        return;
    };
    interact.chosen.insert(kind, offer.id.clone());
    match offer.blocked {
        Some(why) => interact.refuse(why, now, &tuning),
        None => {
            interact.refused = None;
            commands.queue(move |world: &mut World| {
                if let Err(why) = offer.act.run(world, who) {
                    refuse(world, who, why);
                }
            });
        }
    }
}

/// Carries a pick-up through: the item enters the inventory when the hand
/// is on it, not when the key is pressed.
pub(super) fn pick_up(
    time: Res<Time>,
    tuning: Res<InteractTuning>,
    mut items: ResMut<Items>,
    defs: Res<Definitions>,
    player: Single<(&Holder, &mut Ground, &mut Interact), With<Player>>,
) {
    let (holder, mut ground, mut interact) = player.into_inner();
    let Some(mut pick_up) = interact.pick_up else {
        return;
    };
    let now = time.elapsed_secs();
    let since = now - pick_up.started;
    if !pick_up.taken && since >= pick_up.seconds * tuning.pick_up.contact {
        pick_up.taken = true;
        let done = commit(
            &mut items,
            &defs,
            &mut ground,
            *holder,
            pick_up.item,
            pick_up.action,
        );
        if let Err(reject) = done {
            interact.refuse(reject.text(), now, &tuning);
        }
    }
    interact.pick_up = (since < pick_up.seconds).then_some(pick_up);
}

type Stooping<'a> = (
    &'a Transform,
    &'a Interact,
    &'a Posture,
    &'a mut Stance,
    &'a mut Locomotion,
);

/// Shows a pick-up on the body: it stoops, bends its back and puts its
/// hand out, and goes no faster than a walk meanwhile. Lying down, only
/// the arm reaches.
pub(super) fn show_pick_up(
    time: Res<Time>,
    tuning: Res<InteractTuning>,
    player: Single<Stooping, With<Player>>,
    mut body: Single<&mut Reach, With<PlayerBody>>,
) {
    let (transform, interact, posture, mut stance, mut locomotion) = player.into_inner();
    let hand = interact.pick_up.as_ref().map(|pick_up| {
        pick_up_hand_target(
            pick_up,
            &tuning.pick_up,
            transform.translation,
            time.elapsed_secs(),
        )
    });
    let on_feet = !posture.low();
    let (stoop, reach) = match hand {
        Some(hand) => {
            let low = if on_feet { hand.low } else { 0.0 };
            // Down until the hand is there, then up again.
            let going = interact.pick_up.is_some_and(|pick_up| !pick_up.taken);
            (
                if going {
                    tuning.pick_up.stoop * low
                } else {
                    0.0
                },
                Reach {
                    amount: hand.amount,
                    bend: tuning.pick_up.bend_degrees.to_radians() * low,
                    target: hand.at,
                },
            )
        }
        None => (0.0, Reach::default()),
    };
    if stance.stoop != stoop {
        stance.stoop = stoop;
    }
    if locomotion.busy != hand.is_some() {
        locomotion.busy = hand.is_some();
    }
    if **body != reach {
        **body = reach;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_finds_the_nearest_to_its_line() {
        let origin = Vec3::new(0.0, 1.7, 0.0);
        let direction = Vec3::new(0.0, -0.6, -0.8);
        let on_line = origin + direction * 1.5;
        let lying = [
            (ItemId(1), on_line + Vec3::X * 0.08),
            (ItemId(2), on_line + Vec3::X * 0.03),
            (ItemId(3), on_line + Vec3::X * 0.5),
            (ItemId(4), origin - direction),
        ];
        let find =
            |limit, slack| nearest_to_ray(origin, direction, limit, slack, lying.into_iter());
        assert_eq!(find(2.0, 0.1).map(|(id, _)| id), Some(ItemId(2)));
        assert!((find(2.0, 0.1).unwrap().1 - 1.5).abs() < 1e-4);
        assert_eq!(find(1.0, 0.1), None, "nothing behind what stops the look");
        assert_eq!(find(2.0, 0.01), None);
    }

    struct Nothing;

    impl Act for Nothing {
        fn run(&self, _: &mut World, _: Entity) -> Result<(), String> {
            Ok(())
        }
    }

    fn door(subject: u32, verbs: &[(&str, &str)]) -> Target {
        Target {
            subject: Subject::Item(ItemId(subject)),
            kind: "door".to_owned(),
            name: "Door".to_owned(),
            offers: verbs
                .iter()
                .map(|(id, verb)| Offer {
                    id: (*id).to_owned(),
                    verb: (*verb).to_owned(),
                    blocked: None,
                    act: Arc::new(Nothing),
                })
                .collect(),
            distance: 1.0,
        }
    }

    /// The wheel moves the highlight a line a notch and stops at the
    /// ends.
    #[test]
    fn the_wheel_moves_the_highlight_and_stops() {
        assert_eq!(scrolled(0, -1.0, 2), 1, "down a notch, down a line");
        assert_eq!(scrolled(1, -1.0, 2), 1, "no wrapping at the bottom");
        assert_eq!(scrolled(1, 1.0, 2), 0);
        assert_eq!(scrolled(0, 1.0, 2), 0, "nor at the top");
        assert_eq!(scrolled(0, -3.0, 6), 3);
        assert_eq!(scrolled(4, -9.0, 6), 5);
        assert_eq!(scrolled(0, -1.0, 1), 0);
    }

    /// A refusal goes when the look comes to rest on something else, and
    /// stays, for its own time, on the same thing or on nothing.
    #[test]
    fn a_refusal_does_not_outlive_its_target() {
        let door = door(1, &[("toggle", "Open")]);
        let same = door.clone();
        let other = super::tests::door(2, &[("toggle", "Open")]);
        assert!(refusal_stands(Some(&door), Some(&same)));
        assert!(!refusal_stands(Some(&door), Some(&other)));
        assert!(refusal_stands(Some(&door), None));
        assert!(!refusal_stands(None, Some(&other)));
        assert!(refusal_stands(None, None));
    }

    /// The wheel is the selector's only while it shows a choice: not
    /// with one line, not while something is done, not under a refusal.
    #[test]
    fn the_wheel_is_given_back_without_a_choice() {
        let mut interact = Interact {
            target: Some(door(1, &[("toggle", "Open"), ("sit", "Get in")])),
            ..default()
        };
        assert!(interact.selecting());
        interact.using = true;
        assert!(!interact.selecting(), "an item is in use");
        interact.using = false;
        interact.refused = Some(Refusal {
            text: "Hands full".to_owned(),
            until: 1.0,
        });
        assert!(!interact.selecting(), "a refusal has the space");
        interact.refused = None;
        interact.target = Some(door(1, &[("toggle", "Open")]));
        assert!(!interact.selecting(), "one line is no choice");
        interact.target = None;
        assert!(!interact.selecting());
    }

    /// The highlight stays on its offer while the target is looked at,
    /// and a new target of a kind starts on what was last chosen for it.
    #[test]
    fn the_highlight_is_remembered_by_kind() {
        let closed = door(1, &[("toggle", "Open"), ("sit", "Get in")]);
        let mut chosen = HashMap::new();
        assert_eq!(highlight_for(None, &chosen, &closed), 0);
        // The door opens under the highlight: the line keeps its place.
        let open = door(1, &[("toggle", "Close"), ("sit", "Get in")]);
        assert_eq!(highlight_for(Some((&closed, 1)), &chosen, &open), 1);
        // Somebody takes the seat: the line is gone, the highlight falls
        // back onto what is left.
        let taken = door(1, &[("toggle", "Close")]);
        assert_eq!(highlight_for(Some((&open, 1)), &chosen, &taken), 0);
        // Another door, after "Get in" was last chosen on a door.
        chosen.insert("door".to_owned(), "sit".to_owned());
        let other = door(2, &[("toggle", "Open"), ("sit", "Get in")]);
        assert_eq!(highlight_for(Some((&open, 0)), &chosen, &other), 1);
        assert_eq!(highlight_for(None, &chosen, &taken), 0);
    }

    /// The hand goes out to the item by the contact and is back at the
    /// end; only what lies low is stooped for.
    #[test]
    fn the_hand_goes_out_and_back() {
        let tuning = InteractTuning::from_repository().pick_up;
        let pick_up = PickUp {
            item: ItemId(1),
            action: ActionId::Take,
            at: Vec3::new(0.0, 10.0, -1.0),
            started: 5.0,
            seconds: tuning.seconds,
            taken: false,
        };
        let feet = Vec3::new(0.0, 10.0, 0.0);
        let at =
            |share: f32| pick_up_hand_target(&pick_up, &tuning, feet, 5.0 + tuning.seconds * share);
        assert_eq!(at(0.0).amount, 0.0);
        assert!((at(tuning.contact).amount - 1.0).abs() < 1e-5);
        assert!(at(1.0).amount.abs() < 1e-5);
        let mut last = 0.0;
        for step in 0..=20 {
            let amount = at(tuning.contact * step as f32 / 20.0).amount;
            assert!(
                amount >= last,
                "the hand does not go back before the contact"
            );
            last = amount;
        }
        assert_eq!(at(0.3).low, 1.0, "on the ground");
        let table =
            pick_up_hand_target(&pick_up, &tuning, feet - Vec3::Y * tuning.stoop_below, 5.0);
        assert_eq!(table.low, 0.0, "nothing at hand height is stooped for");
    }
}
