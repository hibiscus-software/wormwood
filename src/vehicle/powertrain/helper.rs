/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The automatic clutch helper: it works the clutch for a driver who only
//! moves the gear lever. Handoff V5 switches it on while the shifter
//! overlay is held ([`super::AutoClutch`]); the debug drive can leave it
//! on.
//!
//! - A shift asked for: it lets go, the gear goes in, and it takes up
//!   again over `engage_time`, the throttle coming back with it so that
//!   the engine does not race against an open clutch.
//! - Pulling away, with the gearbox's input turning slower than the engine
//!   idles: it bites only as far as the engine's speed allows (nothing at
//!   `bite_rpm`, home at `home_rpm`), so the engine is never pulled down
//!   and cannot stall.
//! - Braked to a stop in gear: it lets go below `release_rpm`.
//! - Standing in gear with the brake on: it stays let go, as a driver's
//!   foot does, so the throttle revs the engine and does not drag it
//!   against the brakes; it bites when the brake comes off.

use crate::vehicle::definition::powertrain::Clutch;

/// Seconds the helper takes to let go.
const LET_GO: f32 = 0.1;
/// Seconds it takes to bite as far as the engine's speed allows.
const BITE: f32 = 0.15;
/// The gearbox's input counts as turning fast enough to take the clutch
/// straight up from this share of the engine's idle.
const ROLLING: f32 = 0.9;

/// What the helper is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Helper {
    /// The clutch is home.
    #[default]
    Home,
    /// Letting go for a shift.
    Open,
    /// Taking up: the share of `engage_time` gone.
    TakeUp(f32),
}

/// What the helper looks at.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seen {
    /// The clutch as it is, 0 (let go) to 1 (home).
    pub clutch: f32,
    pub engine_rpm: f32,
    /// The gearbox's input, in the sense the engine turns.
    pub shaft_rpm: f32,
    pub idle_rpm: f32,
    /// The lever asks for a gear that is not in.
    pub shifting: bool,
    /// A gear is in.
    pub in_gear: bool,
    /// The brake pedal is down.
    pub braking: bool,
}

impl Helper {
    /// Steps the helper: where the clutch should be, and the share of the
    /// driver's throttle the engine gets.
    pub fn step(&mut self, clutch: &Clutch, seen: &Seen, dt: f32) -> (f32, f32) {
        if seen.shifting {
            *self = Helper::Open;
            let engaged = (seen.clutch - dt / LET_GO).max(0.0);
            return (engaged, engaged);
        }
        if !seen.in_gear {
            // Neutral: foot off the pedal.
            *self = Helper::Home;
            return ((seen.clutch + dt / BITE).min(1.0), 1.0);
        }
        if *self == Helper::Open {
            *self = Helper::TakeUp(0.0);
        }
        if *self == Helper::Home && seen.engine_rpm < clutch.release_rpm {
            *self = Helper::TakeUp(1.0);
        }
        // Handed a clutch that is not home (the driver's foot has just
        // come off the pedal): it is taken up from where it is.
        if *self == Helper::Home && seen.clutch < 1.0 {
            *self = Helper::TakeUp(seen.clutch);
        }
        let Helper::TakeUp(gone) = *self else {
            return (1.0, 1.0);
        };
        let gone = (gone + dt / clutch.engage_time.max(dt)).min(1.0);
        *self = Helper::TakeUp(gone);
        let rolling = seen.shaft_rpm >= ROLLING * seen.idle_rpm;
        if rolling {
            // The engine cannot be pulled below its idle: straight up.
            let engaged = seen.clutch.max(gone).min(seen.clutch + dt / BITE);
            if engaged >= 1.0 {
                *self = Helper::Home;
            }
            return (engaged, engaged);
        }
        if seen.braking {
            // Standing on the brake: nothing to pull away against.
            return ((seen.clutch - dt / LET_GO).max(0.0), 1.0);
        }
        // Pulling away: as far as the engine's speed allows.
        let allowed = ((seen.engine_rpm - clutch.bite_rpm) / (clutch.home_rpm - clutch.bite_rpm))
            .clamp(0.0, 1.0);
        let engaged = allowed.min(gone).min(seen.clutch + dt / BITE);
        (engaged, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    fn clutch() -> Clutch {
        Clutch {
            capacity: 260.0,
            engage_time: 0.4,
            bite_rpm: 800.0,
            home_rpm: 1400.0,
            release_rpm: 500.0,
        }
    }

    fn seen(engine_rpm: f32, shaft_rpm: f32) -> Seen {
        Seen {
            clutch: 1.0,
            engine_rpm,
            shaft_rpm,
            idle_rpm: 700.0,
            shifting: false,
            in_gear: true,
            braking: false,
        }
    }

    #[test]
    fn a_shift_opens_it_and_it_takes_up_over_its_time() {
        let (clutch, mut helper) = (clutch(), Helper::Home);
        let mut look = Seen {
            shifting: true,
            ..seen(3000.0, 3000.0)
        };
        let mut steps = 0;
        while look.clutch > 0.0 {
            (look.clutch, _) = helper.step(&clutch, &look, DT);
            steps += 1;
        }
        assert!(steps as f32 * DT <= 0.12, "{steps} steps to let go");
        // The gear is in: up again over 0.4 s, the throttle with it.
        look.shifting = false;
        let mut steps = 0;
        while helper != Helper::Home {
            let (engaged, throttle) = helper.step(&clutch, &look, DT);
            assert!(engaged >= look.clutch);
            assert_eq!(throttle, engaged);
            look.clutch = engaged;
            steps += 1;
        }
        assert!((steps as f32 * DT - 0.4).abs() < 0.03, "{steps} steps");
        assert_eq!(helper.step(&clutch, &look, DT), (1.0, 1.0));
    }

    #[test]
    fn pulling_away_it_bites_with_the_engines_speed() {
        let (clutch, mut helper) = (clutch(), Helper::TakeUp(1.0));
        // At idle, standing: nothing.
        let mut look = Seen {
            clutch: 0.0,
            ..seen(700.0, 0.0)
        };
        assert_eq!(helper.step(&clutch, &look, DT), (0.0, 1.0));
        // Revved: half way between biting and home, reached smoothly.
        look.engine_rpm = 1100.0;
        for _ in 0..30 {
            (look.clutch, _) = helper.step(&clutch, &look, DT);
        }
        assert!((look.clutch - 0.5).abs() < 1e-4);
        // The engine sags: it lets go at once, as far as that asks.
        look.engine_rpm = 860.0;
        let (engaged, _) = helper.step(&clutch, &look, DT);
        assert!((engaged - 0.1).abs() < 1e-4);
        // The vehicle has caught the engine up: home, and it stays.
        look.clutch = engaged;
        look.shaft_rpm = 900.0;
        for _ in 0..40 {
            (look.clutch, _) = helper.step(&clutch, &look, DT);
        }
        assert_eq!((look.clutch, helper), (1.0, Helper::Home));
    }

    #[test]
    fn braked_to_a_stop_it_lets_go_below_500() {
        let (clutch, mut helper) = (clutch(), Helper::Home);
        assert_eq!(helper.step(&clutch, &seen(520.0, 520.0), DT), (1.0, 1.0));
        let (engaged, _) = helper.step(&clutch, &seen(480.0, 480.0), DT);
        assert_eq!(engaged, 0.0);
        assert_ne!(helper, Helper::Home);
    }
}
