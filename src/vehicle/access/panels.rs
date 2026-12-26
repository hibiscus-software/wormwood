/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Panels: the doors, hood, tailgate, spare carrier, windshield and fuel
//! caps of a vehicle, each somewhere between closed and open.
//!
//! A panel moves by driving [`VehiclePose`], which every detail level and
//! the collision shapes read, or by playing the model's clips (the fuel
//! caps, at the level that has them). It takes its time from the data,
//! eased; asked again on the way, it turns round where it is. Its
//! collision shape is tried a little ahead of it: a panel that would meet
//! the player, the ground or anything else turns back, and one that meets
//! something on the way back too stays where it is. It never pushes.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::physics::GameLayer;

use super::super::{
    Vehicle,
    body::VehicleBody,
    definition::{Definitions, VehicleDef, access::Way},
    lod::{LevelRig, VehicleLevel, VehicleLod},
    pose::VehiclePose,
};
use super::seats::Occupants;

/// How far ahead of a panel its shape is tried, as a share of its travel.
const LOOK_AHEAD: f32 = 0.06;
/// A travel shorter than this share of the whole is not worth a message
/// (a door that met the player before it had moved).
const WORTH_SAYING: f32 = 0.02;

/// One panel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PanelState {
    /// How far through its travel in time, 0 closed to 1 open.
    progress: f32,
    /// Open is wanted.
    pub open: bool,
    /// Where this travel began.
    from: f32,
    /// It met something on this travel and turned back.
    turned_back: bool,
    /// The clip playing for it: opening, or closing.
    playing: Option<bool>,
}

/// What a step of a panel came to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arrived {
    /// Open or closed, having travelled this share of its way.
    At { open: bool, travelled: f32 },
}

impl PanelState {
    /// How far open it is, 0 to 1, as it is shown.
    pub fn fraction(&self) -> f32 {
        eased(self.progress)
    }

    pub fn moving(&self) -> bool {
        self.progress != f32::from(u8::from(self.open))
    }

    /// Fully open and staying there.
    pub fn is_open(&self) -> bool {
        self.open && !self.moving()
    }

    /// Fully closed and staying there.
    pub fn is_closed(&self) -> bool {
        !self.open && !self.moving()
    }

    /// Asks for the other end. On the way, it turns round where it is.
    pub fn toggle(&mut self) {
        self.set(!self.open);
    }

    pub fn set(&mut self, open: bool) {
        if self.open != open {
            self.open = open;
            self.from = self.progress;
            self.turned_back = false;
        }
    }

    /// Where it would be after `dt` of a travel that takes `seconds`.
    fn ahead(&self, dt: f32, seconds: f32) -> f32 {
        let step = dt / seconds;
        if self.open {
            (self.progress + step).min(1.0)
        } else {
            (self.progress - step).max(0.0)
        }
    }

    /// Moves on by `dt`. Says so when it arrives.
    pub fn step(&mut self, dt: f32, seconds: f32) -> Option<Arrived> {
        if !self.moving() {
            return None;
        }
        self.progress = self.ahead(dt, seconds);
        if self.moving() {
            return None;
        }
        self.turned_back = false;
        Some(Arrived::At {
            open: self.open,
            travelled: (self.progress - self.from).abs(),
        })
    }

    /// Something is in the way: turn back once, then wait.
    fn meet(&mut self) {
        if self.turned_back {
            return;
        }
        self.open = !self.open;
        self.from = self.progress;
        self.turned_back = true;
    }
}

/// A vehicle's panels, one for each of its definition's `panels`.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Panels(pub Vec<PanelState>);

impl Panels {
    pub fn closed(def: &VehicleDef) -> Self {
        Self(vec![PanelState::default(); def.panels.len()])
    }

    /// How far open a panel is, 0 to 1. This is what other code reads.
    pub fn fraction(&self, panel: usize) -> f32 {
        self.0.get(panel).map_or(0.0, PanelState::fraction)
    }

    /// Why a panel may not go that way now.
    pub fn refusal<'a>(&self, def: &'a VehicleDef, panel: usize, way: Way) -> Option<&'a str> {
        def.access.panels[panel]
            .needs
            .iter()
            .find(|(other, open, on, _)| {
                let applies = on.is_none_or(|on| on == way);
                let held = if *open {
                    self.0[*other].is_open()
                } else {
                    self.0[*other].is_closed()
                };
                applies && !held
            })
            .map(|(.., refusal)| refusal.as_str())
    }

    /// Why a panel may not go that way with these people aboard: what
    /// [`Self::refusal`] says, or someone in a seat it carries.
    pub fn barred<'a>(
        &self,
        def: &'a VehicleDef,
        panel: usize,
        way: Way,
        occupants: &Occupants,
    ) -> Option<&'a str> {
        self.refusal(def, panel, way).or_else(|| {
            let (seats, refusal) = def.access.panels[panel].empty.as_ref()?;
            seats
                .iter()
                .any(|&seat| !occupants.is_free(seat))
                .then_some(refusal.as_str())
        })
    }

    /// Why a seat cannot be sat in as the panels stand.
    pub fn seat_refusal<'a>(&self, def: &'a VehicleDef, seat: usize) -> Option<&'a str> {
        def.access.seats[seat]
            .needs
            .iter()
            .find(|(panel, open, _)| {
                if *open {
                    !self.0[*panel].is_open()
                } else {
                    !self.0[*panel].is_closed()
                }
            })
            .map(|(.., refusal)| refusal.as_str())
    }

    /// [`Self::toggle`], unless someone sits where the panel may not
    /// move under them.
    pub fn toggle_with<'a>(
        &mut self,
        def: &'a VehicleDef,
        panel: usize,
        occupants: &Occupants,
    ) -> Result<(), &'a str> {
        let way = if self.0[panel].open {
            Way::Close
        } else {
            Way::Open
        };
        if let Some(refusal) = self.barred(def, panel, way, occupants) {
            return Err(refusal);
        }
        self.0[panel].toggle();
        Ok(())
    }

    /// As [`Self::toggle_with`], with nobody aboard.
    #[cfg(test)]
    pub fn toggle<'a>(&mut self, def: &'a VehicleDef, panel: usize) -> Result<(), &'a str> {
        self.toggle_with(def, panel, &Occupants::default())
    }

    /// Asks for a panel to be open, opening what it needs first. True
    /// once it is.
    pub fn open_through(&mut self, def: &VehicleDef, panel: usize) -> bool {
        if self.0[panel].is_open() {
            return true;
        }
        for (other, open, on, _) in &def.access.panels[panel].needs {
            if on.is_some_and(|on| on != Way::Open) {
                continue;
            }
            let held = if *open {
                self.open_through(def, *other)
            } else {
                self.0[*other].set(false);
                self.0[*other].is_closed()
            };
            if !held {
                return false;
            }
        }
        self.0[panel].set(true);
        false
    }
}

/// A panel reached its open end.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct PanelOpened {
    pub vehicle: Entity,
    /// Index into the definition's `panels`.
    pub panel: usize,
    /// How fast it came, as a share of its full speed: 1 for a whole
    /// travel, less for one turned round on the way.
    pub speed: f32,
}

/// A panel reached its closed end.
#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct PanelClosed {
    pub vehicle: Entity,
    pub panel: usize,
    pub speed: f32,
}

/// The pose with a panel's parts where `fraction` puts them.
pub(crate) fn posed(def: &VehicleDef, pose: &mut VehiclePose, panel: usize, fraction: f32) {
    for &(part, closed, open) in &def.access.panels[panel].parts {
        pose.set_part(def, part, closed + (open - closed) * fraction);
    }
}

fn eased(progress: f32) -> f32 {
    let t = progress.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A vehicle whose panels may move.
type Moved<'a> = (
    Entity,
    &'a Vehicle,
    &'a mut Panels,
    &'a mut VehiclePose,
    &'a Transform,
    Option<(&'a Position, &'a Rotation)>,
    Option<&'a VehicleBody>,
    &'a VehicleLod,
);

/// Moves the panels that are on their way.
#[allow(clippy::too_many_arguments)]
pub(super) fn move_panels(
    time: Res<Time>,
    defs: Res<Definitions>,
    spatial: SpatialQuery,
    mut vehicles: Query<Moved>,
    shapes: Query<&Collider>,
    rigs: Query<&LevelRig>,
    mut players: Query<&mut AnimationPlayer>,
    (mut opened, mut closed): (MessageWriter<PanelOpened>, MessageWriter<PanelClosed>),
) {
    let dt = time.delta_secs();
    for (entity, vehicle, mut panels, mut pose, transform, physics, body, lod) in &mut vehicles {
        if !panels.0.iter().any(PanelState::moving) {
            continue;
        }
        let def = defs.get(vehicle.def);
        // Where the body is for the physics, which the shapes are in.
        let place = physics.map_or(*transform, |(position, rotation)| {
            Transform::from_translation(position.0).with_rotation(rotation.0)
        });
        let mut next = pose.clone();
        for at in 0..panels.0.len() {
            if !panels.0[at].moving() {
                continue;
            }
            let (rig, seconds) = (&def.access.panels[at], def.panels[at].seconds);
            if let (Some(sweep), Some(body)) = (rig.sweep, body)
                && let Ok(shape) = shapes.get(body.colliders[sweep])
            {
                let state = panels.0[at];
                let ahead = state.ahead(dt + LOOK_AHEAD * seconds, seconds);
                let mut tried = pose.clone();
                posed(def, &mut tried, at, eased(ahead));
                let local = tried.to_root(def, def.rig.collision[sweep]);
                let world = place * local;
                let mut excluded = body.colliders.clone();
                excluded.push(entity);
                let filter = SpatialQueryFilter::from_mask(GameLayer::panel_query_mask())
                    .with_excluded_entities(excluded);
                let met = !spatial
                    .shape_intersections(shape, world.translation, world.rotation, &filter)
                    .is_empty();
                if met {
                    panels.0[at].meet();
                    if panels.0[at].turned_back && panels.0[at].open == state.open {
                        // Met again on the way back: it waits.
                        continue;
                    }
                }
            }
            let state = &mut panels.0[at];
            let arrived = state.step(dt, seconds);
            posed(def, &mut next, at, state.fraction());
            // The clips, where the level that has them is there.
            if let Some((open, close)) = rig.clips
                && state.playing != Some(state.open)
                && let Some(clips) = lod
                    .holder(0)
                    .and_then(|holder| rigs.get(holder).ok())
                    .and_then(|rig| rig.clips.as_ref())
            {
                let (start, stop, at) = if state.open {
                    (open, close, state.progress)
                } else {
                    (close, open, 1.0 - state.progress)
                };
                clips.swap(stop, start, at * seconds, &mut players);
                state.playing = Some(state.open);
            }
            match arrived {
                Some(Arrived::At { travelled, .. }) if travelled < WORTH_SAYING => {}
                Some(Arrived::At {
                    open: true,
                    travelled,
                }) => {
                    opened.write(PanelOpened {
                        vehicle: entity,
                        panel: at,
                        speed: travelled,
                    });
                }
                Some(Arrived::At {
                    open: false,
                    travelled,
                }) => {
                    closed.write(PanelClosed {
                        vehicle: entity,
                        panel: at,
                        speed: travelled,
                    });
                }
                None => {}
            }
        }
        if *pose != next {
            *pose = next;
        }
    }
}

/// A level whose scene has just been taken in.
type NewLevel = (Added<LevelRig>, With<VehicleLevel>);

/// A level that has the clips has just arrived: a cap that stands open is
/// shown open.
pub(super) fn hold_clips(
    defs: Res<Definitions>,
    arrived: Query<(&ChildOf, &LevelRig), NewLevel>,
    mut vehicles: Query<(&Vehicle, &mut Panels)>,
    mut players: Query<&mut AnimationPlayer>,
) {
    for (parent, rig) in &arrived {
        let (Some(clips), Ok((vehicle, mut panels))) =
            (&rig.clips, vehicles.get_mut(parent.parent()))
        else {
            continue;
        };
        let def = defs.get(vehicle.def);
        for (at, state) in panels.0.iter_mut().enumerate() {
            let Some((open, close)) = def.access.panels[at].clips else {
                continue;
            };
            if state.progress > 0.0 {
                let seconds = def.panels[at].seconds;
                if state.open {
                    clips.swap(close, open, state.progress * seconds, &mut players);
                } else {
                    clips.swap(open, close, (1.0 - state.progress) * seconds, &mut players);
                }
                state.playing = Some(state.open);
            } else {
                state.playing = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A panel takes its time, eases, and stops at its ends.
    #[test]
    fn travel_stays_inside_its_range() {
        let mut panel = PanelState::default();
        assert!(panel.is_closed() && panel.step(0.1, 0.6).is_none());
        panel.toggle();
        let mut last = 0.0;
        let mut arrived = None;
        let mut steps = 0;
        while arrived.is_none() {
            arrived = panel.step(1.0 / 60.0, 0.6);
            let fraction = panel.fraction();
            assert!((0.0..=1.0).contains(&fraction) && fraction >= last);
            last = fraction;
            steps += 1;
            assert!(steps < 100);
        }
        // 0.6 s at 60 a second.
        assert!((35..=37).contains(&steps), "{steps} steps");
        assert_eq!(
            arrived,
            Some(Arrived::At {
                open: true,
                travelled: 1.0
            })
        );
        assert!(panel.is_open() && panel.fraction() == 1.0);
        // A long frame does not carry it past its end.
        panel.toggle();
        assert!(panel.step(5.0, 0.6).is_some());
        assert!(panel.is_closed() && panel.fraction() == 0.0);
    }

    /// A press on the way turns it round where it is.
    #[test]
    fn a_press_during_travel_reverses_it() {
        let mut panel = PanelState::default();
        panel.toggle();
        for _ in 0..18 {
            panel.step(1.0 / 60.0, 0.6);
        }
        let half = panel.fraction();
        assert!(half > 0.4 && half < 0.6, "{half}");
        panel.toggle();
        assert!(panel.moving() && !panel.open);
        panel.step(1.0 / 60.0, 0.6);
        assert!(panel.fraction() < half, "it goes back from where it was");
        let mut arrived = None;
        while arrived.is_none() {
            arrived = panel.step(1.0 / 60.0, 0.6);
        }
        let Some(Arrived::At { open, travelled }) = arrived else {
            unreachable!()
        };
        assert!(!open && travelled < 0.6, "a short travel says so");
    }

    /// Meeting something turns it back once; meeting something again it
    /// waits.
    #[test]
    fn a_met_panel_turns_back_once() {
        let mut panel = PanelState::default();
        panel.toggle();
        panel.step(0.2, 0.6);
        panel.meet();
        assert!(!panel.open && panel.turned_back);
        panel.meet();
        assert!(!panel.open, "it does not turn again");
        while panel.step(0.1, 0.6).is_none() {}
        assert!(panel.is_closed() && !panel.turned_back);
    }
}
