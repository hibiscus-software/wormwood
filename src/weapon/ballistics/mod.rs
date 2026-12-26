/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Bullets (handoff W4, step 5). Each one fired is flown: slowed by the
//! air as the G7 standard has it and pulled down by gravity
//! ([`flight`]), and every physics step the stretch it has just flown
//! is cast into the world, so that however fast it goes it meets what
//! is in its way ([`step`]). What it meets it goes through, stops in or
//! glances off ([`terminal`]).
//!
//! All of that is plain code with no ECS in it, worked on a [`Field`]:
//! the world as a bullet sees it. [`world`] is the field of the game
//! (Avian's colliders) and tells the rest what happened; [`cases`]
//! throws the spent cases, [`tracer`] draws the tracers, [`debug`] is
//! the Weapon tab's part.

pub mod cases;
mod debug;
pub mod flight;
pub mod terminal;
mod tracer;
pub mod world;

use bevy::prelude::*;
use serde::Deserialize;

use crate::{
    core::tiered_textures::on_disk,
    inventory::{
        Definitions,
        defs::{DefId, ammo::Tracer},
    },
    physics::Material,
};
use flight::{Air, Drag, Sky};
use terminal::{MaterialRule, Outcome};

/// The data file, under `assets/`.
pub const FILE: &str = "data/ballistics.ron";

/// `cases` of the file.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseRules {
    pub most: usize,
    pub seconds: f32,
    pub speed_ms: f32,
    pub out: f32,
    pub up: f32,
    pub back: f32,
    pub scatter: f32,
    pub spin_rad_s: f32,
    pub radius_m: f32,
    pub length_m: f32,
    pub mass_kg: f32,
}

/// `tracer` of the file.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TracerRules {
    pub streak_s: f32,
    pub radius_m: f32,
    pub brightness: f32,
}

/// The numbers of ballistics (`ballistics.ron`).
#[derive(Resource, Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub air: Air,
    pub slice_s: f32,
    pub max_seconds: f32,
    pub max_metres: f32,
    pub spent_ms: f32,
    pub clear_of_shooter_m: f32,
    pub group_share: f32,
    pub fragment_above_ms: f32,
    pub fragment_damage: f32,
    pub heavy_bleed_damage: f32,
    pub passed_within_m: f32,
    pub g7: Drag,
    pub materials: Vec<MaterialRule>,
    pub cases: CaseRules,
    pub tracer: TracerRules,
}

impl Rules {
    pub fn load() -> Self {
        let path = on_disk(FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let rules: Self = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        rules.g7.check(from);
        assert!(
            rules.air.density > 0.0 && rules.air.sound_ms > 0.0 && rules.slice_s > 0.0,
            "{from}: the air and the slice are above zero"
        );
        for material in Material::ALL {
            let listed = rules
                .materials
                .iter()
                .filter(|rule| rule.kind == material)
                .count();
            assert!(listed == 1, "{from}: materials: {material:?} once");
        }
        assert!(
            rules.materials.iter().all(|rule| rule.per_cm > 0.0
                && (0.0..=1.0).contains(&rule.ricochet_chance)
                && (0.0..1.0).contains(&rule.ricochet_keeps)),
            "{from}: materials: per_cm above zero, chances and shares from 0 to 1"
        );
        assert!(
            rules.cases.most > 0 && rules.cases.seconds > 0.0,
            "{from}: cases: some, for some time"
        );
        rules
    }

    #[cfg(test)]
    pub fn from_repository() -> Self {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(FILE);
        Self::parse(&std::fs::read_to_string(&path).unwrap(), FILE)
    }

    pub fn sky(&self) -> Sky<'_> {
        Sky {
            air: self.air,
            drag: &self.g7,
            slice: self.slice_s,
        }
    }

    pub fn material(&self, material: Material) -> &MaterialRule {
        self.materials
            .iter()
            .find(|rule| rule.kind == material)
            .expect("every material is in the table")
    }
}

/// The rolls of the bullets: where in its group each one goes, whether
/// it glances off, whether it breaks up.
#[derive(Clone, Copy, Debug)]
pub struct Chance(u64);

impl Chance {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    /// From 0 up to 1.
    pub fn roll(&mut self) -> f32 {
        // xorshift64*.
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        let bits = self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 40;
        bits as f32 / (1u64 << 24) as f32
    }
}

/// What a bullet is, whatever it is doing: its load's figures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub load: DefId,
    pub mass_kg: f32,
    pub bc_g7: f32,
    /// The speed its penetration and damage are listed at.
    pub listed_ms: f32,
    pub penetration: f32,
    pub damage: f32,
    pub fragment_chance: f32,
    /// Its own share of the group, minutes of angle.
    pub accuracy_moa: f32,
    pub tracer: Option<Tracer>,
}

impl Round {
    /// The bullet of a load; nothing for what is not a round.
    pub fn of(defs: &Definitions, load: DefId) -> Option<Self> {
        let ammo = defs.get(load).ammo.as_ref()?;
        Some(Self {
            load,
            mass_kg: ammo.mass_g / 1000.0,
            bc_g7: ammo.bc_g7,
            listed_ms: ammo.velocity_ms,
            penetration: ammo.penetration,
            damage: ammo.damage,
            fragment_chance: ammo.fragment_chance,
            accuracy_moa: ammo.accuracy_moa,
            tracer: ammo.tracer,
        })
    }
}

/// A bullet in flight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    /// Its number: they are counted from one as they are fired.
    pub id: u32,
    pub round: Round,
    pub at: Vec3,
    pub velocity: Vec3,
    /// Seconds since it left.
    pub age: f32,
    /// Metres it has flown.
    pub travelled: f32,
    /// Whoever fired it.
    pub shooter: Option<Entity>,
}

/// The first thing in a bullet's way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Struck {
    /// Metres along the way to where it is met.
    pub distance: f32,
    pub normal: Vec3,
    pub material: Material,
    /// How thick the thing is along the way, if it can be told.
    pub through: Option<f32>,
    pub entity: Option<Entity>,
}

/// The world as a bullet sees it.
pub trait Field {
    /// The first thing within `reach` metres of `from`, going `way`.
    /// `skip` is not looked at (the shooter, while the bullet is still
    /// by the muzzle).
    fn first(&self, from: Vec3, way: Dir3, reach: f32, skip: Option<Entity>) -> Option<Struck>;
}

/// A bullet struck something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub shot: u32,
    pub load: DefId,
    pub shooter: Option<Entity>,
    pub entity: Option<Entity>,
    pub point: Vec3,
    /// The surface's, toward where the bullet came from.
    pub normal: Vec3,
    /// The way the bullet was going.
    pub way: Vec3,
    pub material: Material,
    /// As it struck: metres a second, joules, and the penetration it
    /// had left to spend.
    pub speed: f32,
    pub energy: f32,
    pub power: f32,
    /// Metres it had flown.
    pub travelled: f32,
    pub outcome: Outcome,
}

/// The most things one bullet strikes in one step.
const MOST_STRIKES: usize = 8;
/// How far past a surface a bullet is put that has gone through it or
/// glanced off it, metres, so that it does not strike it again.
const SKIN: f32 = 0.002;

/// Flies a bullet for `seconds` and has it meet what is in its way.
/// The whole stretch flown is cast into the field, however long, so
/// nothing in it is ever skipped. Says whether the bullet still flies.
pub fn step(
    shot: &mut Shot,
    seconds: f32,
    rules: &Rules,
    field: &dyn Field,
    chance: &mut Chance,
    hits: &mut Vec<Hit>,
) -> bool {
    let sky = rules.sky();
    let mut left = seconds;
    for _ in 0..MOST_STRIKES {
        if left <= 0.0 {
            break;
        }
        let (next, going) = sky.fly(shot.round.bc_g7, shot.at, shot.velocity, left);
        let chord = next - shot.at;
        let reach = chord.length();
        let Ok(way) = Dir3::new(chord) else {
            break;
        };
        let skip = shot
            .shooter
            .filter(|_| shot.travelled < rules.clear_of_shooter_m);
        let Some(struck) = field.first(shot.at, way, reach, skip) else {
            shot.travelled += reach;
            shot.age += left;
            (shot.at, shot.velocity) = (next, going);
            break;
        };
        let share = (struck.distance / reach.max(1e-6)).clamp(0.0, 1.0);
        let before = shot.velocity.length();
        let speed = before + (going.length() - before) * share;
        let point = shot.at + way * struck.distance;
        shot.age += left * share;
        shot.travelled += struck.distance;
        left *= 1.0 - share;
        // The normal faces the bullet; with none (it began inside the
        // thing), square on.
        let normal = match struck.normal.try_normalize() {
            Some(normal) if normal.dot(*way) > 0.0 => -normal,
            Some(normal) => normal,
            None => -*way,
        };
        let has = terminal::power(shot.round.penetration, shot.round.listed_ms, speed);
        let outcome = terminal::meet(
            rules.material(struck.material),
            *way,
            normal,
            speed,
            has,
            struck.through,
            chance.roll(),
            chance.roll(),
        );
        hits.push(Hit {
            shot: shot.id,
            load: shot.round.load,
            shooter: shot.shooter,
            entity: struck.entity,
            point,
            normal,
            way: *way,
            material: struck.material,
            speed,
            energy: terminal::energy(shot.round.mass_kg, speed),
            power: has,
            travelled: shot.travelled,
            outcome,
        });
        match outcome {
            Outcome::Stopped => {
                shot.at = point;
                shot.velocity = Vec3::ZERO;
                return false;
            }
            Outcome::Through { metres, speed } => {
                shot.at = point + way * (metres + SKIN);
                shot.travelled += metres;
                shot.velocity = way * speed;
            }
            Outcome::Glanced { way: out, speed } => {
                shot.at = point + normal * SKIN;
                shot.velocity = out * speed;
            }
        }
        if shot.velocity.length() < rules.spent_ms {
            return false;
        }
    }
    shot.age < rules.max_seconds
        && shot.travelled < rules.max_metres
        && shot.velocity.length() >= rules.spent_ms
}

pub(super) fn build(app: &mut App) {
    app.insert_resource(Rules::load());
    world::build(app);
    cases::build(app);
    tracer::build(app);
    debug::build(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A slab across the range: everything between two distances
    /// downrange (-Z), as far as the eye can see to the sides.
    struct Wall {
        near: f32,
        thick: f32,
        material: Material,
    }

    impl Field for Wall {
        fn first(&self, from: Vec3, way: Dir3, reach: f32, _: Option<Entity>) -> Option<Struck> {
            let (front, back) = (-self.near, -self.near - self.thick);
            let through = Some(self.thick / way.z.abs().max(1e-6));
            let struck = |distance: f32, normal: Vec3| Struck {
                distance,
                normal,
                material: self.material,
                through,
                entity: None,
            };
            if from.z <= front && from.z >= back {
                // Inside it.
                return Some(struck(0.0, Vec3::ZERO));
            }
            if from.z > front && way.z < 0.0 {
                let distance = (front - from.z) / way.z;
                return (distance <= reach).then(|| struck(distance, Vec3::Z));
            }
            if from.z < back && way.z > 0.0 {
                let distance = (back - from.z) / way.z;
                return (distance <= reach).then(|| struck(distance, Vec3::NEG_Z));
            }
            None
        }
    }

    fn m855(defs: &Definitions) -> Round {
        Round::of(defs, defs.find("AMMO_556X45_M855").unwrap()).unwrap()
    }

    fn fired(round: Round, speed: f32) -> Shot {
        Shot {
            id: 1,
            round,
            at: Vec3::new(0.0, 1.5, 0.0),
            velocity: Vec3::NEG_Z * speed,
            age: 0.0,
            travelled: 0.0,
            shooter: None,
        }
    }

    /// A wall of ten centimetres of concrete is never flown through,
    /// whatever the length of a step and wherever in a step it lies:
    /// the bullet stops in its face.
    #[test]
    fn nothing_tunnels_through_a_wall() {
        let rules = Rules::from_repository();
        let defs = Definitions::from_repository();
        let round = m855(&defs);
        for hertz in [10.0_f32, 30.0, 60.0, 144.0, 1000.0] {
            for near in [0.5_f32, 7.3, 14.1, 28.0, 99.95, 100.0, 311.7] {
                let wall = Wall {
                    near,
                    thick: 0.10,
                    material: Material::Concrete,
                };
                let mut shot = fired(round, 848.0);
                let mut chance = Chance::new(3);
                let mut hits = Vec::new();
                let mut steps = 0;
                while step(
                    &mut shot,
                    1.0 / hertz,
                    &rules,
                    &wall,
                    &mut chance,
                    &mut hits,
                ) {
                    steps += 1;
                    assert!(steps < 5000, "{hertz} Hz, wall at {near}: never stopped");
                }
                assert_eq!(hits.len(), 1, "{hertz} Hz, wall at {near}");
                assert_eq!(hits[0].outcome, Outcome::Stopped);
                assert!(
                    (-hits[0].point.z - near).abs() < 1e-3,
                    "{:?}",
                    hits[0].point
                );
                assert!(-shot.at.z <= near + 1e-3, "{hertz} Hz: at {}", shot.at);
                assert!((hits[0].travelled - near).abs() < 0.01);
            }
        }
    }

    /// The same shot ends in the same place at any step: where it
    /// strikes, how fast, and when.
    #[test]
    fn a_shot_is_the_same_at_any_step() {
        let rules = Rules::from_repository();
        let defs = Definitions::from_repository();
        let wall = Wall {
            near: 300.0,
            thick: 0.02,
            material: Material::SoftWood,
        };
        let mut seen: Vec<(Vec<Hit>, f32)> = Vec::new();
        for hertz in [30.0_f32, 60.0, 144.0] {
            let mut shot = fired(m855(&defs), 848.0);
            let mut chance = Chance::new(3);
            let mut hits = Vec::new();
            // Until it is half a second old.
            let steps = (0.5 * hertz).round() as usize;
            for _ in 0..steps {
                assert!(step(
                    &mut shot,
                    0.5 / steps as f32,
                    &rules,
                    &wall,
                    &mut chance,
                    &mut hits
                ));
            }
            seen.push((hits, shot.velocity.length()));
        }
        let (first, speed) = &seen[0];
        // Through the plank, a little slower for it.
        assert_eq!(first.len(), 1);
        assert!(matches!(first[0].outcome, Outcome::Through { .. }));
        assert!(first[0].speed < 848.0 * 0.75 && first[0].speed > 848.0 * 0.55);
        for (hits, left) in &seen[1..] {
            assert_eq!(hits.len(), 1);
            assert!(hits[0].point.distance(first[0].point) < 0.01);
            assert!((hits[0].speed - first[0].speed).abs() < 0.5);
            assert!((left - speed).abs() < 0.5);
        }
    }

    /// Through a plank and on into a wall behind it: both are struck,
    /// in order, the second more slowly.
    #[test]
    fn a_bullet_goes_on_through_what_it_can() {
        struct Two(Wall, Wall);
        impl Field for Two {
            fn first(
                &self,
                from: Vec3,
                way: Dir3,
                reach: f32,
                skip: Option<Entity>,
            ) -> Option<Struck> {
                let a = self.0.first(from, way, reach, skip);
                let b = self.1.first(from, way, reach, skip);
                match (a, b) {
                    (Some(a), Some(b)) => Some(if a.distance <= b.distance { a } else { b }),
                    (a, b) => a.or(b),
                }
            }
        }
        let rules = Rules::from_repository();
        let defs = Definitions::from_repository();
        let field = Two(
            Wall {
                near: 3.0,
                thick: 0.05,
                material: Material::SoftWood,
            },
            Wall {
                near: 6.0,
                thick: 0.25,
                material: Material::Brick,
            },
        );
        let mut shot = fired(m855(&defs), 848.0);
        let mut hits = Vec::new();
        let alive = step(
            &mut shot,
            1.0 / 60.0,
            &rules,
            &field,
            &mut Chance::new(1),
            &mut hits,
        );
        assert!(!alive);
        let kinds: Vec<Material> = hits.iter().map(|hit| hit.material).collect();
        assert_eq!(kinds, [Material::SoftWood, Material::Brick]);
        assert!(hits[1].speed < hits[0].speed);
        assert!(hits[1].energy < hits[0].energy && hits[1].power < hits[0].power);
        assert_eq!(hits[1].outcome, Outcome::Stopped);
    }

    /// A bullet that meets nothing is given up after five seconds or
    /// three kilometres, whichever comes first.
    #[test]
    fn a_bullet_does_not_fly_for_ever() {
        struct Nothing;
        impl Field for Nothing {
            fn first(&self, _: Vec3, _: Dir3, _: f32, _: Option<Entity>) -> Option<Struck> {
                None
            }
        }
        let rules = Rules::from_repository();
        let defs = Definitions::from_repository();
        let mut shot = fired(m855(&defs), 848.0);
        // Up at a slant, so that it has the air to fly in.
        shot.velocity = Vec3::new(0.0, 0.3, -1.0).normalize() * 848.0;
        let mut steps = 0;
        while step(
            &mut shot,
            1.0 / 60.0,
            &rules,
            &Nothing,
            &mut Chance::new(1),
            &mut Vec::new(),
        ) {
            steps += 1;
        }
        assert!(shot.age <= rules.max_seconds + 0.02 && shot.travelled <= rules.max_metres + 20.0);
        assert!(shot.age >= rules.max_seconds - 0.02 || shot.travelled >= rules.max_metres);
        assert!(steps > 100);
    }

    /// The fall of M855 from the 13.9 inch barrel, sights zeroed at
    /// 50 m: printed for the record (`cargo test drop_table -- --nocapture`).
    #[test]
    fn drop_table() {
        let rules = Rules::from_repository();
        let defs = Definitions::from_repository();
        let sky = rules.sky();
        let round = m855(&defs);
        let speed = round.listed_ms * 0.895;
        let sight = 0.066;
        let fall = |x: f32| {
            -flight::downrange(&sky, round.bc_g7, speed, x, 10.0)
                .unwrap()
                .height
        };
        // How far under the line of sight it is: the line starts the
        // sights' height over the bore and meets the bullet at 50 m.
        let low = |x: f32| fall(x) + sight - (fall(50.0) + sight) * x / 50.0;
        println!("M855, 13.9 in barrel, {speed:.0} m/s, zero 50 m, sights {sight} m over the bore");
        for at in [25.0_f32, 50.0, 100.0, 200.0, 300.0] {
            let there = flight::downrange(&sky, round.bc_g7, speed, at, 10.0).unwrap();
            println!(
                "  {at:>4.0} m: {:+.3} m   {:.0} m/s   {:.0} J   {:.3} s",
                -low(at),
                there.speed,
                terminal::energy(round.mass_kg, there.speed),
                there.seconds
            );
        }
        // Under the line on its way up to it, on it at the zero, over
        // it at 100 m, and well under it at 300 m.
        assert!(low(25.0) > 0.0 && low(50.0).abs() < 1e-4);
        assert!(low(100.0) < 0.0);
        assert!(low(300.0) > 0.15 && low(300.0) > low(200.0));
    }
}
