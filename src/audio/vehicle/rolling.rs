/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tyres on the ground and what the road does to the body, as functions
//! of numbers.
//!
//! Each axle plays the loop of every kind of ground one of its wheels is
//! on: louder with speed and with the load on the wheel, higher with
//! speed. A tyre sliding past its peak squeals on hard ground (the skid
//! loop) and throws loose ground about (its own loop, louder). A flat
//! tyre's loop is lower and rougher. The brakes squeal faintly at a
//! crawl, the body rattles with the wheels' movement and the roughness
//! of the ground, and the canvas flaps in the air over it.

use crate::vehicle::definition::audio::RollingSound;

use super::engine::{amp, smoothstep};

/// One wheel, as the mix takes it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rolling<'a> {
    pub axle: usize,
    /// On its hub and on the ground.
    pub down: bool,
    /// The name of what it stands on (`Surface`), if the ground says.
    pub surface: Option<&'a str>,
    /// How fast the tread goes round, m/s.
    pub roll: f32,
    /// How fast the tread slides over the ground, m/s.
    pub slide: f32,
    /// The load on it as a share of its load at rest.
    pub load: f32,
    /// Its slip as a multiple of the slip at the tyre's peak.
    pub slip: f32,
    pub flat: bool,
}

/// A loop one axle's tyres play.
#[derive(Clone, Debug, PartialEq)]
pub struct TyreLoop<'a> {
    pub axle: usize,
    pub sound: &'a str,
    pub gain: f32,
    pub pitch: f32,
}

/// The loops of every axle's tyres: one for each kind of ground under an
/// axle, and its skid. `axles` is how many wheels each axle has.
pub fn tyres<'a>(
    sound: &'a RollingSound,
    wheels: &[Rolling<'_>],
    axles: &[usize],
) -> Vec<TyreLoop<'a>> {
    // Power and pitch summed for each (axle, loop), and the wheels in it.
    let mut loops: Vec<(usize, &'a str, f32, f32, f32)> = Vec::new();
    let mut add = |axle: usize, name: &'a str, gain: f32, pitch: f32| {
        if gain <= 0.0 {
            return;
        }
        let at = loops
            .iter()
            .position(|entry| entry.0 == axle && entry.1 == name)
            .unwrap_or_else(|| {
                loops.push((axle, name, 0.0, 0.0, 0.0));
                loops.len() - 1
            });
        let entry = &mut loops[at];
        entry.2 += gain * gain;
        entry.3 += pitch * gain * gain;
        entry.4 += gain * gain;
    };
    for wheel in wheels.iter().filter(|wheel| wheel.down) {
        let Some(ground) = sound
            .surfaces
            .get(wheel.surface.unwrap_or(&sound.unknown))
            .or_else(|| sound.surfaces.get(&sound.unknown))
        else {
            continue;
        };
        let sliding = smoothstep(sound.slip.0, sound.slip.1, wheel.slip)
            * smoothstep(sound.slide_speed.0, sound.slide_speed.1, wheel.slide);
        // Loose ground is thrown about by a tread that slides over it
        // as much as by one that rolls.
        let speed = if ground.hard {
            wheel.roll
        } else {
            wheel.roll.max(wheel.slide)
        };
        let (silent, full) = sound.speed;
        let by_speed = ((speed - silent) / (full - silent))
            .clamp(0.0, 2.0)
            .powf(sound.speed_power);
        let by_load = wheel.load.clamp(0.0, 2.0).sqrt();
        let pitch = (sound.pitch.0
            + (sound.pitch.1 - sound.pitch.0) * (speed / sound.pitch_speed).clamp(0.0, 1.2))
            * if wheel.flat { sound.flat_pitch } else { 1.0 };
        let mut gain = by_speed * by_load * amp(ground.gain_db);
        if wheel.flat {
            gain *= sound.flat_gain;
        }
        if !ground.hard {
            gain *= 1.0 + sound.loose_boost * sliding;
        }
        add(wheel.axle, &ground.sound, gain, pitch);
        if ground.hard {
            add(wheel.axle, &sound.skid, sliding * by_load, 1.0);
        }
    }
    loops
        .into_iter()
        .map(|(axle, name, power, pitch, weight)| TyreLoop {
            axle,
            sound: name,
            // The axle's wheels share one voice: their mean power.
            gain: (power / axles.get(axle).copied().unwrap_or(2).max(1) as f32).sqrt(),
            pitch: pitch / weight,
        })
        .collect()
}

/// The brakes' squeal: `speed` in m/s, `brake` the pedal.
pub fn squeal(sound: &RollingSound, speed: f32, brake: f32) -> f32 {
    let kmh = speed.abs() * 3.6;
    let (least, most) = sound.squeal_kmh;
    let rolling = smoothstep(0.5 * least, least, kmh) * (1.0 - smoothstep(0.7 * most, most, kmh));
    rolling * (brake / sound.squeal_brake.max(1e-3)).clamp(0.0, 1.0)
}

/// The body's rattle: `travel` is how fast the wheels move up and down,
/// m/s (their mean), `rough` how rough the ground under them is, 0 to 1.
pub fn rattle(sound: &RollingSound, travel: f32, speed: f32, rough: f32) -> f32 {
    let moved = smoothstep(sound.rattle_travel.0, sound.rattle_travel.1, travel);
    let shaken = rough.clamp(0.0, 1.0) * (speed.abs() / sound.rattle_speed).clamp(0.0, 1.0);
    (moved * moved + shaken * shaken).sqrt().min(1.0)
}

/// The canvas in the air over it: `speed` and `wind` in m/s.
pub fn canvas(sound: &RollingSound, speed: f32, wind: f32) -> f32 {
    let air = (speed.abs() + sound.canvas_wind * wind.max(0.0)) * 3.6;
    smoothstep(sound.canvas_kmh.0, sound.canvas_kmh.1, air)
}

/// How loud a bump is, as an amplitude, for the load that came onto a
/// wheel (a multiple of its load at rest); nothing below the first.
pub fn bump(sound: &RollingSound, load: f32) -> Option<f32> {
    let (first, loudest) = sound.bump_load;
    (load >= first).then(|| {
        let share = ((load - first) / (loudest - first).max(1e-3)).clamp(0.0, 1.0);
        amp(sound.bump_gain_db * (1.0 - share))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::tests::jeep_def;

    fn sound() -> &'static RollingSound {
        &jeep_def().audio.as_ref().expect("the jeep sounds").rolling
    }

    fn wheel(axle: usize, surface: &'static str, roll: f32) -> Rolling<'static> {
        Rolling {
            axle,
            down: true,
            surface: Some(surface),
            roll,
            slide: 0.0,
            load: 1.0,
            slip: 0.2,
            flat: false,
        }
    }

    fn four(surface: &'static str, roll: f32) -> Vec<Rolling<'static>> {
        [0, 0, 1, 1]
            .iter()
            .map(|&axle| wheel(axle, surface, roll))
            .collect()
    }

    /// The right loop for each kind of ground, and none standing still.
    #[test]
    fn each_surface_plays_its_loop_and_none_when_stopped() {
        let cases = [
            ("Tarmac", "V23"),
            ("Gravel", "V24"),
            ("Grass", "V25"),
            ("Mud", "V26"),
        ];
        for (surface, id) in cases {
            let loops = tyres(sound(), &four(surface, 12.0), &[2, 2]);
            assert_eq!(loops.len(), 2, "{surface}: one loop an axle");
            assert!(loops.iter().all(|tyre| tyre.sound == id), "{surface}");
            assert!(loops.iter().all(|tyre| tyre.gain > 0.3), "{surface}");
            assert!(tyres(sound(), &four(surface, 0.0), &[2, 2]).is_empty());
        }
        // Ground that does not say is the unknown surface's.
        let mut unsaid = four("Tarmac", 12.0);
        unsaid.iter_mut().for_each(|wheel| wheel.surface = None);
        assert_eq!(tyres(sound(), &unsaid, &[2, 2])[0].sound, "V23");
    }

    /// Louder and higher with speed, louder with load, and a wheel in
    /// the air is silent.
    #[test]
    fn gain_follows_speed_and_load_and_pitch_follows_speed() {
        let slow = tyres(sound(), &four("Tarmac", 5.0), &[2, 2]);
        let fast = tyres(sound(), &four("Tarmac", 20.0), &[2, 2]);
        assert!(fast[0].gain > slow[0].gain && fast[0].pitch > slow[0].pitch);
        let mut laden = four("Tarmac", 5.0);
        laden.iter_mut().for_each(|wheel| wheel.load = 1.6);
        assert!(tyres(sound(), &laden, &[2, 2])[0].gain > slow[0].gain);
        let mut lifted = four("Tarmac", 5.0);
        lifted.iter_mut().for_each(|wheel| wheel.down = false);
        assert!(tyres(sound(), &lifted, &[2, 2]).is_empty());
    }

    /// An axle with a wheel on the road and one on the verge plays both
    /// loops, each quieter than with both wheels on it.
    #[test]
    fn an_axle_blends_the_grounds_its_wheels_are_on() {
        let both = [wheel(0, "Tarmac", 12.0), wheel(0, "Grass", 12.0)];
        let loops = tyres(sound(), &both, &[2]);
        let on = |id: &str| loops.iter().find(|tyre| tyre.sound == id).unwrap().gain;
        let whole = tyres(sound(), &[wheel(0, "Tarmac", 12.0); 2], &[2])[0].gain;
        assert_eq!(loops.len(), 2);
        assert!((on("V23") - whole * 0.5f32.sqrt()).abs() < 1e-4);
        assert!(on("V25") > 0.0);
    }

    /// The skid is heard only past the tyre's peak, only on hard ground
    /// and only while the tread slides; on loose ground the surface's
    /// own loop is louder instead.
    #[test]
    fn a_skid_is_heard_only_past_the_peak_on_hard_ground() {
        let skid = |surface: &'static str, slip: f32, slide: f32| {
            let mut wheels = four(surface, 12.0);
            wheels.iter_mut().for_each(|wheel| {
                wheel.slip = slip;
                wheel.slide = slide;
            });
            let loops = tyres(sound(), &wheels, &[2, 2]);
            let of = |id: &str| {
                loops
                    .iter()
                    .filter(|tyre| tyre.sound == id)
                    .map(|tyre| tyre.gain)
                    .fold(0.0, f32::max)
            };
            (of("V27"), of("V23").max(of("V24")))
        };
        assert_eq!(skid("Tarmac", 0.9, 8.0).0, 0.0, "below the peak");
        assert_eq!(skid("Tarmac", 1.0, 8.0).0, 0.0, "at the peak");
        assert!(skid("Tarmac", 1.6, 8.0).0 > 0.0, "past it");
        assert!(skid("Tarmac", 3.0, 8.0).0 > skid("Tarmac", 1.6, 8.0).0);
        assert_eq!(skid("Tarmac", 3.0, 0.0).0, 0.0, "not sliding");
        assert_eq!(skid("Gravel", 3.0, 8.0).0, 0.0, "loose ground");
        assert!(skid("Gravel", 3.0, 8.0).1 > skid("Gravel", 0.5, 0.0).1 * 1.5);
        // A locked wheel on gravel still throws it about.
        let mut locked = four("Gravel", 0.0);
        locked.iter_mut().for_each(|wheel| {
            wheel.slip = 5.0;
            wheel.slide = 10.0;
        });
        assert!(!tyres(sound(), &locked, &[2, 2]).is_empty());
    }

    #[test]
    fn a_flat_tyre_is_lower_and_rougher() {
        let sound_tyre = tyres(sound(), &[wheel(0, "Tarmac", 10.0)], &[1]);
        let mut flat = wheel(0, "Tarmac", 10.0);
        flat.flat = true;
        let flat = tyres(sound(), &[flat], &[1]);
        assert!(flat[0].pitch < sound_tyre[0].pitch);
        assert!(flat[0].gain > sound_tyre[0].gain);
    }

    /// The brakes squeal at a crawl with the pedal down, and not at
    /// speed, standing or with the pedal up.
    #[test]
    fn the_brakes_squeal_only_at_a_crawl() {
        let kmh = |kmh: f32, brake: f32| squeal(sound(), kmh / 3.6, brake);
        assert!(kmh(8.0, 0.6) > 0.9);
        assert_eq!(kmh(20.0, 1.0), 0.0);
        assert_eq!(kmh(0.0, 1.0), 0.0);
        assert_eq!(kmh(8.0, 0.0), 0.0);
        assert!(kmh(8.0, 0.2) < kmh(8.0, 0.6));
    }

    #[test]
    fn rattle_and_canvas_follow_the_road_and_the_air() {
        assert_eq!(rattle(sound(), 0.0, 0.0, 1.0), 0.0);
        assert_eq!(rattle(sound(), 0.0, 20.0, 0.0), 0.0);
        assert!(rattle(sound(), 0.0, 15.0, 1.0) > rattle(sound(), 0.0, 15.0, 0.5));
        assert!(rattle(sound(), 0.5, 0.0, 0.0) > 0.5);
        assert_eq!(canvas(sound(), 30.0 / 3.6, 0.0), 0.0);
        assert!(canvas(sound(), 70.0 / 3.6, 0.0) > 0.0);
        assert_eq!(canvas(sound(), 100.0 / 3.6, 0.0), 1.0);
        // A head wind brings it in sooner.
        assert!(canvas(sound(), 38.0 / 3.6, 10.0) > 0.0);
    }

    #[test]
    fn a_bump_is_louder_the_harder_it_is() {
        assert_eq!(bump(sound(), 1.5), None);
        let (soft, hard) = (bump(sound(), 2.3).unwrap(), bump(sound(), 4.5).unwrap());
        assert!(soft < hard);
        assert!((hard - 1.0).abs() < 1e-4);
    }
}
