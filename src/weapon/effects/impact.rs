/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a bullet's strike throws and keeps (handoff W5), by the
//! surface (`physics::Material`): earth a spurt of dirt, wood splinters
//! and pale dust, brick and concrete a puff and chips, steel sparks,
//! glass fragments, flesh nothing; a ricochet a spark besides. A bullet
//! that goes into water throws a splash where it went in and nothing
//! from the bed (`world::water::Water` says where the surface is).
//!
//! The hole is kept: one of a pool of marks, the oldest giving its
//! place to a new one. Only on what does not move: a mark is laid in
//! the world, and would be left in the air by a body that drives off.

use avian3d::prelude::{ColliderOf, RigidBody};
use bevy::prelude::*;

use super::{
    BitKind, Bits, Effects, EffectsTuning, ImpactTuning, Puff, Splash, Surface,
    pool::{Dice, Facing, Frames, Particle, Pool},
    rgb,
    sheet::{Cells, dust, glow, mark},
};
use crate::{
    physics::Material,
    weapon::{Corrections, ballistics::world::BulletImpact},
    world::water::Water,
};

/// Metres a second squared.
const GRAVITY: f32 = 9.81;

/// A strike, as the effects need it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub point: Vec3,
    /// The surface's, toward where the bullet came from.
    pub normal: Vec3,
    /// The way the bullet was going.
    pub way: Vec3,
    pub energy: f32,
    pub ricochet: bool,
}

/// How much of its full size a strike of so many joules throws.
pub fn strength(tuning: &ImpactTuning, energy: f32) -> f32 {
    (energy / tuning.full_energy_j.max(1.0))
        .max(0.0)
        .sqrt()
        .clamp(tuning.least, 1.0)
}

fn puff(of: &Puff, hit: &Hit, much: f32, dice: &mut Dice, pool: &mut Pool) {
    pool.add(Particle {
        at: hit.point + hit.normal * 0.02,
        velocity: dice.cone(hit.normal, 0.3) * of.speed_ms * dice.about(0.3),
        life: of.life_s * dice.about(0.2),
        size: (of.size_m.0 * much, of.size_m.1 * much * dice.about(0.2)),
        roll: dice.roll() * std::f32::consts::TAU,
        spin: (dice.roll() - 0.5) * 1.2,
        colour: rgb(of.colour) * dice.about(0.08),
        alpha: of.alpha,
        fade_in: 0.04,
        fade: 1.5,
        frames: Frames {
            first: dust::PUFF.first + dice.pick(dust::PUFF.count),
            frames: 1,
        },
        drag: 2.5,
        wind: 0.6,
        ..default()
    });
}

fn bits(of: &Bits, hit: &Hit, much: f32, dice: &mut Dice, pool: &mut Pool) {
    let cells = match of.kind {
        BitKind::Clod => dust::CLOD,
        BitKind::Splinter => dust::SPLINTER,
        BitKind::Chip => dust::CHIP,
        BitKind::Shard => dust::SHARD,
    };
    let count = ((of.count as f32 * much).round() as u32).max(1);
    for _ in 0..count {
        let size = dice.between(of.size_m);
        pool.add(Particle {
            at: hit.point + hit.normal * 0.01,
            velocity: dice.cone(hit.normal, 0.9) * dice.between(of.speed_ms) * much.sqrt(),
            life: of.life_s * dice.about(0.3),
            size: (size, size),
            roll: dice.roll() * std::f32::consts::TAU,
            spin: (dice.roll() - 0.5) * 24.0,
            colour: rgb(of.colour) * dice.about(0.15),
            fade: 0.3,
            frames: Frames {
                first: cells.first + dice.pick(cells.count),
                frames: 1,
            },
            drag: 0.4,
            gravity: GRAVITY,
            ..default()
        });
    }
}

/// Sparks from `at`, about `way`.
pub fn sparks(
    tuning: &ImpactTuning,
    (at, way): (Vec3, Vec3),
    count: u32,
    dice: &mut Dice,
    pool: &mut Pool,
) {
    let of = &tuning.sparks;
    for _ in 0..count {
        pool.add(Particle {
            at,
            velocity: dice.cone(way, of.spread_deg.to_radians()) * dice.between(of.speed_ms),
            life: dice.between(of.life_s),
            size: (of.size_m, of.size_m * 0.5),
            long: of.long,
            facing: Facing::Flying,
            colour: rgb(of.colour) * of.brightness * dice.about(0.3),
            frames: Frames {
                first: glow::SPARK.first + dice.pick(glow::SPARK.count),
                frames: 1,
            },
            drag: 1.0,
            gravity: GRAVITY * 0.6,
            ..default()
        });
    }
}

/// Makes what a strike on `surface` throws.
pub fn strike(
    tuning: &ImpactTuning,
    surface: &Surface,
    hit: &Hit,
    dice: &mut Dice,
    (glow, dust): (&mut Pool, &mut Pool),
) {
    let much = strength(tuning, hit.energy);
    if let Some(of) = &surface.puff {
        puff(of, hit, much, dice, dust);
    }
    if let Some(of) = &surface.bits {
        bits(of, hit, much, dice, dust);
    }
    let at = hit.point + hit.normal * 0.01;
    if surface.sparks {
        let count = ((tuning.sparks.steel as f32 * much).round() as u32).max(1);
        sparks(tuning, (at, hit.normal), count, dice, glow);
    }
    if hit.ricochet {
        // Off the way it glanced.
        let off = hit.way - 2.0 * hit.way.dot(hit.normal) * hit.normal;
        sparks(
            tuning,
            (at, off.normalize_or(hit.normal)),
            tuning.sparks.ricochet,
            dice,
            glow,
        );
    }
}

/// Where a bullet that struck at `point` going `way` went into water
/// whose surface is at `surface`; nothing if it struck above it.
pub fn went_in(point: Vec3, way: Vec3, surface: f32) -> Option<Vec3> {
    if point.y >= surface {
        return None;
    }
    let back = if way.y < -1e-3 {
        (surface - point.y) / -way.y
    } else {
        0.0
    };
    // A bullet that skims is not followed back for ever.
    let back = back.min(20.0);
    Some(Vec3::new(
        point.x - way.x * back,
        surface,
        point.z - way.z * back,
    ))
}

/// The cells of the hole a surface keeps.
pub fn mark_cells(surface: Material) -> Option<Cells> {
    Some(match surface {
        Material::Soil => mark::SOIL,
        Material::SoftWood | Material::ThickWood => mark::WOOD,
        Material::Brick | Material::Concrete => mark::MASONRY,
        Material::SteelSheet | Material::ThickSteel => mark::STEEL,
        Material::Glass => mark::GLASS,
        Material::Flesh => return None,
    })
}

/// A bullet hole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub at: Vec3,
    pub normal: Vec3,
    /// Radians it is turned about the normal.
    pub roll: f32,
    /// Metres across.
    pub size: f32,
    pub cell: u8,
}

/// The holes there are: never more than the pool has, the oldest gives
/// its place to a new one.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct Marks {
    list: Vec<Mark>,
    next: usize,
    most: usize,
    /// Something was added since the mesh was last made.
    pub changed: bool,
}

impl Marks {
    pub fn new(most: usize) -> Self {
        Self {
            list: Vec::with_capacity(most),
            next: 0,
            most,
            changed: false,
        }
    }

    pub fn most(&self) -> usize {
        self.most
    }

    pub fn live(&self) -> &[Mark] {
        &self.list
    }

    pub fn add(&mut self, mark: Mark) {
        if self.most == 0 {
            return;
        }
        if self.list.len() < self.most {
            self.list.push(mark);
        } else {
            self.list[self.next] = mark;
        }
        self.next = (self.next + 1) % self.most;
        self.changed = true;
    }

    pub fn clear(&mut self) {
        if !self.list.is_empty() {
            self.list.clear();
            self.next = 0;
            self.changed = true;
        }
    }
}

/// The hole of a strike on `surface`, if it keeps one.
pub fn mark_of(surface: Material, of: &Surface, hit: &Hit, dice: &mut Dice) -> Option<Mark> {
    let cells = mark_cells(surface)?;
    let size = of.mark?;
    Some(Mark {
        at: hit.point,
        normal: hit.normal,
        roll: dice.roll() * std::f32::consts::TAU,
        size: dice.between(size),
        cell: cells.first + dice.pick(cells.count),
    })
}

/// The splash of a bullet into water: one sheet of spray and drops,
/// standing where it went in.
pub fn splash(of: &Splash, at: Vec3, much: f32, dice: &mut Dice, pool: &mut Pool) {
    pool.add(Particle {
        at,
        life: of.life_s * dice.about(0.2),
        size: (of.size_m.0 * much, of.size_m.1 * much * dice.about(0.2)),
        facing: Facing::Standing,
        colour: rgb(of.colour) * dice.about(0.05),
        alpha: of.alpha,
        fade_in: 0.04,
        fade: 1.2,
        frames: Frames {
            first: dust::SPRAY.first + dice.pick(dust::SPRAY.count),
            frames: 1,
        },
        ..default()
    });
}

/// Makes what the strikes of this frame throw, and keeps their holes.
pub(super) fn strikes(
    (tuning, corrections): (Res<EffectsTuning>, Res<Corrections>),
    water: Option<Res<Water>>,
    mut effects: ResMut<Effects>,
    mut marks: ResMut<Marks>,
    mut impacts: MessageReader<BulletImpact>,
    colliders: Query<&ColliderOf>,
    bodies: Query<&RigidBody>,
) {
    if !corrections.impacts {
        impacts.clear();
        return;
    }
    let effects = &mut *effects;
    for impact in impacts.read() {
        let hit = Hit {
            point: impact.point,
            normal: impact.normal.normalize_or(Vec3::Y),
            way: impact.way.normalize_or(Vec3::NEG_Y),
            energy: impact.energy,
            ricochet: impact.ricochet,
        };
        // Under water the bed throws nothing: the surface does.
        let wet = water
            .as_ref()
            .and_then(|water| water.at(hit.point.xz()))
            .and_then(|at| went_in(hit.point, hit.way, at.surface));
        if let Some(at) = wet {
            let much = strength(&tuning.impacts, hit.energy);
            splash(
                &tuning.impacts.water,
                at,
                much,
                &mut effects.dice,
                &mut effects.dust,
            );
            continue;
        }
        let Some(surface) = tuning.impacts.surfaces.get(&impact.surface) else {
            continue;
        };
        strike(
            &tuning.impacts,
            surface,
            &hit,
            &mut effects.dice,
            (&mut effects.glow, &mut effects.dust),
        );
        // A hole stays only on what stays where it is.
        let stays = impact.entity.is_none_or(|entity| {
            let body = colliders.get(entity).map_or(entity, |of| of.body);
            bodies
                .get(body)
                .map_or(true, |body| matches!(body, RigidBody::Static))
        });
        if stays && let Some(mark) = mark_of(impact.surface, surface, &hit, &mut effects.dice) {
            marks.add(mark);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit() -> Hit {
        Hit {
            point: Vec3::new(3.0, 0.0, -20.0),
            normal: Vec3::Y,
            way: Vec3::new(0.0, -0.2, -1.0).normalize(),
            energy: 1500.0,
            ricochet: false,
        }
    }

    fn thrown(surface: Material, hit: &Hit) -> (Pool, Pool) {
        let tuning = EffectsTuning::from_repository();
        let (mut glow, mut dust) = (Pool::new(64), Pool::new(64));
        if let Some(of) = tuning.impacts.surfaces.get(&surface) {
            strike(
                &tuning.impacts,
                of,
                hit,
                &mut Dice::new(4),
                (&mut glow, &mut dust),
            );
        }
        (glow, dust)
    }

    fn of_cells(pool: &Pool, cells: Cells) -> usize {
        pool.live()
            .iter()
            .filter(|p| (cells.first..cells.first + cells.count).contains(&p.frames.first))
            .count()
    }

    /// Each surface throws what is its own.
    #[test]
    fn each_surface_throws_its_own() {
        let hit = hit();
        let (glow, dust_pool) = thrown(Material::Soil, &hit);
        assert!(glow.live().is_empty());
        assert_eq!(of_cells(&dust_pool, dust::CLOD), 6);
        assert_eq!(of_cells(&dust_pool, dust::PUFF), 1);
        for wood in [Material::SoftWood, Material::ThickWood] {
            let (glow, dust_pool) = thrown(wood, &hit);
            assert!(glow.live().is_empty());
            assert!(of_cells(&dust_pool, dust::SPLINTER) >= 4);
            assert_eq!(of_cells(&dust_pool, dust::PUFF), 1);
        }
        for masonry in [Material::Brick, Material::Concrete] {
            let (glow, dust_pool) = thrown(masonry, &hit);
            assert!(glow.live().is_empty());
            assert_eq!(of_cells(&dust_pool, dust::CHIP), 5);
            assert_eq!(of_cells(&dust_pool, dust::PUFF), 1);
        }
        for steel in [Material::SteelSheet, Material::ThickSteel] {
            let (glow, dust_pool) = thrown(steel, &hit);
            assert_eq!(of_cells(&glow, glow::SPARK), 6);
            assert!(dust_pool.live().is_empty());
            for spark in glow.live() {
                assert!(spark.colour.x > 1.0 && spark.facing == Facing::Flying);
                assert!(spark.velocity.y > 0.0, "sparks leave the surface");
            }
        }
        let (glow, dust_pool) = thrown(Material::Glass, &hit);
        assert!(glow.live().is_empty());
        assert_eq!(of_cells(&dust_pool, dust::SHARD), 8);
        let (glow, dust_pool) = thrown(Material::Flesh, &hit);
        assert!(glow.live().is_empty() && dust_pool.live().is_empty());
        // A ricochet has a spark besides, off the way it glanced.
        let glance = Hit {
            ricochet: true,
            ..hit
        };
        let (glow, _) = thrown(Material::Soil, &glance);
        assert_eq!(glow.live().len(), 3);
        // A weak strike throws less, but something.
        let weak = Hit {
            energy: 100.0,
            ..hit
        };
        let (_, dust_pool) = thrown(Material::Soil, &weak);
        let clods = of_cells(&dust_pool, dust::CLOD);
        assert!((1..6).contains(&clods), "{clods}");
        // Everything that is thrown leaves the surface and falls back.
        let (_, mut dust_pool) = thrown(Material::Concrete, &hit);
        for bit in dust_pool.live() {
            assert!(bit.velocity.y > 0.0);
        }
        for _ in 0..120 {
            dust_pool.step(1.0 / 60.0, Vec3::ZERO);
        }
        assert!(dust_pool.live().is_empty());
    }

    /// The pool of holes holds 128; the 129th takes the place of the
    /// first. Flesh keeps none.
    #[test]
    fn the_oldest_hole_is_reused() {
        let tuning = EffectsTuning::from_repository();
        let mut marks = Marks::new(tuning.limits.marks);
        let mut dice = Dice::new(2);
        let soil = &tuning.impacts.surfaces[&Material::Soil];
        for index in 0..130 {
            let hit = Hit {
                point: Vec3::new(index as f32, 0.0, 0.0),
                ..hit()
            };
            let mark = mark_of(Material::Soil, soil, &hit, &mut dice).unwrap();
            assert!((0.11..=0.13).contains(&mark.size));
            assert!((mark::SOIL.first..mark::SOIL.first + mark::SOIL.count).contains(&mark.cell));
            marks.add(mark);
        }
        assert_eq!(marks.live().len(), 128);
        assert_eq!(marks.live()[0].at.x, 128.0);
        assert_eq!(marks.live()[1].at.x, 129.0);
        assert_eq!(marks.live()[2].at.x, 2.0);
        assert!(marks.changed);
        assert_eq!(mark_cells(Material::Flesh), None);
        for material in Material::ALL {
            assert_eq!(
                mark_cells(material).is_some(),
                material != Material::Flesh,
                "{material:?}"
            );
        }
    }

    /// A bullet that struck the bed went in where its way crosses the
    /// surface; one that struck above the water did not go in.
    #[test]
    fn a_bullet_into_water_went_in_at_the_surface() {
        let way = Vec3::new(0.0, -1.0, -1.0).normalize();
        let bed = Vec3::new(0.0, -0.5, -10.0);
        let at = went_in(bed, way, 0.0).unwrap();
        assert!((at - Vec3::new(0.0, 0.0, -9.5)).length() < 1e-4, "{at}");
        assert_eq!(went_in(Vec3::new(0.0, 0.2, 0.0), way, 0.0), None);
        let up = went_in(bed, Vec3::Y, 0.0).unwrap();
        assert_eq!(up, Vec3::new(0.0, 0.0, -10.0));

        // There it throws one sheet of spray, standing on the water,
        // that does not move and is gone within a second; a weak strike
        // throws a smaller one.
        let tuning = EffectsTuning::from_repository();
        let mut pool = Pool::new(8);
        splash(&tuning.impacts.water, at, 1.0, &mut Dice::new(3), &mut pool);
        splash(&tuning.impacts.water, at, 0.4, &mut Dice::new(3), &mut pool);
        assert_eq!(pool.live().len(), 2);
        assert_eq!(of_cells(&pool, dust::SPRAY), 2);
        let (full, weak) = (pool.live()[0], pool.live()[1]);
        assert_eq!((full.at, full.facing), (at, Facing::Standing));
        assert_eq!(full.velocity, Vec3::ZERO);
        assert!(weak.size.1 < full.size.1 * 0.5);
        for _ in 0..60 {
            pool.step(1.0 / 60.0, Vec3::X);
        }
        assert!(pool.live().is_empty());
    }
}
