/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Inside against outside, as functions of numbers.
//!
//! A listener in the cab's box is inside; the amount is eased, so that
//! getting in and out is heard as a change and not as a cut. How open
//! the cab is comes from its doors, its windshield and its top. With the
//! cab shut, a listener inside hears the engine and the tyres duller
//! and a little quieter and the cab's own sounds close; a listener
//! outside hears the cab's sounds quiet and muffled. An open door lets
//! both through.

use bevy::prelude::*;

use crate::vehicle::definition::audio::{CabinSound, Class};

use super::engine::amp;

/// The low-pass that takes nothing away, Hz.
pub const OPEN_HZ: f32 = 20_000.0;

/// What the cab does to one class of sound for the listener.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    /// What its amplitude is multiplied by.
    pub gain: f32,
    /// The low-pass it is heard through, Hz.
    pub cutoff_hz: f32,
}

/// 1 for a listener at `local` (in the vehicle's frame) in the cab's box.
pub fn inside(cabin: &CabinSound, local: Vec3) -> f32 {
    let (min, max) = (Vec3::from(cabin.min), Vec3::from(cabin.max));
    f32::from(u8::from(local.cmpge(min).all() && local.cmple(max).all()))
}

/// How open the cab is, 0 to 1: `open` is how far open a panel is by its
/// id.
pub fn openness(cabin: &CabinSound, open: impl Fn(&str) -> f32, top_on: bool) -> f32 {
    let panels: f32 = cabin
        .openings
        .iter()
        .map(|(panel, share)| share * open(panel).clamp(0.0, 1.0))
        .sum();
    let top = if top_on { 0.0 } else { cabin.top_off };
    (panels + top).clamp(0.0, 1.0)
}

/// What a listener `inside` (0 to 1) a cab that is `open` (0 to 1) hears
/// of a class of sound.
pub fn heard(cabin: &CabinSound, class: Class, inside: f32, open: f32) -> Heard {
    let shut = 1.0 - open.clamp(0.0, 1.0);
    let inside = inside.clamp(0.0, 1.0);
    let (muffle, amount, close_db) = if class.inside() {
        (
            cabin.inside_heard_outside,
            (1.0 - inside) * shut,
            cabin.close_gain_db * inside,
        )
    } else {
        (cabin.outside_heard_inside, inside * shut, 0.0)
    };
    Heard {
        gain: amp(muffle.gain_db * amount + close_db),
        cutoff_hz: OPEN_HZ * (muffle.cutoff_hz / OPEN_HZ).powf(amount),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    fn cabin() -> &'static CabinSound {
        &jeep_def().audio.as_ref().expect("the jeep sounds").cabin
    }

    fn doors(open: &'static [&'static str], top_on: bool) -> f32 {
        openness(
            cabin(),
            |panel| f32::from(u8::from(open.contains(&panel))),
            top_on,
        )
    }

    /// The driver's and the rear seats are in the box; the engine bay,
    /// the roof and a spot beside the door are not.
    #[test]
    fn the_seats_are_inside_and_the_rest_is_not() {
        let def = jeep_def();
        for seat in &def.seats {
            let node = def.model.index(&seat.socket).unwrap();
            let hips = def.model.to_root(node, |_, rest| *rest).translation;
            let head = hips + Vec3::Y * 0.65;
            assert_eq!(inside(cabin(), head), 1.0, "{}: {head}", seat.id);
        }
        for outside in [
            Vec3::new(0.0, 1.0, -1.5),
            Vec3::new(0.0, 2.3, 0.0),
            Vec3::new(-1.3, 1.5, 0.0),
            Vec3::new(0.0, 1.5, 3.0),
        ] {
            assert_eq!(inside(cabin(), outside), 0.0, "{outside}");
        }
    }

    /// Inside, with the doors shut and the top on: the engine and tyres
    /// are low-passed and a little quieter, the cab's sounds louder and
    /// clear. One door open: brighter. The top off: nearly as outside.
    #[test]
    fn the_shut_cab_muffles_the_engine_for_who_sits_in_it() {
        let cabin = cabin();
        let shut = heard(cabin, Class::Engine, 1.0, doors(&[], true));
        assert!((shut.cutoff_hz - cabin.outside_heard_inside.cutoff_hz).abs() < 1.0);
        assert!((shut.gain - amp(cabin.outside_heard_inside.gain_db)).abs() < 1e-5);
        let door = heard(cabin, Class::Engine, 1.0, doors(&["door_fl"], true));
        assert!(door.cutoff_hz > shut.cutoff_hz && door.cutoff_hz < OPEN_HZ);
        assert!(door.gain > shut.gain && door.gain < 1.0);
        let topless = heard(cabin, Class::Rolling, 1.0, doors(&[], false));
        assert!(topless.cutoff_hz > door.cutoff_hz);
        assert!(topless.gain > door.gain);
        // The cab's own sounds, to who sits in it: close, and clear.
        let switch = heard(cabin, Class::Cab, 1.0, doors(&[], true));
        assert_eq!(switch.cutoff_hz, OPEN_HZ);
        assert!((switch.gain - amp(cabin.close_gain_db)).abs() < 1e-5);
    }

    /// Outside: the engine as it is, the cab's sounds quiet and muffled,
    /// less so through an open door.
    #[test]
    fn the_cab_is_quiet_and_muffled_from_outside() {
        let cabin = cabin();
        let engine = heard(cabin, Class::Engine, 0.0, doors(&[], true));
        assert_eq!((engine.gain, engine.cutoff_hz), (1.0, OPEN_HZ));
        let switch = heard(cabin, Class::Cab, 0.0, doors(&[], true));
        assert!((switch.cutoff_hz - cabin.inside_heard_outside.cutoff_hz).abs() < 1.0);
        assert!((switch.gain - amp(cabin.inside_heard_outside.gain_db)).abs() < 1e-5);
        let through = heard(cabin, Class::Cab, 0.0, doors(&["door_fl", "door_fr"], true));
        assert_eq!((through.gain, through.cutoff_hz), (1.0, OPEN_HZ));
        // Half way in: between the two.
        let half = heard(cabin, Class::Engine, 0.5, 0.0);
        let shut = heard(cabin, Class::Engine, 1.0, 0.0);
        assert!(half.cutoff_hz < OPEN_HZ && half.cutoff_hz > shut.cutoff_hz);
    }
}
