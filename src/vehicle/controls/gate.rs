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
//!
//! The hand that holds it is not kept to the gate (Cody, after handoff
//! V6: no walking the H with the mouse). It is dragged freely over the
//! gate's box, and the knob goes to the slot that lies that way
//! ([`Shape::dragged`]): forward and to the right of neutral is third
//! from wherever the lever was.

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

    /// Moves the hand on the knob by `by` degrees (x across, y fore and
    /// aft) freely over the gate's box, and puts the knob where the gate
    /// lets it be nearest that: in the channel while the hand is level
    /// with it, else in the slot on that side whose plane is nearest, as
    /// deep as the hand is. A slot whose gear `refused` says will not go
    /// in stops the knob at its mouth; the gear that did so is handed
    /// back. Returns the hand, then the knob.
    pub fn dragged(
        &self,
        gate: &Gate,
        hand: Lean,
        by: Vec2,
        refused: impl Fn(Gear) -> bool,
    ) -> (Lean, Lean, Option<Gear>) {
        let throws = self.slots.iter().map(|slot| slot.throw);
        let reach = (
            throws.clone().fold(0.0, f32::min),
            throws.fold(0.0, f32::max),
        );
        let fore = (hand.fore - self.neutral.fore + by.y).clamp(reach.0, reach.1);
        let hand = Lean {
            fore: self.neutral.fore + fore,
            across: (hand.across + by.x).clamp(self.ends.0, self.ends.1),
        };
        let Some(slot) = self.slot(hand) else {
            return (
                hand,
                Lean {
                    fore: self.neutral.fore,
                    ..hand
                },
                None,
            );
        };
        let depth = (fore / slot.throw).clamp(0.0, 1.0);
        let (depth, stopped) = if refused(slot.gear) && depth > gate.mouth {
            (gate.mouth, Some(slot.gear))
        } else {
            (depth, None)
        };
        let knob = Lean {
            fore: self.neutral.fore + depth * slot.throw,
            across: slot.across,
        };
        (hand, knob, stopped)
    }

    /// The gear a gearbox that changes by itself takes next, from the
    /// engine's speed with `gear` in: the next up above `up_rpm`, the
    /// next down below `down_rpm`, among the forward gears only. First
    /// has no synchromesh, so it is gone down to only when `slow`.
    pub fn automatic(gate: &Gate, gear: Gear, rpm: f32, slow: bool) -> Gear {
        match gear {
            Gear::Reverse | Gear::Neutral => gear,
            _ if rpm > gate.auto_up_rpm => gear.stepped(1),
            Gear::Second if !slow => gear,
            Gear::First => gear,
            _ if rpm < gate.auto_down_rpm => gear.stepped(-1),
            _ => gear,
        }
    }

    /// Degrees the knob moves for one count of the mouse, at a shifter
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

    /// Drags the hand by small steps and collects every gear asked for
    /// on the way.
    fn walk(shape: &Shape, gate: &Gate, mut hand: Lean, steps: &[(Vec2, usize)]) -> Vec<Gear> {
        let mut asked = vec![shape.asked(gate, hand, Gear::Neutral)];
        for &(by, times) in steps {
            for _ in 0..times {
                let knob;
                (hand, knob, _) = shape.dragged(gate, hand, by, |_| false);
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

    /// However the hand is dragged, the knob is on the gate: in the
    /// channel or in a slot's plane. A thousand random walks.
    #[test]
    fn the_knob_stays_on_the_gate() {
        let (shape, gate) = gate();
        let mut seed = 0x2545_f491_u32;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            (seed as f32 / u32::MAX as f32) * 2.0 - 1.0
        };
        for _ in 0..1000 {
            let mut hand = shape.neutral;
            for _ in 0..400 {
                let by = Vec2::new(random(), random()) * 1.5;
                let knob;
                (hand, knob, _) = shape.dragged(&gate, hand, by, |_| false);
                let on_channel = (knob.fore - shape.neutral.fore).abs() <= IN_CHANNEL;
                let in_plane = shape
                    .slots
                    .iter()
                    .any(|slot| (slot.across - knob.across).abs() < 1e-4);
                assert!(on_channel || in_plane, "{knob:?} is off the gate");
                assert!(shape.depth(knob) <= 1.0 + 1e-4);
            }
        }
    }

    /// From neutral, a straight drag towards where a gear is gets that
    /// gear, and nothing else on the way.
    #[test]
    fn a_drag_towards_a_gear_gets_it() {
        let (shape, gate) = gate();
        for slot in &shape.slots {
            let rest = shape.rest(slot.gear);
            let way = Vec2::new(
                rest.across - shape.neutral.across,
                rest.fore - shape.neutral.fore,
            ) / 40.0;
            let asked = walk(&shape, &gate, shape.neutral, &[(way, 40)]);
            assert_eq!(asked, [Gear::Neutral, slot.gear], "{:?}", slot.gear);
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

    /// No walking the H: one straight drag from second lands in third.
    #[test]
    fn second_to_third_is_one_drag() {
        let (shape, gate) = gate();
        let second = shape.rest(Gear::Second);
        let third = shape.rest(Gear::Third);
        let way = Vec2::new(third.across - second.across, third.fore - second.fore) / 40.0;
        assert_eq!(
            walk(&shape, &gate, second, &[(way, 40)]),
            [Gear::Second, Gear::Neutral, Gear::Third]
        );
    }

    /// A refused gear stops the knob at the slot's mouth and is named.
    #[test]
    fn a_refused_gear_stops_at_the_mouth() {
        let (shape, gate) = gate();
        let reverse = shape.rest(Gear::Reverse);
        let mut hand = Lean {
            fore: shape.neutral.fore,
            across: reverse.across,
        };
        let way = (reverse.fore - shape.neutral.fore).signum();
        let mut stopped = None;
        let mut knob = hand;
        for _ in 0..40 {
            let by;
            (hand, knob, by) = shape.dragged(&gate, hand, Vec2::new(0.0, way * 0.5), |gear| {
                gear == Gear::Reverse
            });
            stopped = stopped.or(by);
        }
        assert_eq!(stopped, Some(Gear::Reverse));
        assert!((shape.depth(knob) - gate.mouth).abs() < 1e-4);
        assert_eq!(shape.asked(&gate, knob, Gear::Neutral), Gear::Neutral);
        // Third, in another plane, is not refused by that.
        let asked = walk(
            &shape,
            &gate,
            Lean {
                fore: shape.neutral.fore,
                across: shape.rest(Gear::Third).across,
            },
            &[(Vec2::new(0.0, way * 0.5), 40)],
        );
        assert_eq!(asked, [Gear::Neutral, Gear::Third]);
    }

    /// The whole throw, end to end, is the mouse travel the data gives.
    #[test]
    fn the_throw_is_four_centimetres_of_mouse() {
        let (shape, gate) = gate();
        let counts = 2.0 * shape.throw / shape.per_count(&gate);
        assert!((counts / gate.counts_per_cm - 4.0).abs() < 1e-3);
    }

    /// The automatic gearbox changes among the forward gears only, and
    /// goes down to first only when all but stopped.
    #[test]
    fn the_automatic_gearbox_follows_the_engine() {
        let (_, gate) = gate();
        let (up, down) = (gate.auto_up_rpm + 100.0, gate.auto_down_rpm - 100.0);
        let auto = |gear, rpm, slow| Shape::automatic(&gate, gear, rpm, slow);
        assert_eq!(auto(Gear::First, up, false), Gear::Second);
        assert_eq!(auto(Gear::Third, up, false), Gear::Fourth);
        assert_eq!(auto(Gear::Fourth, up, false), Gear::Fourth);
        assert_eq!(auto(Gear::Fourth, down, false), Gear::Third);
        assert_eq!(auto(Gear::Second, down, false), Gear::Second);
        assert_eq!(auto(Gear::Second, down, true), Gear::First);
        assert_eq!(auto(Gear::First, down, true), Gear::First);
        assert_eq!(auto(Gear::Third, 2000.0, false), Gear::Third);
        for gear in [Gear::Reverse, Gear::Neutral] {
            assert_eq!(auto(gear, up, true), gear);
            assert_eq!(auto(gear, down, true), gear);
        }
    }
}
