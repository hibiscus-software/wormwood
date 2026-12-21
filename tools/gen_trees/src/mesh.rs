/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Turns a skeleton into triangles: bark tubes and leaf blades, each vertex
//! carrying what the wind shader needs.
//!
//! Vertex attributes beyond the usual ones:
//! - `wind`: height on the tree (0 to 1), distance along the limb from its
//!   pivot over the limb's length, flutter weight, limb phase.
//! - `pivot`: where the limb leaves the trunk (xyz) and its stiffness.
//! - `leaf`: the blade's base (xyz) and its rank; rank is -1 on wood.

use glam::{Vec2, Vec3};

use crate::{
    canopy::Canopy,
    growth::{Branch, Skeleton, perpendicular},
    species::Species,
};

/// The blade's straight edges stand this far outside the outline profile,
/// to cover the curve and the teeth in the alpha.
pub const LEAF_MARGIN: f32 = 1.15;
/// A leaf fills its atlas cell less this border on every side, so mips do
/// not bleed between cells. `tools/compress_textures` (`leaves`) uses the
/// same number.
pub const CELL_INSET: f32 = 0.04;

fn to_byte(x: f32) -> u8 {
    (x.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[derive(Default)]
pub struct MeshData {
    pub positions: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub tangents: Vec<[f32; 4]>,
    pub uvs: Vec<Vec2>,
    pub wind: Vec<[f32; 4]>,
    pub pivot: Vec<[f32; 4]>,
    pub leaf: Vec<[f32; 4]>,
    /// R: the share of the sky's light that gets here through the crown
    /// (see `canopy`). G: a random number per leaf card (0.5 on wood), for
    /// telling the cards apart in colour. B, A: unused, 255.
    pub colors: Vec<[u8; 4]>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        position: Vec3,
        normal: Vec3,
        tangent: Vec3,
        uv: Vec2,
        wind: [f32; 4],
        pivot: [f32; 4],
        leaf: [f32; 4],
        color: [u8; 4],
    ) -> u32 {
        self.positions.push(position);
        self.normals.push(normal);
        self.tangents.push([tangent.x, tangent.y, tangent.z, 1.0]);
        self.uvs.push(uv);
        self.wind.push(wind);
        self.pivot.push(pivot);
        self.leaf.push(leaf);
        self.colors.push(color);
        (self.positions.len() - 1) as u32
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum LeafDetail {
    /// Midrib and both edges at the base, the widest point and the tip:
    /// eight triangles, folded along the midrib.
    Folded,
    /// One flat quad.
    Quad,
}

#[derive(Clone, Copy)]
pub struct Lod {
    /// Sides of a tube by branch order; 0 leaves the order out.
    pub sides: [u32; 4],
    /// Keep every n-th ring of a branch.
    pub ring_stride: usize,
    pub leaf_detail: LeafDetail,
    /// Share of the leaves kept (lowest ranks).
    pub leaf_keep: f32,
}

impl Lod {
    pub const NEAR: Lod = Lod {
        sides: [16, 8, 5, 3],
        ring_stride: 1,
        leaf_detail: LeafDetail::Folded,
        leaf_keep: 1.0,
    };
    pub const MID: Lod = Lod {
        sides: [8, 5, 3, 0],
        ring_stride: 2,
        leaf_detail: LeafDetail::Quad,
        leaf_keep: 0.35,
    };

    /// Leaves grow as they thin so the crown keeps its cover.
    fn leaf_scale(&self) -> f32 {
        (1.0 / self.leaf_keep).sqrt().min(2.0)
    }
}

/// Where a branch's limb leaves the trunk, the limb's length and stiffness.
fn limb(skeleton: &Skeleton, index: usize) -> (Vec3, f32, f32, f32) {
    let branch = &skeleton.branches[index];
    let primary = if branch.order == 0 {
        branch
    } else {
        &skeleton.branches[branch.primary]
    };
    (
        primary.points[0],
        primary.length.max(1e-3),
        primary.stiffness,
        primary.phase,
    )
}

fn wind_of(
    skeleton: &Skeleton,
    index: usize,
    position: Vec3,
    flutter: f32,
) -> ([f32; 4], [f32; 4]) {
    let (pivot, length, stiffness, phase) = limb(skeleton, index);
    let order = skeleton.branches[index].order;
    let along = if order == 0 {
        0.0
    } else {
        (position.distance(pivot) / length).min(2.0)
    };
    let height = (position.y / skeleton.height.max(1e-3)).clamp(0.0, 1.0);
    (
        [height, along, flutter, phase],
        [pivot.x, pivot.y, pivot.z, stiffness],
    )
}

/// Bark tubes. `tile` is the real width and height of one repeat of the
/// bark texture, metres.
pub fn build_wood(skeleton: &Skeleton, canopy: &Canopy, tile: (f32, f32), lod: &Lod) -> MeshData {
    let mut mesh = MeshData::default();
    for (index, branch) in skeleton.branches.iter().enumerate() {
        let sides = lod.sides[branch.order.min(3)];
        if sides >= 3 {
            tube(
                skeleton,
                index,
                branch,
                canopy,
                sides,
                tile,
                lod.ring_stride,
                &mut mesh,
            );
        }
    }
    mesh
}

#[allow(clippy::too_many_arguments)]
fn tube(
    skeleton: &Skeleton,
    index: usize,
    branch: &Branch,
    canopy: &Canopy,
    sides: u32,
    tile: (f32, f32),
    stride: usize,
    mesh: &mut MeshData,
) {
    let last = branch.points.len() - 1;
    let mut rings: Vec<usize> = (0..last).step_by(stride.max(1)).collect();
    rings.push(last);

    // Whole repeats around the base, so the seam matches; the same scale
    // along the branch keeps the bark's proportions.
    let girth = std::f32::consts::TAU * branch.radii[0];
    let repeats = (girth / tile.0).round().max(1.0);
    let v_scale = repeats / girth * tile.0 / tile.1;

    let step = branch.length / last as f32;
    let mut side = perpendicular(branch.tangent_at(0.0));
    let first = mesh.positions.len() as u32;
    for &ring in &rings {
        let s = ring as f32 / last as f32;
        let centre = branch.points[ring];
        let tangent = if ring == last {
            (branch.points[last] - branch.points[last - 1]).normalize_or(Vec3::Y)
        } else {
            branch.tangent_at(s)
        };
        // Carry the frame along without twisting it.
        side = (side - tangent * side.dot(tangent)).normalize_or(perpendicular(tangent));
        let other = tangent.cross(side);
        let radius = branch.radii[ring];
        let sky = to_byte(canopy.sky(centre));
        let flutter = match branch.order {
            0 | 1 => 0.0,
            2 => 0.15 * s,
            _ => 0.4 * s,
        };
        for k in 0..=sides {
            let angle = std::f32::consts::TAU * k as f32 / sides as f32;
            let radial = side * angle.cos() + other * angle.sin();
            let around = other * angle.cos() - side * angle.sin();
            let position = centre + radial * radius;
            let uv = Vec2::new(
                repeats * k as f32 / sides as f32,
                ring as f32 * step * v_scale,
            );
            let (wind, pivot) = wind_of(skeleton, index, position, flutter);
            mesh.push(
                position,
                radial,
                around,
                uv,
                wind,
                pivot,
                [position.x, position.y, position.z, -1.0],
                [sky, 128, 255, 255],
            );
        }
    }
    let row = sides + 1;
    for i in 0..rings.len() as u32 - 1 {
        for k in 0..sides {
            let a = first + i * row + k;
            let b = a + 1;
            let c = a + row;
            let d = c + 1;
            mesh.indices.extend_from_slice(&[a, b, c, b, d, c]);
        }
    }
}

/// Leaf blades. UVs address the leaf atlas: across the blade in u, base at
/// the bottom of the cell (v = 1) and tip at the top.
pub fn build_leaves(
    skeleton: &Skeleton,
    canopy: &Canopy,
    species: &Species,
    lod: &Lod,
) -> MeshData {
    let l = &species.leaves;
    let mut mesh = MeshData::default();
    let (columns, rows) = (l.atlas.0 as f32, l.atlas.1 as f32);

    // The widest station, and a margin so the straight-edged blade covers
    // the curved outline in the alpha.
    let (widest_t, widest) = (1..20)
        .map(|i| i as f32 / 20.0)
        .map(|t| (t, l.card_half_width(t)))
        .fold((0.5, 0.0f32), |best, x| if x.1 > best.1 { x } else { best });
    let margin = LEAF_MARGIN;
    let inner = 1.0 - 2.0 * CELL_INSET;
    let fold = l.fold.to_radians();

    for leaf in &skeleton.leaves {
        if leaf.rank > lod.leaf_keep {
            continue;
        }
        let length = leaf.length * lod.leaf_scale();
        let along = leaf.along;
        let normal = leaf.normal;
        let side = normal.cross(along).normalize_or(perpendicular(along));
        let cell = Vec2::new(
            (leaf.cell % l.atlas.0) as f32,
            (leaf.cell / l.atlas.0) as f32,
        );
        let uv = |x: f32, t: f32| {
            Vec2::new(
                (cell.x + 0.5 + inner * x / l.span) / columns,
                (cell.y + 1.0 - CELL_INSET - inner * t) / rows,
            )
        };
        let leaf_attribute = [leaf.base.x, leaf.base.y, leaf.base.z, leaf.rank];
        let color = [
            to_byte(canopy.sky(leaf.base + along * (0.5 * length))),
            to_byte((leaf.rank * 251.0).fract()),
            255,
            255,
        ];
        let vertex = |mesh: &mut MeshData, position: Vec3, n: Vec3, x: f32, t: f32| {
            let flutter = l.flutter * (0.5 + 0.5 * t);
            let (wind, pivot) = wind_of(skeleton, leaf.branch, position, flutter);
            mesh.push(
                position,
                n,
                side,
                uv(x, t),
                wind,
                pivot,
                leaf_attribute,
                color,
            )
        };

        match lod.leaf_detail {
            LeafDetail::Quad => {
                let w = widest * margin;
                let half = side * w * length;
                let tip = leaf.base + along * length;
                let a = vertex(&mut mesh, leaf.base - half, normal, -w, 0.0);
                let b = vertex(&mut mesh, leaf.base + half, normal, w, 0.0);
                let c = vertex(&mut mesh, tip - half, normal, -w, 1.0);
                let d = vertex(&mut mesh, tip + half, normal, w, 1.0);
                mesh.indices.extend_from_slice(&[a, c, b, b, c, d]);
            }
            LeafDetail::Folded => {
                let stations = [
                    (0.0, l.card_half_width(0.0).max(0.02)),
                    (widest_t, widest),
                    (1.0, l.card_half_width(1.0).max(0.02)),
                ];
                let left_normal = (normal * fold.cos() + side * fold.sin()).normalize();
                let right_normal = (normal * fold.cos() - side * fold.sin()).normalize();
                let mut previous: Option<[u32; 3]> = None;
                for (t, half_width) in stations {
                    let w = half_width * margin;
                    // The blade curls a little towards its underside.
                    let centre =
                        leaf.base + along * (length * t) - normal * (0.06 * length * t * t);
                    let reach = w * length;
                    let lift = normal * (reach * fold.sin());
                    let across = side * (reach * fold.cos());
                    let left = vertex(&mut mesh, centre - across + lift, left_normal, -w, t);
                    let mid = vertex(&mut mesh, centre, normal, 0.0, t);
                    let right = vertex(&mut mesh, centre + across + lift, right_normal, w, t);
                    if let Some([l0, m0, r0]) = previous {
                        mesh.indices.extend_from_slice(&[
                            l0, left, m0, m0, left, mid, m0, mid, r0, r0, mid, right,
                        ]);
                    }
                    previous = Some([left, mid, right]);
                }
            }
        }
    }
    mesh
}
