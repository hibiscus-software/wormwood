/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The flash, its light and the smoke of a shot (handoff W5).
//!
//! The flash is at the muzzle and is shaped by what is fitted there: a
//! bare muzzle has a ball and a jet ahead, a device with ports a jet a
//! port and a small one ahead, a suppressor none, but for a faint one
//! on the first round after a rest. It is there for a frame or two and
//! no two are alike. It stays on its muzzle: a flash of a held rifle
//! is in the rifle's own space.
//!
//! The light is a point light without shadows, from a small pool: there
//! are never more than the pool has.
//!
//! The smoke is a wisp a shot from the muzzle and a smaller one from
//! the ejection port (with the case), thicker as a burst goes on; it
//! takes the wind and is gone in two or three seconds. A suppressor
//! keeps the gas in: less from the muzzle and more from the port.

use bevy::prelude::*;

use super::{
    Device, Effects, EffectsTuning, Fired, FlashTuning, SmokeTuning, Wisp,
    heat::hotter,
    pool::{Dice, Facing, Frames, Particle, Pool},
    rgb,
    sheet::{dust, glow},
};
use crate::{
    inventory::{Definitions, Items, fitting, instance::ItemId},
    render::light_layers,
    weapon::{
        Corrections,
        fire::{CaseEjected, ShotFired},
        held::HeldRifle,
        wear::{Kept, WearTuning},
    },
};

/// A muzzle: where it is, the way the bullet leaves and which way is
/// up for the weapon; in the space of `anchor` if there is one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Muzzle {
    pub at: Vec3,
    pub way: Vec3,
    pub up: Vec3,
    pub anchor: Option<Entity>,
}

/// What kind of flash a shot has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flash {
    Open,
    /// A suppressor's first round after a rest.
    Faint,
    None,
}

/// The flash of a shot from a weapon that last fired `since` seconds
/// ago (never, if nothing).
pub fn flash_of(suppressed: bool, since: Option<f32>, rest_s: f32) -> Flash {
    match (suppressed, since) {
        (false, _) => Flash::Open,
        (true, Some(since)) if since < rest_s => Flash::None,
        (true, _) => Flash::Faint,
    }
}

/// The device of the fitted parts that shapes the flash: the first of
/// them the data names, else a bare muzzle.
pub fn device<'a>(tuning: &'a FlashTuning, ids: impl IntoIterator<Item = &'a str>) -> &'a Device {
    ids.into_iter()
        .find_map(|id| tuning.devices.get(id))
        .unwrap_or(&tuning.bare)
}

/// Makes the flash of one shot.
pub fn flash(
    tuning: &FlashTuning,
    device: &Device,
    muzzle: &Muzzle,
    kind: Flash,
    dice: &mut Dice,
    pool: &mut Pool,
) {
    let (ball, bright) = match kind {
        Flash::Open => (device.ball_m, tuning.brightness),
        Flash::Faint => (
            tuning.suppressed.ball_m,
            tuning.brightness * tuning.suppressed.brightness,
        ),
        Flash::None => return,
    };
    let glow_of = |dice: &mut Dice| rgb(tuning.colour) * bright * dice.about(tuning.vary);
    let base = Particle {
        anchor: muzzle.anchor,
        life: tuning.life_s,
        fade: 0.5,
        ..default()
    };
    // The ball, a little ahead of the crown.
    let width = ball * dice.about(tuning.vary);
    pool.add(Particle {
        at: muzzle.at + muzzle.way * width * 0.3,
        size: (width, width * 1.25),
        roll: dice.roll() * std::f32::consts::TAU,
        colour: glow_of(&mut *dice),
        frames: Frames {
            first: glow::BALL.first + dice.pick(glow::BALL.count),
            frames: 1,
        },
        ..base
    });
    if kind == Flash::Faint {
        return;
    }
    let jet = |way: Vec3, long: f32, dice: &mut Dice| {
        let long = long * dice.about(tuning.vary);
        Particle {
            at: muzzle.at,
            size: (long * device.jet_wide, long * device.jet_wide * 1.2),
            long: 1.0 / device.jet_wide.max(1e-3),
            facing: Facing::Along(way),
            colour: glow_of(&mut *dice),
            frames: Frames {
                first: glow::JET.first + dice.pick(glow::JET.count),
                frames: 1,
            },
            ..base
        }
    };
    if device.forward_m > 0.0 {
        let way = dice.cone(muzzle.way, 0.06);
        pool.add(jet(way, device.forward_m, &mut *dice));
    }
    // A jet a port, round the bore from straight up.
    let side = muzzle.way.cross(muzzle.up).normalize_or_zero();
    let up = side.cross(muzzle.way);
    for &(round, long) in &device.jets {
        let (sin, cos) = round.to_radians().sin_cos();
        // Out of its port and a little forward.
        let way = (up * cos + side * sin + muzzle.way * 0.15).normalize();
        let way = dice.cone(way, 0.08);
        pool.add(jet(way, long, &mut *dice));
    }
}

/// Makes one wisp of smoke that leaves `at` along `way`, in the world;
/// `thick` times as thick as the data has it.
pub fn wisp(
    smoke: &SmokeTuning,
    of: &Wisp,
    (at, way): (Vec3, Vec3),
    thick: f32,
    dice: &mut Dice,
    pool: &mut Pool,
) {
    if thick <= 0.0 {
        return;
    }
    let way = dice.cone(way, 0.25);
    let shade = dice.about(0.08);
    pool.add(Particle {
        at,
        velocity: way * dice.between(of.speed_ms) + Vec3::Y * smoke.rise_ms,
        life: dice.between(of.life_s),
        size: (of.size_m.0, of.size_m.1 * dice.about(0.2)),
        roll: dice.roll() * std::f32::consts::TAU,
        spin: (dice.roll() - 0.5) * 0.8,
        colour: rgb(smoke.colour) * shade,
        alpha: (of.alpha * thick).min(1.0),
        fade_in: 0.06,
        fade: 1.5,
        frames: Frames {
            first: dust::SMOKE.first
                + dice.pick(dust::SMOKE.count / dust::SMOKE_FRAMES) * dust::SMOKE_FRAMES,
            frames: dust::SMOKE_FRAMES,
        },
        drag: smoke.drag,
        // It keeps rising against the drag: the air it is in is warm.
        gravity: -smoke.rise_ms * smoke.drag,
        wind: smoke.wind,
        ..default()
    });
}

/// How much thicker the wisp of the `run`th shot of a burst is.
pub fn built_up(smoke: &SmokeTuning, run: u32) -> f32 {
    (1.0 + smoke.build * run.saturating_sub(1) as f32).min(smoke.build_most)
}

/// Counts a shot into what the weapon has fired: the burst goes on if
/// the last one was within the gap. Gives the flash it has.
pub fn count(
    fired: &mut Fired,
    known: bool,
    now: f32,
    suppressed: bool,
    tuning: &EffectsTuning,
) -> Flash {
    let since = known.then_some(now - fired.at);
    let kind = flash_of(suppressed, since, tuning.flash.suppressed.rest_s);
    fired.run = match since {
        Some(since) if since <= tuning.smoke.gap_s => fired.run + 1,
        _ => 1,
    };
    fired.at = now;
    fired.suppressed = suppressed;
    kind
}

/// One light of the flash's pool, and how long it still burns.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct FlashLight {
    pub left: f32,
}

pub(super) fn setup(mut commands: Commands, tuning: Res<EffectsTuning>) {
    let light = &tuning.light;
    for _ in 0..tuning.limits.lights {
        commands.spawn((
            Name::new("Muzzle flash light"),
            FlashLight::default(),
            PointLight {
                color: Color::linear_rgb(light.colour.0, light.colour.1, light.colour.2),
                intensity: 0.0,
                range: light.range_m,
                radius: 0.03,
                shadow_maps_enabled: false,
                ..default()
            },
            light_layers(),
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
    }
}

type Lit<'a> = (
    &'a mut FlashLight,
    &'a mut PointLight,
    &'a mut Transform,
    &'a mut Visibility,
);

/// Puts out the lights whose time is over.
pub(super) fn dim(time: Res<Time>, mut lights: Query<Lit>, mut counts: ResMut<super::Counts>) {
    let dt = time.delta_secs();
    let mut lit = 0;
    for (mut light, mut point, _, mut visibility) in &mut lights {
        if light.left <= 0.0 {
            continue;
        }
        light.left -= dt;
        if light.left <= 0.0 {
            point.intensity = 0.0;
            *visibility = Visibility::Hidden;
        } else {
            lit += 1;
        }
    }
    if counts.lights != lit {
        counts.lights = lit;
    }
}

type Rifles<'w, 's> = Query<'w, 's, (Entity, &'static HeldRifle, &'static GlobalTransform)>;

/// The rifle that shows a weapon in somebody's hands.
fn shown(rifles: &Rifles, weapon: ItemId) -> Option<(Entity, GlobalTransform)> {
    rifles
        .iter()
        .find(|(_, held, _)| held.up >= 1.0 && held.weapon.is_some_and(|(id, _)| id == weapon))
        .map(|(entity, _, placed)| (entity, *placed))
}

/// Makes the flash, the light and the smoke of the shots of this frame.
pub(super) fn shots(
    time: Res<Time>,
    (tuning, corrections): (Res<EffectsTuning>, Res<Corrections>),
    (items, defs, wear, kept): (Res<Items>, Res<Definitions>, Res<WearTuning>, Res<Kept>),
    mut effects: ResMut<Effects>,
    (mut fired, mut ejected): (MessageReader<ShotFired>, MessageReader<CaseEjected>),
    rifles: Rifles,
    mut lights: Query<Lit>,
) {
    let now = time.elapsed_secs();
    let effects = &mut *effects;
    for shot in fired.read() {
        let known = effects.fired.contains_key(&shot.weapon);
        let record = effects.fired.entry(shot.weapon).or_default();
        let kind = count(record, known, now, shot.suppressed, &tuning);
        let run = record.run;
        let way = shot.direction.normalize_or(Vec3::NEG_Z);
        let rifle = shown(&rifles, shot.weapon);
        if corrections.flash && kind != Flash::None {
            let ids = fitting::parts(&items, &defs, shot.weapon)
                .into_iter()
                .filter_map(|part| items.get(part))
                .map(|item| defs.get(item.def).id.as_str());
            let device = device(&tuning.flash, ids);
            // On a held rifle the flash is in the rifle's own space, so
            // that it stays on a muzzle that moves.
            let muzzle = match rifle {
                Some((entity, placed)) => {
                    let own = placed.affine().inverse();
                    Muzzle {
                        at: own.transform_point3(shot.muzzle),
                        way: own.transform_vector3(way).normalize_or(Vec3::NEG_Z),
                        up: Vec3::Y,
                        anchor: Some(entity),
                    }
                }
                None => Muzzle {
                    at: shot.muzzle,
                    way,
                    up: Vec3::Y,
                    anchor: None,
                },
            };
            flash(
                &tuning.flash,
                device,
                &muzzle,
                kind,
                &mut effects.dice,
                &mut effects.glow,
            );
            // The light takes the place of the one nearest its end.
            let next = lights
                .iter_mut()
                .min_by(|a, b| a.0.left.total_cmp(&b.0.left));
            if let Some((mut light, mut point, mut at, mut visibility)) = next {
                let share = if kind == Flash::Faint {
                    tuning.light.suppressed
                } else {
                    1.0
                };
                light.left = tuning.light.life_s;
                point.intensity =
                    tuning.light.lumens * share * effects.dice.about(tuning.light.vary);
                at.translation = shot.muzzle + way * tuning.light.ahead_m;
                *visibility = Visibility::Visible;
            }
        }
        if corrections.smoke {
            // A hot barrel burns off what is on it: thicker smoke, and
            // longer in the air (handoff W6).
            let smokes = kept
                .get(shot.weapon)
                .map_or(0.0, |worn| wear.heat.smoke(worn.heat.barrel));
            let (hot, of) = hotter(&wear.hot, &tuning.smoke.muzzle, smokes);
            let thick = built_up(&tuning.smoke, run)
                * hot
                * if shot.suppressed {
                    tuning.smoke.suppressed.muzzle
                } else {
                    1.0
                };
            wisp(
                &tuning.smoke,
                &of,
                (shot.muzzle, way),
                thick,
                &mut effects.dice,
                &mut effects.dust,
            );
        }
    }
    for case in ejected.read() {
        // A round that was never fired brings no smoke out with it.
        let (false, Some(port), true) = (case.live, case.port, corrections.smoke) else {
            continue;
        };
        let record = effects.fired.get(&case.weapon).copied().unwrap_or_default();
        // Out to the side the port is on, and up a little.
        let way = shown(&rifles, case.weapon).map_or(Vec3::Y, |(_, placed)| {
            (*placed.right() + *placed.up() * 0.5).normalize()
        });
        let thick = built_up(&tuning.smoke, record.run)
            * if record.suppressed {
                tuning.smoke.suppressed.port
            } else {
                1.0
            };
        wisp(
            &tuning.smoke,
            &tuning.smoke.port,
            (port, way),
            thick,
            &mut effects.dice,
            &mut effects.dust,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn muzzle() -> Muzzle {
        Muzzle {
            at: Vec3::new(0.0, 0.03, -0.5),
            way: Vec3::NEG_Z,
            up: Vec3::Y,
            anchor: None,
        }
    }

    /// A bare muzzle has a ball about 20 cm across and a jet ahead; the
    /// three-port device a small ball, a jet ahead and a jet out of
    /// each port (left, up, right); a suppressor none, but a faint
    /// small one for the first round after its rest. All of it is gone
    /// within 25 ms, and no two flashes are alike.
    #[test]
    fn the_flash_is_shaped_by_the_muzzle() {
        let tuning = EffectsTuning::from_repository();
        let flash_tuning = &tuning.flash;
        let made = |device: &Device, kind, seed| {
            let mut pool = Pool::new(64);
            flash(
                flash_tuning,
                device,
                &muzzle(),
                kind,
                &mut Dice::new(seed),
                &mut pool,
            );
            pool
        };
        let bare = device(flash_tuning, ["MOD_BARREL_BRN180_556_13P9IN"]);
        assert_eq!(bare, &flash_tuning.bare);
        let pool = made(bare, Flash::Open, 1);
        assert_eq!(pool.live().len(), 2);
        let ball = pool.live()[0];
        assert!((0.13..=0.27).contains(&ball.size.0), "{}", ball.size.0);
        assert!(ball.colour.x > 1.0, "it is brighter than white");
        assert!(matches!(pool.live()[1].facing, Facing::Along(way) if way.z < -0.9));
        assert_ne!(pool, made(bare, Flash::Open, 2));
        for particle in pool.live() {
            assert!(particle.life <= 0.025);
        }

        let ports = device(
            flash_tuning,
            ["MOD_BARREL_BRN180_556_13P9IN", "MOD_MUZZLE_PWS_FRC_TRIAD"],
        );
        let pool = made(ports, Flash::Open, 3);
        assert_eq!(pool.live().len(), 5);
        assert!(pool.live()[0].size.0 < 0.1);
        let ways: Vec<Vec3> = pool.live()[2..]
            .iter()
            .map(|particle| match particle.facing {
                Facing::Along(way) => way,
                _ => panic!("a port's jet lies along its way"),
            })
            .collect();
        // Seen from behind the rifle: left, up, right.
        assert!(
            ways[0].x < -0.8 && ways[1].y > 0.8 && ways[2].x > 0.8,
            "{ways:?}"
        );

        assert!(made(ports, Flash::None, 4).live().is_empty());
        let faint = made(ports, Flash::Faint, 5);
        assert_eq!(faint.live().len(), 1);
        assert!(faint.live()[0].size.0 < 0.07);
        let most = flash_tuning.brightness * flash_tuning.suppressed.brightness * 1.36;
        assert!(faint.live()[0].colour.x <= most && most < flash_tuning.brightness * 0.5);

        // A pool steps it away within two frames at 60.
        let mut pool = made(bare, Flash::Open, 6);
        pool.step(1.0 / 60.0, Vec3::ZERO);
        assert_eq!(pool.live().len(), 2);
        pool.step(1.0 / 60.0, Vec3::ZERO);
        assert!(pool.live().is_empty());
    }

    /// Which shots flash: every one of an open muzzle; of a suppressed
    /// one the first, and the first after 30 s without a shot.
    #[test]
    fn a_suppressor_flashes_after_a_rest() {
        let tuning = EffectsTuning::from_repository();
        assert_eq!(flash_of(false, Some(0.1), 30.0), Flash::Open);
        let mut fired = Fired::default();
        assert_eq!(count(&mut fired, false, 100.0, true, &tuning), Flash::Faint);
        assert_eq!(count(&mut fired, true, 100.1, true, &tuning), Flash::None);
        assert_eq!(fired.run, 2);
        assert_eq!(count(&mut fired, true, 129.0, true, &tuning), Flash::None);
        assert_eq!(fired.run, 1);
        assert_eq!(count(&mut fired, true, 159.5, true, &tuning), Flash::Faint);
        assert_eq!(count(&mut fired, true, 159.6, false, &tuning), Flash::Open);
    }

    /// Smoke builds over a burst, drifts with the wind, and has cleared
    /// in three seconds; a suppressor has less at the muzzle and more
    /// at the port.
    #[test]
    fn the_smoke_builds_drifts_and_clears() {
        let tuning = EffectsTuning::from_repository();
        let smoke = &tuning.smoke;
        assert_eq!(built_up(smoke, 1), 1.0);
        assert!(built_up(smoke, 10) > built_up(smoke, 5));
        assert_eq!(built_up(smoke, 500), smoke.build_most);
        assert!(smoke.suppressed.muzzle < 1.0 && smoke.suppressed.port > 1.0);

        let mut pool = Pool::new(tuning.limits.dust);
        let mut dice = Dice::new(9);
        let wind = Vec3::new(2.0, 0.0, 0.0);
        let from = (Vec3::new(0.0, 1.5, 0.0), Vec3::NEG_Z);
        // Thirty rounds at 700 a minute, stepped at 60 Hz.
        let mut most = 0;
        let mut until = 0.0_f32;
        let mut shots = 0;
        let mut time = 0.0;
        while time < 2.6 + 3.1 {
            let dt = 1.0 / 60.0;
            pool.step(dt, wind);
            until -= dt;
            if shots < 30 && until <= 0.0 {
                shots += 1;
                until += 60.0 / 700.0;
                wisp(
                    smoke,
                    &smoke.muzzle,
                    from,
                    built_up(smoke, shots),
                    &mut dice,
                    &mut pool,
                );
            }
            most = most.max(pool.live().len());
            time += dt;
            if (time - 2.0).abs() < 0.009 {
                // Two seconds in, the first wisps have gone with the
                // wind and risen.
                let first = pool.live()[0];
                assert!(first.at.x > 2.0 && first.at.y > 1.5, "{}", first.at);
                assert!(first.width() > 0.3);
            }
        }
        assert!((20..=30).contains(&most), "{most}");
        assert!(pool.live().is_empty(), "smoke is left after three seconds");
        // No wisp is ever more than a thin veil.
        let mut pool = Pool::new(4);
        wisp(
            smoke,
            &smoke.muzzle,
            from,
            smoke.build_most,
            &mut dice,
            &mut pool,
        );
        // Strands that cover a hundredth of their quad (handoff W6b).
        assert!(pool.live()[0].alpha <= 0.8);
        wisp(smoke, &smoke.muzzle, from, 0.0, &mut dice, &mut pool);
        assert_eq!(pool.live().len(), 1);
    }
}
