/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What makes an item a weapon, a part of one, or something parts fit
//! (handoff W1). A weapon is a tree of part items: the base item has
//! slots, a part fits a slot by its interface tag and may have slots of
//! its own. Everything about a particular model (its nodes, its clips,
//! where it sits) is named here, in data, and nowhere in the code.

use bevy::prelude::*;
use serde::Deserialize;

/// The classes of weapon, as Escape from Tarkov sorts them.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum WeaponClass {
    AssaultRifle,
    AssaultCarbine,
    LightMachineGun,
    SubmachineGun,
    Shotgun,
    MarksmanRifle,
    SniperRifle,
    GrenadeLauncher,
    Pistol,
    Revolver,
}

impl WeaponClass {
    pub fn label(self) -> &'static str {
        match self {
            Self::AssaultRifle => "Assault rifle",
            Self::AssaultCarbine => "Assault carbine",
            Self::LightMachineGun => "Light machine gun",
            Self::SubmachineGun => "Submachine gun",
            Self::Shotgun => "Shotgun",
            Self::MarksmanRifle => "Marksman rifle",
            Self::SniperRifle => "Sniper rifle",
            Self::GrenadeLauncher => "Grenade launcher",
            Self::Pistol => "Pistol",
            Self::Revolver => "Revolver",
        }
    }
}

/// A position of the selector.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum FireMode {
    Safe,
    Semi,
    Burst,
    Auto,
}

impl FireMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Safe => "Safe",
            Self::Semi => "Semi",
            Self::Burst => "Burst",
            Self::Auto => "Auto",
        }
    }
}

/// How something that moves on a part gets from one of its values to
/// another.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub enum Motion {
    /// Two values and a clip of the part's model each way: `to_moved`
    /// from value 0 (the model's rest pose) to value 1, `to_rest` back.
    Clips {
        to_moved: String,
        to_rest: String,
        /// Seconds the part's own clip waits before it starts, on the
        /// way to value 1 and on the way back.
        #[serde(default)]
        delay: (f32, f32),
        /// Clips of the part this one is fitted to, played with it from
        /// the start (a magazine's release button), on the way to value 1
        /// and on the way back.
        #[serde(default)]
        with: Option<(String, String)>,
    },
    /// Two values: at value 1 each node is `travel` (metres, in its
    /// parent's space) from where it rests, reached in `seconds`.
    Slide {
        nodes: Vec<String>,
        travel: (f32, f32, f32),
        seconds: f32,
    },
    /// Any number of values: the node is turned from its rest pose about
    /// `axis` (its own space) by the value's `degrees`, eased over
    /// `seconds`.
    Turn {
        node: String,
        axis: (f32, f32, f32),
        degrees: Vec<f32>,
        seconds: f32,
    },
}

/// The weapon keys that work a part while the weapon is in the hands
/// (handoff W3, `Settings.controls.weapon_keys`).
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum PartKey {
    FoldStock,
    StockLength,
}

/// How a state is worked with the weapon in the hands: the key that
/// steps it and the contact point of its part the left hand goes to.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Handled {
    pub key: PartKey,
    pub contact: String,
}

/// Something on a part that stays where it is put: a hinge, a slide, a
/// leaf, a lever. Its value is kept on the instance.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct StateDef {
    pub id: String,
    pub label: String,
    /// What each value is called; the first is the model's rest pose.
    pub values: Vec<String>,
    pub motion: Motion,
    /// What the Modding window's button calls the action that brings it
    /// to each value ("Unfold stock", "Fold stock"). Without it the window
    /// has no button for the state.
    #[serde(default)]
    pub menu: Option<Vec<String>>,
    /// The weapon key that steps it while the weapon is in the hands,
    /// and where the hand goes to do it.
    #[serde(default)]
    pub handled: Option<Handled>,
    /// It is not worked at all: it is where this says (`weapon::sights`).
    #[serde(default)]
    pub stands: Option<Stands>,
}

/// When a state that nobody works is at its second value.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stands {
    /// While its part is on a weapon with no optic fitted: a folding
    /// iron sight.
    WithoutOptic,
}

/// A clip played once that is not a move between two values of one state
/// (the bolt drawn back and let go, the trigger pulled with the hammer).
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct CycleDef {
    pub id: String,
    pub label: String,
    pub clip: String,
    /// States of this part, by id, that must have these values first.
    #[serde(default)]
    pub needs: Vec<(String, u8)>,
    /// States of this part that have these values once it has played.
    #[serde(default)]
    pub sets: Vec<(String, u8)>,
}

/// Which hand a contact point is for.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hand {
    Right,
    Left,
    Either,
}

/// A place on a part where a hand goes (handoff W1, step 4b; used by the
/// IK of W3). The frame is the palm's, or for a control the fingertip
/// pad's: its origin lies on the part's surface, +Y points out of that
/// surface (through the back of the hand), +Z the way the fingers point
/// and +X to the thumb's side of a right hand (the little finger's of a
/// left one). See `docs/decisions/0033-weapon-parts.md`.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Contact {
    pub name: String,
    pub hand: Hand,
    /// The node of the part's model it rides on; the part's root without.
    #[serde(default)]
    pub node: Option<String>,
    /// Metres, in that node's space.
    pub position: (f32, f32, f32),
    /// Degrees about X, Y and Z, in that order, in that node's space.
    #[serde(default)]
    pub rotation: (f32, f32, f32),
}

impl Contact {
    /// The contact's frame in the space of the node it rides on.
    pub fn frame(&self) -> Transform {
        let (x, y, z) = self.rotation;
        Transform {
            translation: Vec3::from(self.position),
            rotation: Quat::from_euler(
                EulerRot::XYZ,
                x.to_radians(),
                y.to_radians(),
                z.to_radians(),
            ),
            scale: Vec3::ONE,
        }
    }
}

/// On the base item of a weapon.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct WeaponDef {
    /// What the weapon is called once something is fitted to it; alone,
    /// it goes by its item's own name (a bare receiver).
    #[serde(default)]
    pub name: Option<String>,
    pub class: WeaponClass,
    pub calibre: String,
    /// The calibre as it is written out; `calibre` itself without.
    #[serde(default)]
    pub calibre_name: Option<String>,
    pub fire_modes: Vec<FireMode>,
    /// The state, by id, whose value is the place in `fire_modes` the
    /// selector is at.
    #[serde(default)]
    pub selector: Option<String>,
    #[serde(default)]
    pub states: Vec<StateDef>,
    #[serde(default)]
    pub cycles: Vec<CycleDef>,
    #[serde(default)]
    pub contacts: Vec<Contact>,
    /// Seconds it takes to come from the ready to the eye (handoff W3).
    /// The weapon's own, so that a heavy build can be slower (W5).
    #[serde(default = "aim_seconds")]
    pub aim_seconds: f32,
    /// How far in front of the eye the near end of its sight line is
    /// held at the eye, metres (handoff W3a): the same on every body.
    #[serde(default = "eye_relief_m")]
    pub eye_relief_m: f32,
    /// The item id of the load its figures are read with where no round
    /// is to hand (the Modding window's muzzle velocity and accuracy).
    #[serde(default)]
    pub reference_load: Option<String>,
    /// How it loads and fires itself (handoff W4). A weapon without one
    /// has no action: it is looked at and carried.
    #[serde(default)]
    pub action: Option<ActionDef>,
}

/// The action of a self-loading weapon: its rate, and which moving
/// parts of the weapon's tree stand for what (`weapon::action`). Each
/// state is named by its id and may be on the weapon or on any part
/// fitted to it; its first value is the action at rest (hammer cocked,
/// catch released, trigger forward, bolt forward).
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct ActionDef {
    /// Rounds a minute while the trigger is held on a mode that repeats.
    pub rate_rpm: f32,
    pub hammer: String,
    pub trigger: String,
    pub bolt_catch: String,
    pub bolt: String,
    /// The slot of the weapon that takes the magazine, by id.
    pub magazine: String,
    /// The cycle, by id and anywhere in the tree, that is played when
    /// it is charged.
    pub charge: String,
    /// Seconds the bolt takes to go back and forward again in a shot.
    #[serde(default = "stroke_seconds")]
    pub stroke_seconds: f32,
    /// Metres at which its sights are zeroed: where the bullet crosses
    /// the line of sight.
    #[serde(default = "zero_m")]
    pub zero_m: f32,
}

fn stroke_seconds() -> f32 {
    0.07
}

fn zero_m() -> f32 {
    50.0
}

fn aim_seconds() -> f32 {
    0.25
}

fn eye_relief_m() -> f32 {
    0.09
}

/// A point the Modding window joins a slot's cell to (handoff W2): a
/// place in the space of a node of a model, or of the model's root where
/// no node is named. Metres. The side seen first is the model's -X.
#[derive(Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Anchor {
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default)]
    pub position: (f32, f32, f32),
}

/// How the Modding window sets out a slot's cell about its point
/// (`docs/ui/gear/modding/README.md`, "Attachment projection and
/// placement").
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Callout {
    /// Where the cell would like to be from its point, seen side-on with
    /// the muzzle to the left: pixels of the 978 by 652 view, +Y down.
    pub offset: (f32, f32),
    /// Its place in the fan the cells open into when the weapon is seen
    /// end-on and their points fall together: below zero towards the
    /// muzzle, above towards the butt.
    #[serde(default)]
    pub fan: f32,
    /// Its place in the one Tab order.
    #[serde(default = "last")]
    pub order: u8,
}

fn last() -> u8 {
    u8::MAX
}

impl Default for Callout {
    fn default() -> Self {
        Self {
            offset: (0.0, -140.0),
            fan: 0.0,
            order: last(),
        }
    }
}

/// A place parts fit.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct SlotDef {
    pub id: String,
    pub label: String,
    /// The interface tags it takes.
    pub accepts: Vec<String>,
    #[serde(default)]
    pub required: bool,
    /// How long fitting takes. Not used yet: fitting is instant.
    #[serde(default)]
    pub seconds: f32,
    /// The item, by id, that whoever changes what is in the slot must
    /// carry (`inventory::modding`).
    #[serde(default)]
    pub needs_tool: Option<String>,
    /// Where the slot is pointed at while it is empty, on the part that
    /// has it. Filled, it is pointed at where the fitted part says
    /// ([`PartDef::anchor`]).
    #[serde(default)]
    pub anchor: Anchor,
    #[serde(default)]
    pub callout: Callout,
}

/// Something a part needs of the tree it is fitted into: some part there
/// that [`PartDef::provides`] the tag (a long handguard needs a barrel
/// long enough to carry it).
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct Requirement {
    pub tag: String,
    /// What is said when it is not met: "Needs 16 in barrel".
    pub reason: String,
}

/// Where a fitted part's model sits.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub enum Placement {
    /// At this translation (metres) from the origin of the weapon's base
    /// item, not turned and at unit scale.
    OnRoot((f32, f32, f32)),
    /// On this node of the part it is fitted to, not moved from it.
    OnSocket(String),
}

/// What a fitted part adds to the cells its weapon takes.
#[derive(Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Extends {
    #[serde(default)]
    pub columns: u8,
    /// Rows do not add up: the weapon is as many rows taller as the most
    /// any one part adds.
    #[serde(default)]
    pub rows: u8,
    /// It adds nothing while this state, of the part or of the nearest
    /// part above it in the tree that has one of that id, is off its
    /// rest value (a stock folded on its hinge).
    #[serde(default)]
    pub unless: Option<String>,
}

/// How the cells of a group are worked out when this part is its root,
/// loose (`docs/ui/gear/modding/README.md`).
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Detached {
    /// The largest size among its parts on each axis.
    #[default]
    Largest,
    /// As a weapon's: its own size and what its parts add.
    Sum,
}

/// On anything that fits a slot.
#[derive(Deserialize, Clone, PartialEq, Debug)]
pub struct PartDef {
    /// The one interface tag it fits.
    pub fits: String,
    pub placement: Placement,
    #[serde(default)]
    pub extends: Extends,
    #[serde(default)]
    pub detached: Detached,
    /// Nodes of the part it is fitted to that are hidden while it is.
    #[serde(default)]
    pub hides: Vec<String>,
    #[serde(default)]
    pub states: Vec<StateDef>,
    #[serde(default)]
    pub cycles: Vec<CycleDef>,
    #[serde(default)]
    pub contacts: Vec<Contact>,
    /// It is an optic: with one on a weapon the folding iron sights lie
    /// down.
    #[serde(default)]
    pub optic: bool,
    /// Where its slot is pointed at while it is fitted, on its own model;
    /// its origin without.
    #[serde(default)]
    pub anchor: Anchor,
    /// What it needs of the tree it is fitted into.
    #[serde(default)]
    pub requires: Vec<Requirement>,
    /// The tags it meets of what other parts require.
    #[serde(default)]
    pub provides: Vec<String>,
    /// What it does to the weapon's handling (handoff W2, step 4). Read
    /// by nothing yet: W4 to W6 give them their meaning, and the Modding
    /// window shows a dash until then.
    #[serde(default)]
    pub ergonomics: Option<f32>,
    #[serde(default)]
    pub recoil: Option<f32>,
    #[serde(default)]
    pub accuracy_moa: Option<f32>,
    #[serde(default)]
    pub velocity_ms: Option<f32>,
    /// The share of a load's listed speed a bullet leaves it with: a
    /// barrel shorter than the one loads are listed for (handoff W4).
    #[serde(default)]
    pub velocity_factor: Option<f32>,
    /// It is a suppressor: a shot through it is told as suppressed.
    #[serde(default)]
    pub suppressor: bool,
}
