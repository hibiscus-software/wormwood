/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The driveline, stepped as one: the crank, the clutch, the gears, the
//! handbrake on the transfer case's output, the tie between the propeller
//! shafts in four-wheel drive, two open differentials and the wheels with
//! their tyres and brakes.
//!
//! The crank and each wheel turn as bodies of their own. What joins them
//! is a handful of couplings, each wanting two speeds equal (or one of
//! them nothing) and each able to pass only so much torque:
//!
//! - a wheel's brake and rolling resistance, against its turning;
//! - a stopped engine's compression, against the crank's;
//! - the handbrake and the driveline's own losses, against the turning of
//!   the rear axle's crown wheel (the mean of its two wheels: an open
//!   differential shares torque equally and lets the wheels differ);
//! - the tie of four-wheel drive, between the two axles' crown wheels,
//!   which passes whatever it takes;
//! - the clutch, between the crank and the rear crown wheel through the
//!   gears.
//!
//! A vehicle of more axles (handoff VT1) has the same couplings over more
//! wheels. The axles that are always driven turn as one shaft: each
//! further one is tied to the first, and the handbrake, the losses and the
//! clutch work on the mean of them all. Where the front axle is driven
//! through an open centre differential ([`Line::centre`]) the clutch
//! compares the crank with both shafts, each by its share of the torque,
//! and the tie is the differential's lock.
//!
//! A step is cut into [`STEPS`] small ones. In each the tyres' forces are
//! taken at the wheels' spins and every body is turned on freely; then the
//! couplings are gone round a few times, each giving the impulse that
//! closes its difference or the most it can pass, whichever is less. A
//! coupling that closes its difference is locked and one that cannot is
//! slipping, with nothing else to tell them apart: a clutch locks when the
//! speeds meet and breaks away when asked for more than it holds, a braked
//! wheel stops dead and does not turn backwards, and an impulse always
//! leaves one side as it enters the other, so speeds never jump.

use crate::vehicle::dynamics::tyre::{self, Rolling};

use super::engine::Turned;

/// The small steps in a physics step: the spins change far faster than
/// the body's speed does.
pub const STEPS: usize = 8;
/// Times round the couplings in each.
const ROUNDS: usize = 16;
/// A held body turning slower than this, rad/s, is standing.
const STILL: f32 = 1e-3;

/// What a wheel meets in a step.
#[derive(Clone, Copy, Debug)]
pub struct Wheel<'a> {
    /// Its tyre on the ground; `None` in the air.
    pub rolling: Option<Rolling<'a>>,
    /// Torque that can only slow it (brakes, rolling resistance), N m.
    pub resist: f32,
    /// kg m².
    pub inertia: f32,
    /// It stood at the end of the last step with its tyre holding the
    /// ground: the force the ground was held with (newtons, forward on
    /// the vehicle) and the share of the tyre's force that the hold was
    /// (1 at a standstill). A standing wheel is turned by what the hold
    /// asks of it and not by the slip curve, which near a standstill asks
    /// for more than standing still takes; so a driveline that can hold
    /// the vehicle keeps its wheels still, and one that cannot lets go.
    pub stood: Option<(f32, f32)>,
}

/// The driveline between the crank and the wheels, for a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// Turns of the crank for one of the axles' crown wheels, negative in
    /// reverse; zero in neutral.
    pub ratio: f32,
    /// What the clutch passes now, N m at the crank.
    pub clutch: f32,
    /// The handbrake, N m at the crown wheels.
    pub brake: f32,
    /// The share of the torque passed that the gears lose.
    pub loss: f32,
    /// The front propeller shaft is locked to the rear.
    pub tied: bool,
    /// The wheels of the axle that is always driven, and of the other.
    pub rear: [usize; 2],
    pub front: [usize; 2],
    /// The other axles that are always driven: they turn as one with
    /// `rear`.
    pub beside: Beside,
    /// The share of the torque an open centre differential sends to the
    /// front axle. Zero: there is none, and the front axle is driven only
    /// while it is tied.
    pub centre: f32,
    /// Of the crank and flywheel, kg m².
    pub engine_inertia: f32,
}

/// The axles a shaft drives besides its first: the wheels of each.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Beside {
    axles: [[usize; 2]; Beside::MOST],
    count: usize,
}

impl Beside {
    /// As many as a coupling has room for.
    pub const MOST: usize = 2;

    /// `None` if there are more than [`Beside::MOST`].
    pub fn of(axles: impl IntoIterator<Item = [usize; 2]>) -> Option<Self> {
        let mut beside = Self::default();
        for axle in axles {
            *beside.axles.get_mut(beside.count)? = axle;
            beside.count += 1;
        }
        Some(beside)
    }

    pub fn iter(&self) -> impl Iterator<Item = [usize; 2]> + '_ {
        self.axles.iter().copied().take(self.count)
    }
}

impl Line {
    /// The axles of the shaft that is always driven, `rear` first.
    pub fn shaft(&self) -> impl Iterator<Item = [usize; 2]> + '_ {
        std::iter::once(self.rear).chain(self.beside.iter())
    }

    /// Whether what holds the shaft still holds this wheel: the open
    /// centre differential passes nothing it is not given back.
    pub fn holds(&self, wheel: usize) -> bool {
        self.shaft().any(|axle| axle.contains(&wheel)) || (self.tied && self.front.contains(&wheel))
    }
}

/// The speed of the shaft that is always driven, rad/s at its crown
/// wheels: the mean of its axles'.
pub fn shaft_speed(axles: impl IntoIterator<Item = [usize; 2]>, spins: &[f32]) -> f32 {
    let (mut sum, mut count) = (0.0, 0.0);
    for [left, right] in axles {
        sum += 0.5 * (spins[left] + spins[right]);
        count += 1.0;
    }
    if count > 0.0 { sum / count } else { 0.0 }
}

/// The crank.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crank {
    /// rad/s.
    pub speed: f32,
    /// Radians into the turn, and whole turns round.
    pub angle: f32,
    pub turn: u32,
}

/// What a wheel did in the step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rolled {
    /// The spin at the end, rad/s, positive rolling forward.
    pub spin: f32,
    /// Force on the vehicle, forward and to the right, newtons: the mean
    /// over the step.
    pub forward: f32,
    pub sideways: f32,
    pub slip_ratio: f32,
    /// Radians; positive with the wheel drifting to its right.
    pub slip_angle: f32,
    /// Standing, held by its brake or by the driveline.
    pub locked: bool,
    /// What the driveline turned it with, N m: the mean over the step.
    pub driven: f32,
}

/// What the driveline did in the step. Torques are means over it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ran {
    pub wheels: Vec<Rolled>,
    /// On the crank, friction included, before the clutch takes any.
    pub engine: f32,
    /// From the crank into the gearbox, N m at the crank.
    pub clutch: f32,
    /// The clutch closed the difference across it at the end.
    pub clutch_locked: bool,
    /// The handbrake and the gears' losses, N m at the crown wheels.
    pub braked: f32,
    /// From the rear shaft to the front through the tie, N m at the crown
    /// wheels.
    pub tie: f32,
    /// The throttle in effect at the end.
    pub throttle: f32,
    /// The crown wheel of the rear axle is held still: by the handbrake,
    /// or through the gears by a stopped engine.
    pub held: bool,
}

/// The most bodies a coupling joins: the crank and the wheels of the
/// front axle and of every axle of the driven shaft.
const JOINS: usize = 3 + 2 * (1 + Beside::MOST);

/// A coupling: the bodies it joins (0 is the crank, wheel `i` is `i + 1`)
/// and how much of each one's speed it compares.
#[derive(Clone, Copy, Debug, Default)]
struct Coupling {
    bodies: [usize; JOINS],
    shares: [f32; JOINS],
    count: usize,
    /// The most impulse it passes in a small step, N m s.
    most: f32,
    passed: f32,
}

impl Coupling {
    fn new(joins: &[(usize, f32)], most: f32) -> Self {
        let mut coupling = Self {
            most,
            count: joins.len(),
            ..Default::default()
        };
        for (at, &(body, share)) in joins.iter().enumerate() {
            coupling.bodies[at] = body;
            coupling.shares[at] = share;
        }
        coupling
    }

    fn joins(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        self.bodies
            .iter()
            .copied()
            .zip(self.shares.iter().copied())
            .take(self.count)
    }

    /// Passes what closes its difference, as far as it can.
    fn close(&mut self, speeds: &mut [f32], ease: &[f32]) {
        let (mut apart, mut give) = (0.0, 0.0);
        for (body, share) in self.joins() {
            apart += share * speeds[body];
            give += share * share * ease[body];
        }
        if give <= 0.0 {
            return;
        }
        let passed = (self.passed - apart / give).clamp(-self.most, self.most);
        let more = passed - self.passed;
        self.passed = passed;
        for at in 0..self.count {
            let body = self.bodies[at];
            speeds[body] += ease[body] * self.shares[at] * more;
        }
    }

    /// Begins a small step from what it passed in the one before, as far
    /// as it now can: most of the answer is the same from one small step
    /// to the next, and the rounds then only have the change to find.
    fn begin(&mut self, most: f32, speeds: &mut [f32], ease: &[f32]) {
        self.most = most;
        self.passed = self.passed.clamp(-most, most);
        for at in 0..self.count {
            let body = self.bodies[at];
            speeds[body] += ease[body] * self.shares[at] * self.passed;
        }
    }

    /// It closed its difference without passing all it could.
    fn locked(&self) -> bool {
        self.passed.abs() < self.most
    }
}

/// Steps the driveline through `dt` seconds. `engine` says what the
/// engine does at a crank speed, angle and turn.
pub fn run(
    line: &Line,
    wheels: &[Wheel],
    spins: &mut [f32],
    crank: &mut Crank,
    engine: &mut dyn FnMut(&Crank) -> Turned,
    dt: f32,
) -> Ran {
    let step = dt / STEPS as f32;
    let share = 1.0 / STEPS as f32;
    let count = wheels.len();
    let mut ran = Ran {
        wheels: vec![Rolled::default(); count],
        ..Default::default()
    };
    // Body 0 is the crank.
    let mut speeds = vec![0.0; count + 1];
    let mut ease = vec![0.0; count + 1];
    let [rear_left, rear_right] = line.rear.map(|wheel| wheel + 1);
    let [front_left, front_right] = line.front.map(|wheel| wheel + 1);
    let in_gear = line.ratio != 0.0 && line.clutch > 0.0;
    let mut brakes: Vec<Coupling> = (0..count)
        .map(|at| Coupling::new(&[(at + 1, 1.0)], 0.0))
        .collect();
    let mut hold = Coupling::new(&[(0, 1.0)], 0.0);
    // The driven shaft's wheels, and each one's share of its speed.
    let shaft: Vec<usize> = line.shaft().flatten().map(|wheel| wheel + 1).collect();
    let each = 1.0 / shaft.len() as f32;
    let on_shaft = |share: f32| shaft.iter().map(move |&wheel| (wheel, share));
    let mut handbrake = Coupling::new(&on_shaft(each).collect::<Vec<_>>(), 0.0);
    let mut tie = Coupling::new(
        &[(front_left, 0.5), (front_right, 0.5)]
            .into_iter()
            .chain(on_shaft(-each))
            .collect::<Vec<_>>(),
        0.0,
    );
    // The axles of the shaft turn as one.
    let mut joined: Vec<Coupling> = line
        .beside
        .iter()
        .map(|axle| {
            let [left, right] = axle.map(|wheel| wheel + 1);
            Coupling::new(
                &[
                    (rear_left, 0.5),
                    (rear_right, 0.5),
                    (left, -0.5),
                    (right, -0.5),
                ],
                f32::MAX,
            )
        })
        .collect();
    let mut clutch = if line.centre > 0.0 {
        let (ahead, behind) = (line.centre, 1.0 - line.centre);
        Coupling::new(
            &[
                (0, 1.0),
                (front_left, -0.5 * ahead * line.ratio),
                (front_right, -0.5 * ahead * line.ratio),
            ]
            .into_iter()
            .chain(on_shaft(-each * behind * line.ratio))
            .collect::<Vec<_>>(),
            0.0,
        )
    } else {
        Coupling::new(
            &std::iter::once((0, 1.0))
                .chain(on_shaft(-each * line.ratio))
                .collect::<Vec<_>>(),
            0.0,
        )
    };
    for _ in 0..STEPS {
        let turned = engine(crank);
        ease[0] = 1.0 / line.engine_inertia;
        speeds[0] = crank.speed + step * turned.torque * ease[0];
        ran.engine += turned.torque * share;
        ran.throttle = turned.throttle;
        for (at, wheel) in wheels.iter().enumerate() {
            let felt = wheel
                .rolling
                .as_ref()
                .map(|rolling| (tyre::feel(spins[at], rolling), rolling.radius));
            let (push, answer) = felt.map_or((0.0, 0.0), |(felt, radius)| {
                let rolled = &mut ran.wheels[at];
                rolled.forward += felt.push * share;
                rolled.sideways += felt.side * share;
                rolled.slip_ratio = felt.slip_ratio;
                rolled.slip_angle = felt.slip_angle;
                let (held, hold) = wheel.stood.unwrap_or((0.0, 0.0));
                (
                    (hold * held + (1.0 - hold) * felt.push) * radius,
                    (1.0 - hold) * felt.answer * radius,
                )
            });
            // The tyre's force answers the spin within the step.
            ease[at + 1] = 1.0 / (wheel.inertia + step * answer);
            speeds[at + 1] = spins[at] - step * push * ease[at + 1];
        }

        for (brake, wheel) in brakes.iter_mut().zip(wheels) {
            brake.begin(step * wheel.resist, &mut speeds, &ease);
        }
        hold.begin(step * turned.hold, &mut speeds, &ease);
        let lost = line.loss * (line.ratio * clutch.passed).abs();
        handbrake.begin(step * line.brake + lost, &mut speeds, &ease);
        let tied = if line.tied { f32::MAX } else { 0.0 };
        tie.begin(tied, &mut speeds, &ease);
        for join in &mut joined {
            join.begin(f32::MAX, &mut speeds, &ease);
        }
        let bites = if in_gear { step * line.clutch } else { 0.0 };
        clutch.begin(bites, &mut speeds, &ease);
        for _ in 0..ROUNDS {
            for brake in &mut brakes {
                brake.close(&mut speeds, &ease);
            }
            hold.close(&mut speeds, &ease);
            // The gears lose a share of what passes through them: it
            // works against the shaft's turning, as the handbrake does.
            handbrake.most = step * line.brake + line.loss * (line.ratio * clutch.passed).abs();
            handbrake.close(&mut speeds, &ease);
            tie.close(&mut speeds, &ease);
            for join in &mut joined {
                join.close(&mut speeds, &ease);
            }
            clutch.close(&mut speeds, &ease);
        }

        // What is held still stands exactly.
        let line_holds = (line.brake > 0.0 && handbrake.locked())
            || (turned.hold > 0.0 && hold.locked() && in_gear && clutch.locked());
        if hold.locked() && turned.hold > 0.0 && speeds[0].abs() < STILL {
            speeds[0] = 0.0;
        }
        for (at, wheel) in wheels.iter().enumerate() {
            let driven = line.holds(at);
            let braked = wheel.resist > 0.0 && brakes[at].locked();
            let held = braked || (driven && line_holds);
            if held && speeds[at + 1].abs() < STILL {
                speeds[at + 1] = 0.0;
            }
            spins[at] = speeds[at + 1];
            let rolled = &mut ran.wheels[at];
            rolled.spin = spins[at];
            rolled.locked = held && spins[at] == 0.0;
            let through = [&handbrake, &tie, &clutch]
                .into_iter()
                .chain(&joined)
                .flat_map(|coupling| {
                    coupling
                        .joins()
                        .filter(|&(body, _)| body == at + 1)
                        .map(|(_, share)| share * coupling.passed)
                })
                .sum::<f32>();
            rolled.driven += through / dt;
        }
        crank.angle += 0.5 * (crank.speed + speeds[0]) * step;
        crank.speed = speeds[0];
        while crank.angle >= std::f32::consts::TAU {
            crank.angle -= std::f32::consts::TAU;
            crank.turn = crank.turn.wrapping_add(1);
        }
        while crank.angle < 0.0 {
            crank.angle += std::f32::consts::TAU;
            crank.turn = crank.turn.wrapping_sub(1);
        }
        ran.clutch -= clutch.passed / dt;
        ran.braked += handbrake.passed / dt;
        ran.tie += tie.passed / dt;
        ran.clutch_locked = in_gear && clutch.locked();
        ran.held = line_holds;
    }
    ran
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vehicle::{
        definition::chassis::{Curve, Grip},
        powertrain::engine::{self, Firing, tests::umz451},
    };

    const DT: f32 = 1.0 / 60.0;
    const FALLOFF: f32 = 4.0;

    fn tarmac() -> Grip {
        Grip {
            long: Curve {
                stiffness: 9.0,
                peak: 0.9,
                sliding: 0.7,
            },
            lat: Curve {
                stiffness: 7.0,
                peak: 0.9,
                sliding: 0.7,
            },
            rolling: 0.015,
            wet_grip: 0.75,
            wet_rolling: 0.0,
            sink: 0.0,
        }
    }

    fn rolling(grip: &Grip, forward: f32) -> Rolling<'_> {
        Rolling {
            grip,
            scale: 1.0,
            falloff: FALLOFF,
            spin_counts: f32::INFINITY,
            forward,
            sideways: 0.0,
            floor: 1.0,
            load: 4000.0,
            radius: 0.395,
        }
    }

    /// No driveline: every wheel by itself.
    fn loose() -> Line {
        Line {
            ratio: 0.0,
            clutch: 0.0,
            brake: 0.0,
            loss: 0.0,
            tied: false,
            rear: [2, 3],
            front: [0, 1],
            beside: Beside::default(),
            centre: 0.0,
            engine_inertia: 0.25,
        }
    }

    fn dead(_: &Crank) -> Turned {
        Turned::default()
    }

    /// One wheel on ground passing at `forward`, braked with `resist`.
    fn one(spin: &mut f32, grip: &Grip, forward: f32, resist: f32) -> Rolled {
        let wheel = Wheel {
            rolling: Some(rolling(grip, forward)),
            resist,
            inertia: 2.5,
            stood: None,
        };
        let free = Wheel {
            rolling: None,
            resist: 0.0,
            inertia: 2.5,
            stood: None,
        };
        let mut spins = [*spin, 0.0, 0.0, 0.0];
        let ran = run(
            &loose(),
            &[wheel, free, free, free],
            &mut spins,
            &mut Crank::default(),
            &mut dead,
            DT,
        );
        *spin = spins[0];
        ran.wheels[0]
    }

    #[test]
    fn a_free_wheel_keeps_the_grounds_speed() {
        let grip = tarmac();
        // From standing on ground passing at 10 m/s it spins up and stays.
        let mut spin = 0.0;
        for _ in 0..120 {
            one(&mut spin, &grip, 10.0, 0.0);
        }
        assert!((spin * 0.395 - 10.0).abs() < 1e-3, "{spin}");
        let rolled = one(&mut spin, &grip, 10.0, 0.0);
        assert!(rolled.forward.abs() < 1.0);
        assert!(!rolled.locked);
    }

    #[test]
    fn a_hard_brake_locks_the_wheel_and_it_slides() {
        let grip = tarmac();
        let mut spin = 10.0 / 0.395;
        let mut rolled = Rolled::default();
        for _ in 0..60 {
            // More brake torque than the tyre can turn the wheel against.
            rolled = one(&mut spin, &grip, 10.0, 3000.0);
        }
        assert!(rolled.locked);
        assert_eq!(spin, 0.0);
        assert!((rolled.slip_ratio + 1.0).abs() < 1e-6);
        // Sliding grip, pushing the vehicle back.
        assert!((rolled.forward + 0.7 * 4000.0).abs() < 1.0, "{rolled:?}");
    }

    #[test]
    fn a_light_brake_slows_without_locking() {
        let grip = tarmac();
        let mut spin = 10.0 / 0.395;
        let mut rolled = Rolled::default();
        for _ in 0..60 {
            rolled = one(&mut spin, &grip, 10.0, 600.0);
        }
        assert!(!rolled.locked);
        // The tyre passes the brake's torque on to the ground.
        assert!((rolled.forward + 600.0 / 0.395).abs() < 5.0, "{rolled:?}");
        assert!(rolled.slip_ratio < 0.0 && rolled.slip_ratio > -0.1);
    }

    /// The UAZ-469's driveline in a gear, the clutch home.
    fn geared(ratio: f32, tied: bool) -> Line {
        Line {
            ratio,
            clutch: 260.0,
            brake: 0.0,
            loss: 0.0,
            tied,
            ..loose()
        }
    }

    fn in_the_air() -> [Wheel<'static>; 4] {
        flywheels(2.5)
    }

    /// Wheels in the air, as heavy to turn as `inertia` kg m² each.
    fn flywheels(inertia: f32) -> [Wheel<'static>; 4] {
        [Wheel {
            rolling: None,
            resist: 0.0,
            inertia,
            stood: None,
        }; 4]
    }

    /// What an impulse through the gears leaves alone: the crank's
    /// momentum and the driven wheels', the wheels' counted at the crank.
    fn momentum(line: &Line, crank: &Crank, spins: &[f32], inertia: f32) -> f32 {
        let driven = if line.tied { 0..4 } else { 2..4 };
        line.engine_inertia * crank.speed + inertia * spins[driven].iter().sum::<f32>() / line.ratio
    }

    /// Engaging the clutch on a spinning engine and standing wheels: it
    /// slips, the speeds meet, it locks, and at no point is momentum made
    /// or lost or a speed jumped.
    #[test]
    fn the_clutch_slips_then_locks_and_keeps_momentum() {
        for tied in [false, true] {
            let line = geared(4.12 * 5.38, tied);
            // As heavy as the jeep is to its driven wheels.
            let heavy = 130.0;
            let wheels = flywheels(heavy);
            let mut spins = [0.0; 4];
            let mut crank = Crank {
                speed: engine::rad_s(2000.0),
                ..Default::default()
            };
            let before = momentum(&line, &crank, &spins, heavy);
            let (mut slipped, mut locked_at) = (0, None);
            for step in 0..120 {
                let was = crank.speed;
                let ran = run(&line, &wheels, &mut spins, &mut crank, &mut dead, DT);
                let now = momentum(&line, &crank, &spins, heavy);
                assert!((now - before).abs() < 1e-2 * before, "step {step}: {now}");
                // No more than the clutch's torque can change the crank.
                assert!((was - crank.speed).abs() <= 260.0 / 0.25 * DT * 1.001);
                if ran.clutch_locked {
                    if *locked_at.get_or_insert(step) == step {
                        // Part of this step it still slipped.
                        continue;
                    }
                    let shaft = line.ratio * 0.5 * (spins[2] + spins[3]);
                    assert!(
                        (crank.speed - shaft).abs() < 1e-2,
                        "{} {shaft}",
                        crank.speed
                    );
                    assert!(ran.clutch.abs() < 1.0, "locked and passing {}", ran.clutch);
                } else {
                    slipped += 1;
                    assert!(locked_at.is_none(), "it broke away again at step {step}");
                    assert!((ran.clutch - 260.0).abs() < 0.5, "{}", ran.clutch);
                }
            }
            assert!(slipped > 2, "it never slipped");
            assert!(locked_at.is_some(), "it never locked");
            if tied {
                assert!((spins[0] + spins[1] - spins[2] - spins[3]).abs() < 1e-2);
            } else {
                assert_eq!((spins[0], spins[1]), (0.0, 0.0));
            }
        }
    }

    /// Locked, an engine torque beyond the clutch's capacity breaks it
    /// away, and it passes its capacity while it slips.
    #[test]
    fn too_much_torque_breaks_the_clutch_away() {
        let line = Line {
            clutch: 100.0,
            ..geared(5.38, false)
        };
        let grip = tarmac();
        // On the ground at 20 m/s in top gear, the clutch locked.
        let on_ground = Wheel {
            rolling: Some(rolling(&grip, 20.0)),
            resist: 0.0,
            inertia: 2.5,
            stood: None,
        };
        let wheels = [on_ground; 4];
        let mut spins = [20.0 / 0.395; 4];
        let mut crank = Crank {
            speed: 5.38 * 20.0 / 0.395,
            ..Default::default()
        };
        let mut gentle = |_: &Crank| Turned {
            torque: 80.0,
            ..Default::default()
        };
        let mut ran = Ran::default();
        for _ in 0..30 {
            ran = run(&line, &wheels, &mut spins, &mut crank, &mut gentle, DT);
        }
        assert!(ran.clutch_locked);
        assert!((ran.clutch - 80.0).abs() < 2.0, "{}", ran.clutch);
        let mut hard = |_: &Crank| Turned {
            torque: 160.0,
            ..Default::default()
        };
        for _ in 0..30 {
            ran = run(&line, &wheels, &mut spins, &mut crank, &mut hard, DT);
        }
        assert!(!ran.clutch_locked);
        assert!((ran.clutch - 100.0).abs() < 0.5, "{}", ran.clutch);
        // Each rear wheel is turned with half of it through the gears.
        assert!((ran.wheels[2].driven - 0.5 * 100.0 * 5.38).abs() < 2.0);
        assert_eq!(ran.wheels[0].driven, 0.0);
    }

    /// The gears' losses: the wheels get the efficiency's share of what
    /// the clutch passes, and on the overrun the engine is turned by less
    /// than the wheels give.
    #[test]
    fn the_gears_lose_their_share_either_way() {
        let line = Line {
            loss: 0.12,
            ..geared(5.38, false)
        };
        let grip = tarmac();
        let on_ground = Wheel {
            rolling: Some(rolling(&grip, 20.0)),
            resist: 0.0,
            inertia: 2.5,
            stood: None,
        };
        let wheels = [on_ground; 4];
        for torque in [100.0, -60.0] {
            let mut spins = [20.0 / 0.395; 4];
            let mut crank = Crank {
                speed: 5.38 * 20.0 / 0.395,
                ..Default::default()
            };
            let mut engine = |_: &Crank| Turned {
                torque,
                ..Default::default()
            };
            let mut ran = Ran::default();
            for _ in 0..30 {
                ran = run(&line, &wheels, &mut spins, &mut crank, &mut engine, DT);
            }
            let at_wheels = ran.wheels[2].driven + ran.wheels[3].driven;
            let wanted = if torque > 0.0 {
                0.88 * 5.38 * torque
            } else {
                1.12 * 5.38 * torque
            };
            // The ground's speed is held, so the engine's torque is all
            // passed on but for what still speeds the wheels' slip.
            assert!(
                (at_wheels - wanted).abs() < 0.03 * wanted.abs(),
                "{at_wheels} {wanted}"
            );
        }
    }

    /// The handbrake holds the rear crown wheel, and through the tie the
    /// front one.
    #[test]
    fn the_handbrake_is_on_the_transmission() {
        for tied in [false, true] {
            let line = Line {
                brake: 3000.0,
                tied,
                ..loose()
            };
            let wheels = in_the_air();
            let mut spins = [10.0; 4];
            let mut ran = Ran::default();
            for _ in 0..30 {
                ran = run(
                    &line,
                    &wheels,
                    &mut spins,
                    &mut Crank::default(),
                    &mut dead,
                    DT,
                );
            }
            assert_eq!((spins[2], spins[3]), (0.0, 0.0));
            assert!(ran.held && ran.wheels[2].locked);
            if tied {
                assert_eq!((spins[0], spins[1]), (0.0, 0.0));
                assert!(ran.wheels[0].locked);
            } else {
                assert_eq!((spins[0], spins[1]), (10.0, 10.0));
                assert!(!ran.wheels[0].locked);
            }
        }
    }

    /// A stopped engine holds the wheels through the gears up to its
    /// compression, and is turned by more.
    #[test]
    fn a_stopped_engine_holds_through_the_gears() {
        let engine = umz451();
        // Second gear.
        let line = geared(2.64 * 5.38, false);
        let grip = tarmac();
        let mut stopped =
            |crank: &Crank| engine::turn(&engine, &Firing::default(), crank.speed, 0.0, 0);
        // The ground creeping back under both rear wheels: the tyres pull
        // the wheels with it.
        let pulled = |creep: f32| Wheel {
            rolling: Some(rolling(&grip, -creep)),
            resist: 0.0,
            inertia: 2.5,
            stood: None,
        };
        let air = in_the_air()[0];
        // 0.05 m/s of creep: 9.0 x 0.05 of 4,000 N at 0.395 m, twice, is
        // 1,422 N m at the crown wheel and 100 N m at the crank. It holds.
        let wheels = [air, air, pulled(0.05), pulled(0.05)];
        let (mut spins, mut crank) = ([0.0; 4], Crank::default());
        let ran = run(&line, &wheels, &mut spins, &mut crank, &mut stopped, DT);
        assert!(ran.held && ran.clutch_locked);
        assert_eq!((crank.speed, spins[2], spins[3]), (0.0, 0.0, 0.0));
        assert!((ran.clutch - 100.0).abs() < 2.0, "{}", ran.clutch);
        // 0.2 m/s is past the tyres' peak: 0.83 of 4,000 N each, 185 N m
        // at the crank, more than its 120 and less than the clutch's 260.
        // The engine is turned.
        let wheels = [air, air, pulled(0.2), pulled(0.2)];
        let ran = run(&line, &wheels, &mut spins, &mut crank, &mut stopped, DT);
        assert!(!ran.held);
        assert!(crank.speed < 0.0 && spins[2] < 0.0, "{crank:?} {spins:?}");
    }

    /// With one wheel of the driven axle in the air an open differential
    /// sends the spin there: the wheel on the ground gets no more torque
    /// than the one in the air takes.
    #[test]
    fn an_open_differential_spins_the_free_wheel() {
        let line = geared(4.12 * 5.38, false);
        let grip = tarmac();
        let on_ground = Wheel {
            rolling: Some(rolling(&grip, 0.0)),
            resist: 0.0,
            inertia: 2.5,
            stood: None,
        };
        let air = in_the_air()[0];
        let wheels = [air, air, on_ground, air];
        let (mut spins, mut crank) = ([0.0; 4], Crank::default());
        let mut pulling = |_: &Crank| Turned {
            torque: 100.0,
            ..Default::default()
        };
        let mut ran = Ran::default();
        for _ in 0..60 {
            ran = run(&line, &wheels, &mut spins, &mut crank, &mut pulling, DT);
        }
        assert!(spins[3] > 20.0 * spins[2].abs().max(0.1), "{spins:?}");
        assert!((ran.wheels[2].driven - ran.wheels[3].driven).abs() < 1.0);
        // The front axle is not engaged.
        assert_eq!(ran.wheels[0].driven, 0.0);
    }
}
