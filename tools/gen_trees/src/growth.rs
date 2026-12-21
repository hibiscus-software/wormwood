/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Grows the skeleton of one plant: trunk, branch orders and leaves.
//!
//! Recursive parametric branching in the manner of Weber and Penn (1995):
//! every branch order has its own count, angles, length and bending, and the
//! first order's lengths follow the crown shape.

use glam::Vec3;

use crate::{
    rng::Rng,
    species::{Age, Level, Species},
};

/// Segments per branch by order (trunk, limb, branch, twig).
const SEGMENTS: [usize; 4] = [0, 10, 7, 4];
/// Twigs and stalks are never thinner than this.
const MIN_RADIUS: f32 = 0.0015;

pub struct Branch {
    /// Read by the soundness tests only.
    #[cfg_attr(not(test), expect(dead_code))]
    pub parent: Option<usize>,
    /// 0 for a trunk, 1 for a limb on it, and so on.
    pub order: usize,
    /// The order-1 ancestor (itself for a limb or a trunk): what the branch
    /// swings about in wind.
    pub primary: usize,
    /// Evenly spaced along the branch.
    pub points: Vec<Vec3>,
    pub radii: Vec<f32>,
    pub length: f32,
    /// Wind phase, 0 to 1, shared by everything on one limb.
    pub phase: f32,
    pub stiffness: f32,
}

impl Branch {
    fn locate(&self, s: f32) -> (usize, f32) {
        let last = self.points.len() - 1;
        let x = s.clamp(0.0, 1.0) * last as f32;
        let i = (x as usize).min(last - 1);
        (i, x - i as f32)
    }

    pub fn point_at(&self, s: f32) -> Vec3 {
        let (i, k) = self.locate(s);
        self.points[i].lerp(self.points[i + 1], k)
    }

    pub fn radius_at(&self, s: f32) -> f32 {
        let (i, k) = self.locate(s);
        self.radii[i] + (self.radii[i + 1] - self.radii[i]) * k
    }

    pub fn tangent_at(&self, s: f32) -> Vec3 {
        let (i, _) = self.locate(s);
        (self.points[i + 1] - self.points[i]).normalize_or(Vec3::Y)
    }
}

pub struct Leaf {
    /// Where the blade starts (the end of its stalk).
    pub base: Vec3,
    /// Unit vector along the midrib.
    pub along: Vec3,
    /// Unit normal of the upper face.
    pub normal: Vec3,
    pub length: f32,
    /// Atlas cell.
    pub cell: u32,
    /// 0 to 1, a random order: keeping ranks below `d` thins the crown
    /// evenly to the share `d`.
    pub rank: f32,
    pub branch: usize,
}

pub struct Skeleton {
    pub branches: Vec<Branch>,
    pub leaves: Vec<Leaf>,
    pub height: f32,
    /// Trunk radius at breast height.
    pub radius: f32,
}

/// Any unit vector square to `v`.
pub fn perpendicular(v: Vec3) -> Vec3 {
    let other = if v.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    v.cross(other).normalize()
}

fn random_direction(rng: &mut Rng) -> Vec3 {
    loop {
        let v = Vec3::new(rng.signed(), rng.signed(), rng.signed());
        let len = v.length_squared();
        if len > 1e-4 && len <= 1.0 {
            return v / len.sqrt();
        }
    }
}

/// `axis` tilted by `angle` (radians) towards the direction at `azimuth`
/// around it.
fn tilt(axis: Vec3, angle: f32, azimuth: f32) -> Vec3 {
    let u = perpendicular(axis);
    let v = axis.cross(u);
    let out = u * azimuth.cos() + v * azimuth.sin();
    (axis * angle.cos() + out * angle.sin()).normalize()
}

pub fn grow(species: &Species, age: &Age, seed: u64) -> Skeleton {
    let mut rng = Rng::new(seed, 0x77_6f_72_6d);
    let mut skeleton = Skeleton {
        branches: Vec::new(),
        leaves: Vec::new(),
        height: 0.0,
        radius: age.radius,
    };

    let first_azimuth = rng.range(0.0, std::f32::consts::TAU);
    for stem in 0..species.stems {
        let mut stem_rng = rng.fork();
        let (lean, height, radius) = if stem == 0 {
            (species.trunk.lean * stem_rng.unit(), age.height, age.radius)
        } else {
            (
                stem_rng.vary(species.stem_spread, 0.4),
                age.height * stem_rng.range(0.65, 1.0),
                age.radius * stem_rng.range(0.6, 1.0),
            )
        };
        let azimuth = first_azimuth
            + std::f32::consts::TAU * stem as f32 / species.stems as f32
            + 0.4 * stem_rng.signed();
        let trunk = grow_trunk(
            species,
            height,
            radius,
            lean.to_radians(),
            azimuth,
            &mut stem_rng,
        );
        let index = skeleton.branches.len();
        skeleton.branches.push(trunk);
        grow_children(species, age, index, &mut skeleton, &mut stem_rng);
    }

    skeleton.height = skeleton
        .branches
        .iter()
        .flat_map(|b| b.points.iter())
        .fold(0.0f32, |h, p| h.max(p.y));
    grow_leaves(species, age, &mut skeleton, &mut rng);
    skeleton
}

fn grow_trunk(
    species: &Species,
    height: f32,
    radius: f32,
    lean: f32,
    azimuth: f32,
    rng: &mut Rng,
) -> Branch {
    let t = &species.trunk;
    let segments = ((height / 0.5) as usize).clamp(8, 48);
    let step = height / segments as f32;
    // A multi-stemmed plant's stems start apart, around the stool.
    let offset = if species.stems > 1 {
        Vec3::new(azimuth.cos(), 0.0, azimuth.sin()) * radius * 2.5
    } else {
        Vec3::ZERO
    };
    let mut direction = tilt(Vec3::Y, lean, azimuth);
    let mut point = offset;
    let mut points = vec![point];
    for _ in 0..segments {
        let wander = random_direction(rng) * t.wobble * step;
        // Trunks straighten towards the light as they grow.
        let straighten = Vec3::Y * 0.04 * step;
        direction = (direction + wander + straighten).normalize();
        point += direction * step;
        points.push(point);
    }
    let flare_height = 4.0 * radius + 0.15;
    let radii = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let s = i as f32 / segments as f32;
            let shaft = t.tip + (1.0 - t.tip) * (1.0 - s.powf(t.taper));
            let flare = 1.0 + t.flare * (-(p.y - offset.y).max(0.0) / flare_height).exp();
            (radius * shaft * flare).max(MIN_RADIUS)
        })
        .collect();
    Branch {
        parent: None,
        order: 0,
        primary: usize::MAX,
        points,
        radii,
        length: height,
        phase: rng.unit(),
        stiffness: 1.0,
    }
}

fn grow_children(
    species: &Species,
    age: &Age,
    parent: usize,
    skeleton: &mut Skeleton,
    rng: &mut Rng,
) {
    let order = skeleton.branches[parent].order;
    if order >= age.depth {
        return;
    }
    let level = &species.levels[order];
    let parent_length = skeleton.branches[parent].length;
    let start = if order == 0 { age.bare } else { level.start };
    let count = level.per_metre * age.density * parent_length * (1.0 - start);
    let groups = (count / level.whorl as f32).round().max(1.0) as usize;
    let mut azimuth = rng.range(0.0, std::f32::consts::TAU);

    for group in 0..groups {
        let s = start + (1.0 - start) * (group as f32 + 0.5 + 0.35 * rng.signed()) / groups as f32;
        let s = s.clamp(start, 0.97);
        let crown = (s - start) / (1.0 - start);
        azimuth += level.turn.to_radians() + 0.25 * rng.signed();
        for member in 0..level.whorl {
            let around = azimuth + std::f32::consts::TAU * member as f32 / level.whorl as f32;
            let child = grow_branch(age, level, parent, s, crown, around, skeleton, rng);
            let index = skeleton.branches.len();
            skeleton.branches.push(child);
            grow_children(species, age, index, skeleton, rng);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn grow_branch(
    age: &Age,
    level: &Level,
    parent: usize,
    s: f32,
    crown: f32,
    azimuth: f32,
    skeleton: &Skeleton,
    rng: &mut Rng,
) -> Branch {
    let p = &skeleton.branches[parent];
    let order = p.order + 1;
    let full = if order == 1 {
        age.height * level.length
    } else {
        p.length * level.length
    };
    let shape = if order == 1 {
        level.crown.length_at(crown)
    } else {
        1.0 - 0.6 * crown
    };
    let length = (rng.vary(full * shape, level.length_spread)).max(0.04);
    let parent_radius = p.radius_at(s);
    let radius = (level.radius * parent_radius * (0.55 + 0.45 * (length / full).min(1.0)))
        .min(parent_radius * 0.95)
        .max(MIN_RADIUS);

    let angle =
        level.angle.0 + (level.angle.1 - level.angle.0) * crown + level.angle_spread * rng.signed();
    let mut direction = tilt(p.tangent_at(s), angle.to_radians(), azimuth);

    let segments = SEGMENTS[order.min(3)];
    let step = length / segments as f32;
    let mut point = p.point_at(s);
    let mut points = vec![point];
    let mut radii = vec![radius];
    for i in 0..segments {
        let along = (i as f32 + 1.0) / segments as f32;
        let bend = Vec3::Y * (level.rise - 2.0 * level.droop * along * along) * step;
        let wander = random_direction(rng) * level.wobble * step;
        direction = (direction + bend + wander).normalize();
        // Keep clear of the ground.
        if point.y + direction.y * step < 0.25 && direction.y < 0.0 {
            direction.y = direction.y.abs() * 0.3;
            direction = direction.normalize();
        }
        point += direction * step;
        points.push(point);
        radii.push((radius * (0.1 + 0.9 * (1.0 - along).powf(0.8))).max(MIN_RADIUS * 0.6));
    }

    let (primary, phase) = if order == 1 {
        (skeleton.branches.len(), rng.unit())
    } else {
        (p.primary, skeleton.branches[p.primary].phase)
    };
    Branch {
        parent: Some(parent),
        order,
        primary,
        points,
        radii,
        length,
        phase,
        stiffness: level.stiffness,
    }
}

fn grow_leaves(species: &Species, age: &Age, skeleton: &mut Skeleton, rng: &mut Rng) {
    let l = &species.leaves;
    let cells = l.atlas.0 * l.atlas.1;
    let first_order = (age.depth + 1).saturating_sub(l.on_levels);
    let mut leaves = Vec::new();

    for (index, branch) in skeleton.branches.iter().enumerate() {
        if branch.order < first_order {
            continue;
        }
        // The outermost order is leafy along its length; the orders below
        // it only towards their tips, where the shoots of the year are.
        let outermost = branch.order == age.depth;
        let from = if outermost { 0.08 } else { 0.6 };
        let count = (l.per_metre * branch.length * (1.0 - from)).round() as usize;
        let mut azimuth = rng.range(0.0, std::f32::consts::TAU);
        for i in 0..count {
            let s = from + (1.0 - from) * (i as f32 + rng.unit()) / count as f32;
            azimuth += l.turn.to_radians() + 0.3 * rng.signed();
            let tangent = branch.tangent_at(s);
            let angle = (l.angle + 12.0 * rng.signed()).to_radians();
            let out = tilt(tangent, angle, azimuth);
            let along = (out * (1.0 - l.hang) + Vec3::NEG_Y * l.hang).normalize_or(out);
            // The upper face turns to the sky, loosely.
            let sky = Vec3::Y + random_direction(rng) * 0.6;
            let normal = (sky - along * sky.dot(along)).normalize_or(perpendicular(along));
            let length = rng.vary(l.length, l.length_spread);
            leaves.push(Leaf {
                base: branch.point_at(s) + along * (l.stalk * length),
                along,
                normal,
                length,
                cell: rng.next_u32() % cells,
                rank: 0.0,
                branch: index,
            });
        }
    }

    // Ranks: a random permutation, so every prefix is an even thinning.
    let count = leaves.len();
    let mut order: Vec<usize> = (0..count).collect();
    for i in (1..count).rev() {
        let j = (rng.next_u32() as usize) % (i + 1);
        order.swap(i, j);
    }
    for (place, &leaf) in order.iter().enumerate() {
        leaves[leaf].rank = (place as f32 + 0.5) / count as f32;
    }
    skeleton.leaves = leaves;
}
