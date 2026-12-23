/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The gear lever's gate. The knob is where the lever leans (degrees:
//! across the gate and fore and aft, as `dash.gear` stores the lever's
//! poses), and it moves along the gate only: across in the neutral
//! channel, and fore or aft in a slot. So no slot is reached from another
//! without passing through neutral.

use bevy::prelude::*;

use crate::vehicle::definition::{
    controls::Gate,
    powertrain::{Gear, GearLever, Lean},
};

/// The knob counts as in the channel within this of it, degrees.
const IN_CHANNEL: f32 = 1e-3;

/// One slot: its gear, the plane it is in and how far the lever leans at
/// its end, from the channel (negative forward).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub gear: Gear,
    pub across: f32,
    pub throw: f32,
}

/// The gate, read out of the lever's stored poses.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// Where the lever rests in neutral.
    pub neutral: Lean,
    pub slots: Vec<Slot>,
    /// The channel's ends, across.
    pub ends: (f32, f32),
    /// The distance between two planes, and the longest throw.
    pub spacing: f32,
    pub throw: f32,
}

impl Shape {
    pub fn of(lever: &GearLever) -> Self {
        let neutral = lever.neutral;
        let slots: Vec<Slot> = Gear::ALL
            .into_iter()
            .filter(|gear| *gear != Gear::Neutral)
            .map(|gear| {
                let lean = lever.pose(gear);
                Slot {
                    gear,
                    across: lean.across,
                    throw: lean.fore - neutral.fore,
                }
            })
            .collect();
        let planes = slots.iter().map(|slot| slot.across);
        let ends = (
            planes.clone().fold(neutral.across, f32::min),
            planes.clone().fold(neutral.across, f32::max),
        );
        let mut sorted: Vec<f32> = planes.collect();
        sorted.sort_by(f32::total_cmp);
        sorted.dedup();
        let spacing = sorted
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .fold(f32::INFINITY, f32::min);
        let throw = slots
            .iter()
            .map(|slot| slot.throw.abs())
            .fold(0.0, f32::max);
        Self {
            neutral,
            slots,
            ends,
            spacing: if spacing.is_finite() { spacing } else { 1.0 },
            throw: throw.max(1e-3),
        }
    }

    /// Where the knob is with `gear` in.
    pub fn rest(&self, gear: Gear) -> Lean {
        self.slots
            .iter()
            .find(|slot| slot.gear == gear)
            .map_or(self.neutral, |slot| Lean {
                fore: self.neutral.fore + slot.throw,
                across: slot.across,
            })
    }

    /// The slot the knob is in, if it is out of the channel.
    pub fn slot(&self, knob: Lean) -> Option<&Slot> {
        let fore = knob.fore - self.neutral.fore;
        if fore.abs() <= IN_CHANNEL {
            return None;
        }
        self.slots
            .iter()
            .filter(|slot| slot.throw * fore > 0.0)
            .min_by(|a, b| {
                (a.across - knob.across)
                    .abs()
                    .total_cmp(&(b.across - knob.across).abs())
            })
    }

    /// How far down its slot the knob is, 0 (the channel) to 1 (the end).
    pub fn depth(&self, knob: Lean) -> f32 {
        self.slot(knob)
            .map_or(0.0, |slot| (knob.fore - self.neutral.fore) / slot.throw)
    }

    /// The gear the lever asks for, given the one it asked for a moment
    /// ago: the slot's once the knob is `select` of the way down it, and
    /// until it has come back to `release`.
    pub fn asked(&self, gate: &Gate, knob: Lean, was: Gear) -> Gear {
        let Some(slot) = self.slot(knob) else {
            return Gear::Neutral;
        };
        let depth = self.depth(knob);
        let needed = if was == slot.gear {
            gate.release
        } else {
            gate.select
        };
        if depth >= needed {
            slot.gear
        } else {
            Gear::Neutral
        }
    }

    /// Moves the knob by `by` degrees (x across, y fore and aft) along
    /// the gate. A slot whose gear `refused` says will not go in stops
    /// the knob at its mouth; the gear that did so is handed back.
    pub fn moved(
        &self,
        gate: &Gate,
        knob: Lean,
        by: Vec2,
        refused: impl Fn(Gear) -> bool,
    ) -> (Lean, Option<Gear>) {
        let into = |slot: &Slot, fore: f32, was: f32| {
            // `fore` from the channel, the slot's way. A refused gear
            // lets the knob no deeper than the mouth, or than it is
            // already: it still comes out of a slot it was in.
            let depth = (fore / slot.throw).clamp(0.0, 1.0);
            let most = gate.mouth.max(was);
            if refused(slot.gear) && depth > most {
                (most * slot.throw, Some(slot.gear))
            } else {
                (depth * slot.throw, None)
            }
        };
        if let Some(slot) = self.slot(knob) {
            // In a slot: fore and aft only, as far as the channel.
            let (fore, stopped) =
                into(slot, knob.fore - self.neutral.fore + by.y, self.depth(knob));
            let knob = Lean {
                fore: self.neutral.fore + fore,
                across: slot.across,
            };
            return (knob, stopped);
        }
        // In the channel: across, and into a slot that is near enough
        // when the hand moves more fore and aft than across.
        let across = (knob.across + by.x).clamp(self.ends.0, self.ends.1);
        let near = self
            .slots
            .iter()
            .filter(|slot| slot.throw * by.y > 0.0)
            .filter(|slot| (slot.across - across).abs() <= gate.snap * self.spacing)
            .min_by(|a, b| {
                (a.across - across)
                    .abs()
                    .total_cmp(&(b.across - across).abs())
            });
        match near {
            Some(slot) if by.y.abs() > by.x.abs() => {
                let (fore, stopped) = into(slot, by.y, 0.0);
                let knob = Lean {
                    fore: self.neutral.fore + fore,
                    across: slot.across,
                };
                (knob, stopped)
            }
            _ => (
                Lean {
                    fore: self.neutral.fore,
                    across,
                },
                None,
            ),
        }
    }

    /// Degrees the knob moves for one count of the mouse, at a mouse
    /// sensitivity of 1.
    pub fn per_count(&self, gate: &Gate) -> f32 {
        2.0 * self.throw / (gate.throw_cm * gate.counts_per_cm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    fn gate() -> (Shape, Gate) {
        let chassis = jeep_def().chassis.as_ref().unwrap();
        (Shape::of(&chassis.dash.gear), chassis.controls.gate.clone())
    }

    /// Walks the knob by small steps and collects every gear asked for on
    /// the way.
    fn walk(shape: &Shape, gate: &Gate, mut knob: Lean, steps: &[(Vec2, usize)]) -> Vec<Gear> {
        let mut asked = vec![shape.asked(gate, knob, Gear::Neutral)];
        for &(by, times) in steps {
            for _ in 0..times {
                (knob, _) = shape.moved(gate, knob, by, |_| false);
                let gear = shape.asked(gate, knob, *asked.last().unwrap());
                if asked.last() != Some(&gear) {
                    asked.push(gear);
                }
            }
        }
        asked
    }

    #[test]
    fn the_jeep_has_five_slots_in_three_planes() {
        let (shape, _) = gate();
        assert_eq!(shape.slots.len(), 5);
        let mut planes: Vec<i32> = shape
            .slots
            .iter()
            .map(|slot| slot.across.round() as i32)
            .collect();
        planes.sort_unstable();
        planes.dedup();
        assert_eq!(planes.len(), 3);
        for gear in Gear::ALL {
            let rest = shape.rest(gear);
            assert_eq!(shape.asked(&gate().1, rest, Gear::Neutral), gear);
        }
    }

    /// From any slot to any other the lever asks for neutral in between,
    /// however the mouse is moved: a thousand random walks.
    #[test]
    fn no_slot_is_reached_without_passing_neutral() {
        let (shape, gate) = gate();
        let mut seed = 0x2545_f491_u32;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f32 / u32::MAX as f32) * 2.0 - 1.0
        };
        for _ in 0..1000 {
            let mut knob = shape.neutral;
            let mut was = Gear::Neutral;
            for _ in 0..400 {
                let by = Vec2::new(random(), random()) * 1.5;
                (knob, _) = shape.moved(&gate, knob, by, |_| false);
                let gear = shape.asked(&gate, knob, was);
                assert!(
                    gear == was || gear == Gear::Neutral || was == Gear::Neutral,
                    "{was:?} to {gear:?} at {knob:?}"
                );
                // The knob is always on the gate.
                let on_channel = (knob.fore - shape.neutral.fore).abs() <= IN_CHANNEL;
                let in_plane = shape
                    .slots
                    .iter()
                    .any(|slot| (slot.across - knob.across).abs() < 1e-4);
                assert!(on_channel || in_plane, "{knob:?} is off the gate");
                was = gear;
            }
        }
    }

    #[test]
    fn first_to_second_is_straight_back_through_neutral() {
        let (shape, gate) = gate();
        let first = shape.rest(Gear::First);
        let second = shape.rest(Gear::Second);
        let way = (second.fore - first.fore).signum();
        let asked = walk(&shape, &gate, first, &[(Vec2::new(0.0, way * 0.5), 40)]);
        assert_eq!(asked, [Gear::First, Gear::Neutral, Gear::Second]);
    }

    #[test]
    fn second_to_third_goes_across_the_channel() {
        let (shape, gate) = gate();
        let second = shape.rest(Gear::Second);
        let third = shape.rest(Gear::Third);
        let out = -(second.fore - shape.neutral.fore).signum();
        let across = (third.across - second.across).signum();
        let steps = [
            (Vec2::new(0.0, out * 0.5), 14),
            (Vec2::new(across * 0.5, 0.0), 10),
            (Vec2::new(0.0, out * 0.5), 20),
        ];
        assert_eq!(
            walk(&shape, &gate, second, &steps),
            [Gear::Second, Gear::Neutral, Gear::Third]
        );
    }

    /// A refused gear stops the knob at the slot's mouth and is named.
    #[test]
    fn a_refused_gear_stops_at_the_mouth() {
        let (shape, gate) = gate();
        let reverse = shape.rest(Gear::Reverse);
        let mut knob = Lean {
            fore: shape.neutral.fore,
            across: reverse.across,
        };
        let way = (reverse.fore - shape.neutral.fore).signum();
        let mut stopped = None;
        for _ in 0..40 {
            let (next, by) = shape.moved(&gate, knob, Vec2::new(0.0, way * 0.5), |gear| {
                gear == Gear::Reverse
            });
            knob = next;
            stopped = stopped.or(by);
        }
        assert_eq!(stopped, Some(Gear::Reverse));
        assert!((shape.depth(knob) - gate.mouth).abs() < 1e-4);
        assert_eq!(shape.asked(&gate, knob, Gear::Neutral), Gear::Neutral);
        // A lever that was home in a gear the box now refuses comes out
        // of it without a word, and does not go back in.
        let mut knob = reverse;
        for _ in 0..40 {
            let (next, by) = shape.moved(&gate, knob, Vec2::new(0.0, -way * 0.5), |gear| {
                gear == Gear::Reverse
            });
            assert_eq!(by, None);
            knob = next;
        }
        assert_eq!(shape.slot(knob), None);
        // Third, in the next plane, is not refused by that.
        let third = shape.rest(Gear::Third);
        let knob = Lean {
            fore: shape.neutral.fore,
            across: third.across,
        };
        let way = (third.fore - shape.neutral.fore).signum();
        let asked = walk(&shape, &gate, knob, &[(Vec2::new(0.0, way * 0.5), 40)]);
        assert_eq!(asked, [Gear::Neutral, Gear::Third]);
    }

    /// The whole throw, end to end, is the mouse travel the data gives.
    #[test]
    fn the_throw_is_twelve_centimetres_of_mouse() {
        let (shape, gate) = gate();
        let counts = 2.0 * shape.throw / shape.per_count(&gate);
        assert!((counts / gate.counts_per_cm - 12.0).abs() < 1e-3);
    }
}
