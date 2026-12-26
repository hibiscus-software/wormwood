/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A bullet and what it strikes (handoff W4): whether it goes through,
//! stops or glances off, and what it does to a body. No ECS in it; the
//! numbers are `ballistics.ron`'s.

use bevy::prelude::*;
use serde::Deserialize;

use crate::{character::health::Zone, physics::Material};

/// How thick a thing of a material is to a bullet.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub enum Depth {
    /// As thick as it is, along the bullet's path.
    Measured,
    /// A skin of this many metres on the way in and another on the way
    /// out, with nothing between.
    Shell(f32),
    /// As thick as it is, but never more than this.
    AtMost(f32),
    /// It has no far side.
    Endless,
}

/// What one material does to a bullet.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaterialRule {
    pub kind: Material,
    /// The penetration a bullet spends on each centimetre of it.
    pub per_cm: f32,
    pub depth: Depth,
    /// Degrees off the surface under which a bullet may glance away.
    pub ricochet_deg: f32,
    /// The chance of it at the flattest.
    pub ricochet_chance: f32,
    /// The share of its speed a bullet that glances away keeps.
    pub ricochet_keeps: f32,
}

impl MaterialRule {
    /// Metres of it a bullet has to go through that enters where the
    /// thing is `through` metres thick along its path (none if nobody
    /// could measure it: then it has no far side).
    pub fn metres(&self, through: Option<f32>) -> f32 {
        match (self.depth, through) {
            (Depth::Shell(skin), _) => 2.0 * skin,
            (Depth::AtMost(most), Some(through)) => through.min(most),
            (Depth::AtMost(most), None) => most,
            (Depth::Measured, Some(through)) => through,
            (Depth::Measured, None) | (Depth::Endless, _) => f32::INFINITY,
        }
    }

    /// The chance a bullet glances off, meeting the surface at `graze`
    /// radians off it.
    pub fn glances(&self, graze: f32) -> f32 {
        let limit = self.ricochet_deg.to_radians();
        if limit <= 0.0 || graze >= limit {
            0.0
        } else {
            self.ricochet_chance * (1.0 - graze.max(0.0) / limit)
        }
    }
}

/// What a bullet has to spend: its load's penetration at the speed the
/// load is listed at, less as the square of its speed.
pub fn power(penetration: f32, listed_ms: f32, speed: f32) -> f32 {
    let share = speed / listed_ms.max(1.0);
    penetration * share * share
}

/// What became of a bullet that struck something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// It stayed in it.
    Stopped,
    /// It came out the far side, `metres` on, at this speed.
    Through { metres: f32, speed: f32 },
    /// It glanced away, going this way at this speed.
    Glanced { way: Vec3, speed: f32 },
}

/// A bullet going `way` at `speed` meets a surface whose normal is
/// `normal`. `through` is how thick the thing is along the path, if it
/// could be measured; `roll` and `turn` are two rolls from 0 up to 1.
#[allow(clippy::too_many_arguments)]
pub fn meet(
    rule: &MaterialRule,
    way: Vec3,
    normal: Vec3,
    speed: f32,
    has: f32,
    through: Option<f32>,
    roll: f32,
    turn: f32,
) -> Outcome {
    // The angle off the surface: a right angle is square on.
    let graze = (-way.dot(normal)).clamp(0.0, 1.0).asin();
    if roll < rule.glances(graze) {
        // Off the surface at a flatter angle than it came in, and a
        // little to one side.
        let along = (way - normal * way.dot(normal)).normalize_or(way);
        let side = along.cross(normal);
        let lift = (0.3 + 0.5 * turn) * graze;
        let yaw = (turn - 0.5) * 0.2;
        let out = (along * lift.cos() + normal * lift.sin() + side * yaw).normalize_or(along);
        return Outcome::Glanced {
            way: out,
            speed: speed * rule.ricochet_keeps,
        };
    }
    let metres = rule.metres(through);
    let needs = rule.per_cm * metres * 100.0;
    if !needs.is_finite() || needs >= has || has <= 0.0 {
        return Outcome::Stopped;
    }
    Outcome::Through {
        metres: match rule.depth {
            // Out of the far skin, wherever that is.
            Depth::Shell(_) => through.unwrap_or(metres),
            _ => through.map_or(metres, |through| through.max(metres)),
        },
        speed: speed * (1.0 - needs / has).sqrt(),
    }
}

/// The zone of a standing body a bullet strikes: `height` is how far up
/// the body the hit is, 0 at the feet to 1 at the crown, and `side` how
/// far to its right of its middle, as a share of half its width (its
/// left is below zero).
pub fn zone(height: f32, side: f32) -> Zone {
    let arm = side.abs() > 0.62;
    let right = side >= 0.0;
    match height {
        h if h >= 0.87 => Zone::Head,
        h if h >= 0.50 && arm => {
            if right {
                Zone::RightArm
            } else {
                Zone::LeftArm
            }
        }
        h if h >= 0.66 => Zone::Thorax,
        h if h >= 0.50 => Zone::Stomach,
        _ if right => Zone::RightLeg,
        _ => Zone::LeftLeg,
    }
}

/// A bullet's energy, joules.
pub fn energy(mass_kg: f32, speed: f32) -> f32 {
    0.5 * mass_kg * speed * speed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weapon::ballistics::Rules;

    /// M855 at the muzzle of the 13.9 inch barrel: 31 at 948 m/s.
    fn m855() -> f32 {
        power(31.0, 948.0, 948.0 * 0.895)
    }

    fn square_on(rules: &Rules, material: Material, metres: f32, has: f32) -> Outcome {
        meet(
            rules.material(material),
            Vec3::NEG_Z,
            Vec3::Z,
            848.0,
            has,
            Some(metres),
            0.99,
            0.5,
        )
    }

    /// The table, as the materials stand: what M855 goes through square
    /// on at the muzzle, and what stops it.
    #[test]
    fn the_table_stops_what_it_should() {
        let rules = Rules::from_repository();
        let has = m855();
        let through = |material, metres| {
            matches!(
                square_on(&rules, material, metres, has),
                Outcome::Through { .. }
            )
        };
        // A plank, a door, a fence: through. Half a metre of pine: not.
        assert!(through(Material::SoftWood, 0.05));
        assert!(through(Material::SoftWood, 0.30));
        assert!(!through(Material::SoftWood, 0.50));
        // A thin trunk: through. A thick one: not.
        assert!(through(Material::ThickWood, 0.15));
        assert!(!through(Material::ThickWood, 0.35));
        // Half a brick: through. A wall a brick thick: not.
        assert!(through(Material::Brick, 0.05));
        assert!(!through(Material::Brick, 0.12));
        // A concrete wall of ten centimetres: not, with any load.
        assert!(!through(Material::Concrete, 0.10));
        assert!(through(Material::Concrete, 0.03));
        let ap = power(60.0, 948.0, 848.0);
        assert!(!matches!(
            square_on(&rules, Material::Concrete, 0.10, ap),
            Outcome::Through { .. }
        ));
        // Bodywork: through, whatever the hull's width. Plate: not.
        assert!(through(Material::SteelSheet, 1.8));
        assert!(through(Material::ThickSteel, 0.005));
        assert!(!through(Material::ThickSteel, 0.012));
        // Glass and a body: through. The ground: never.
        assert!(through(Material::Glass, 0.5));
        assert!(through(Material::Flesh, 0.6));
        assert!(!through(Material::Soil, 0.01));
        // What is left: more wall, less speed; and a slow bullet has
        // less to spend.
        let speed = |metres| match square_on(&rules, Material::SoftWood, metres, has) {
            Outcome::Through { speed, .. } => speed,
            other => panic!("{other:?}"),
        };
        assert!(speed(0.02) > speed(0.2) && speed(0.2) > 0.0 && speed(0.02) < 848.0);
        assert!(power(31.0, 948.0, 474.0) < has * 0.33);
        // Out of a hull's far side, however little steel there was.
        assert_eq!(
            square_on(&rules, Material::SteelSheet, 1.8, has),
            Outcome::Through {
                metres: 1.8,
                speed: 848.0 * (1.0 - 35.0 * 0.24 / has).sqrt()
            }
        );
    }

    /// A bullet glances off under the material's angle and never over
    /// it; the flatter, the likelier; and it leaves off the surface.
    #[test]
    fn ricochets_come_under_the_angle() {
        let rules = Rules::from_repository();
        let steel = rules.material(Material::ThickSteel);
        let at = |degrees: f32, roll: f32| {
            let angle = degrees.to_radians();
            let way = Vec3::new(0.0, -angle.sin(), -angle.cos());
            meet(steel, way, Vec3::Y, 800.0, 10.0, Some(0.02), roll, 0.5)
        };
        // Over the angle: never, with the luckiest roll.
        assert_eq!(at(steel.ricochet_deg + 1.0, 0.0), Outcome::Stopped);
        assert_eq!(at(60.0, 0.0), Outcome::Stopped);
        // Under it: by the roll. At 5 of 20 degrees the chance is three
        // quarters of 0.6.
        assert!((steel.glances(5.0_f32.to_radians()) - 0.45).abs() < 1e-4);
        assert!(matches!(at(5.0, 0.44), Outcome::Glanced { .. }));
        assert_eq!(at(5.0, 0.46), Outcome::Stopped);
        let Outcome::Glanced { way, speed } = at(5.0, 0.0) else {
            panic!()
        };
        assert!(way.y > 0.0 && way.z < -0.9, "{way}");
        assert!((speed - 800.0 * steel.ricochet_keeps).abs() < 1e-3);
        assert!((way.length() - 1.0).abs() < 1e-4);
        // Flesh never turns one.
        assert_eq!(rules.material(Material::Flesh).glances(0.01), 0.0);
        // Every material is in the table.
        for material in Material::ALL {
            assert_eq!(rules.material(material).kind, material);
        }
    }

    #[test]
    fn zones_by_where_a_body_is_struck() {
        assert_eq!(zone(0.95, 0.0), Zone::Head);
        assert_eq!(zone(0.75, 0.1), Zone::Thorax);
        assert_eq!(zone(0.75, 0.8), Zone::RightArm);
        assert_eq!(zone(0.60, -0.8), Zone::LeftArm);
        assert_eq!(zone(0.55, 0.0), Zone::Stomach);
        assert_eq!(zone(0.3, 0.2), Zone::RightLeg);
        assert_eq!(zone(0.1, -0.9), Zone::LeftLeg);
        // 4 g at 848 m/s: about 1440 J.
        assert!((energy(0.00402, 848.0) - 1445.0).abs() < 5.0);
    }
}
