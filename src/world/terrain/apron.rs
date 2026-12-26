/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What lies round a map made from data until the 10 km map exists: a
//! plain apron of ground, so the horizon is not a void, and an invisible
//! wall just inside the edge, so the player stays on the map.
//!
//! The apron carries the heights of the map's edge straight outward: a
//! ridge that meets the edge runs on as a ridge, the river's bed as a
//! trough. It is drawn with the ground material, which shades everything
//! off the ground map as meadow (`ground.wesl`). Nothing grows on it and
//! nothing collides with it.
//!
//! Where the map has far land (`world::map::far`) the apron is what
//! joins the map to it: each line that leaves the edge slopes to the far
//! land's height at the apron's outer edge, where the far terrain's rings
//! begin (`far`), and a skirt hangs from that edge for where a coarse
//! ring lies below it.

use avian3d::prelude::*;
use bevy::{light::NotShadowCaster, prelude::*};

use super::{
    heightmap::Heightmap,
    mesh::{SKIRT_DEPTH, ground_mesh, ground_uv},
};
use crate::{physics::GameLayer, world::map::FarLand};

/// How far the apron reaches beyond the map's edge, metres.
pub const APRON_WIDTH: f32 = 1000.0;
/// How far inside the map's edge the wall stands, metres.
pub const WALL_INSET: f32 = 5.0;
/// The wall's thickness and height, metres: nothing drives through it or
/// jumps over it.
const WALL_THICKNESS: f32 = 2.0;
const WALL_HEIGHT: f32 = 600.0;
/// How far the skirt hangs from the apron's outer edge, metres: more than
/// a ring of 1 km cells strays from the far land's own heights.
const OUTER_SKIRT: f32 = 40.0;
/// Cells a side of a corner of the apron that meets far land.
const CORNER_CELLS: usize = 32;

/// The apron round the map.
#[derive(Component, Debug)]
pub struct TerrainApron;

/// One of the four walls just inside the map's edge.
#[derive(Component, Debug)]
pub struct EdgeWall;

/// A triangle list being put together, in world space.
#[derive(Default)]
struct Builder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Builder {
    fn vertex(&mut self, position: Vec3, normal: Vec3) -> u32 {
        self.positions.push(position.to_array());
        self.normals.push(normal.to_array());
        self.uvs.push(ground_uv(position.x, position.z));
        (self.positions.len() - 1) as u32
    }

    /// A triangle wound so that it faces `towards`.
    fn triangle(&mut self, [a, b, c]: [u32; 3], towards: Vec3) {
        let at = |i: u32| Vec3::from(self.positions[i as usize]);
        let normal = (at(b) - at(a)).cross(at(c) - at(a));
        if normal.dot(towards) >= 0.0 {
            self.indices.extend([a, b, c]);
        } else {
            self.indices.extend([a, c, b]);
        }
    }

    fn quad(&mut self, [a, b, c, d]: [u32; 4], towards: Vec3) {
        self.triangle([a, b, c], towards);
        self.triangle([b, d, c], towards);
    }
}

/// An edge of the map: its samples in order, and the way out of the map.
type Edge<'a> = (&'a dyn Fn(usize) -> (usize, usize), Vec3);

/// The apron's mesh, in world space: four strips, one from each edge of
/// the map, each sample of the edge carried `APRON_WIDTH` outward at its
/// own height, and four level squares in the corners. A skirt hangs from
/// the inner edge, facing the map, for where a coarse terrain chunk lies
/// below the apron.
///
/// With far land, the outer end of every line stands at the far land's
/// height there, the corners are grids that do the same along their outer
/// edges, and a skirt hangs from the outer edge, facing out.
pub fn apron_mesh(heightmap: &Heightmap, far: Option<&FarLand>) -> Mesh {
    let last = heightmap.side() - 1;
    let mut builder = Builder::default();
    let edges: [Edge; 4] = [
        (&|i| (i, 0), Vec3::NEG_Z),
        (&|i| (last, i), Vec3::X),
        (&|i| (i, last), Vec3::Z),
        (&|i| (0, i), Vec3::NEG_X),
    ];
    for (sample, out) in edges {
        let along = out.cross(Vec3::Y).abs();
        let mut previous: Option<[u32; 4]> = None;
        for i in 0..=last {
            let (col, row) = sample(i);
            let at = heightmap.sample_position(col, row);
            // The apron is level along `out`: only the slope along the
            // edge tilts its normal.
            let (before, after) = (sample(i.saturating_sub(1)), sample((i + 1).min(last)));
            let rise = heightmap.sample(after.0, after.1) - heightmap.sample(before.0, before.1);
            let run = (after.0 + after.1 - before.0 - before.1) as f32 * heightmap.spacing();
            let mut end = at + out * APRON_WIDTH;
            if let Some(far) = far {
                end.y = far.height_at(end.xz());
            }
            let normal =
                (Vec3::Y - along * (rise / run) - out * ((end.y - at.y) / APRON_WIDTH)).normalize();
            let column = [
                builder.vertex(at, normal),
                builder.vertex(end, normal),
                builder.vertex(at - Vec3::Y * SKIRT_DEPTH, normal),
                builder.vertex(end - Vec3::Y * OUTER_SKIRT, normal),
            ];
            if let Some(previous) = previous {
                builder.quad([previous[0], column[0], previous[1], column[1]], Vec3::Y);
                builder.quad([previous[0], column[0], previous[2], column[2]], -out);
                if far.is_some() {
                    builder.quad([previous[1], column[1], previous[3], column[3]], out);
                }
            }
            previous = Some(column);
        }
    }
    if let Some(far) = far {
        corners(&mut builder, heightmap, far);
        return ground_mesh(
            builder.positions,
            builder.normals,
            builder.uvs,
            builder.indices,
        );
    }
    // The corners: level, at the height of the map's corner.
    for (col, row) in [(0, 0), (last, 0), (last, last), (0, last)] {
        let at = heightmap.sample_position(col, row);
        let centre = heightmap.centre();
        let out = Vec3::new(
            (at.x - centre.x).signum() * APRON_WIDTH,
            0.0,
            (at.z - centre.y).signum() * APRON_WIDTH,
        );
        let corner = [
            builder.vertex(at, Vec3::Y),
            builder.vertex(at + out.with_z(0.0), Vec3::Y),
            builder.vertex(at + out.with_x(0.0), Vec3::Y),
            builder.vertex(at + out, Vec3::Y),
        ];
        builder.quad(corner, Vec3::Y);
    }
    ground_mesh(
        builder.positions,
        builder.normals,
        builder.uvs,
        builder.indices,
    )
}

/// The corners of an apron that meets far land: a grid each. A place in
/// a corner lies on a line from the map's corner to the corner's outer
/// edge, and stands as far up from the map's corner towards the far
/// land's height at the end of that line as it is along it. Along the two
/// sides it shares with the strips that is the strips' own slope, and on
/// the outer edge it is the far land.
fn corners(builder: &mut Builder, heightmap: &Heightmap, far: &FarLand) {
    let last = heightmap.side() - 1;
    let n = CORNER_CELLS;
    for (col, row) in [(0, 0), (last, 0), (last, last), (0, last)] {
        let corner = heightmap.sample_position(col, row);
        let centre = heightmap.centre();
        let out = Vec2::new(
            (corner.x - centre.x).signum(),
            (corner.z - centre.y).signum(),
        ) * APRON_WIDTH;
        let place = |i: usize, j: usize| {
            let share = Vec2::new(i as f32, j as f32) / n as f32;
            let along = share.max_element();
            let xz = corner.xz() + out * share;
            if along == 0.0 {
                return corner;
            }
            let end = corner.xz() + out * (share / along);
            let y = corner.y + (far.height_at(end) - corner.y) * along;
            Vec3::new(xz.x, y, xz.y)
        };
        let step = out.abs() / n as f32;
        let mut grid = Vec::with_capacity((n + 1) * (n + 1));
        for j in 0..=n {
            for i in 0..=n {
                let at = place(i, j);
                // The slope from the places either side, in the grid.
                let (i0, i1) = (i.saturating_sub(1), (i + 1).min(n));
                let (j0, j1) = (j.saturating_sub(1), (j + 1).min(n));
                let slope = Vec2::new(
                    (place(i1, j).y - place(i0, j).y) / ((i1 - i0) as f32 * step.x),
                    (place(i, j1).y - place(i, j0).y) / ((j1 - j0) as f32 * step.y),
                ) * out.signum();
                let normal = Vec3::new(-slope.x, 1.0, -slope.y).normalize();
                grid.push(builder.vertex(at, normal));
            }
        }
        let at = |i: usize, j: usize| grid[j * (n + 1) + i];
        for j in 0..n {
            for i in 0..n {
                builder.quad(
                    [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)],
                    Vec3::Y,
                );
            }
        }
        // The skirt along the two outer sides.
        let (out_x, out_z) = (Vec3::X * out.x.signum(), Vec3::Z * out.y.signum());
        for (side, facing) in [(0, out_x), (1, out_z)] {
            let edge = |k: usize| if side == 0 { at(n, k) } else { at(k, n) };
            let mut previous: Option<[u32; 2]> = None;
            for k in 0..=n {
                let top = edge(k);
                let position = Vec3::from(builder.positions[top as usize]);
                let normal = Vec3::from(builder.normals[top as usize]);
                let pair = [
                    top,
                    builder.vertex(position - Vec3::Y * OUTER_SKIRT, normal),
                ];
                if let Some(previous) = previous {
                    builder.quad([previous[0], pair[0], previous[1], pair[1]], facing);
                }
                previous = Some(pair);
            }
        }
    }
}

/// Where the four walls stand: each one's centre and size, with its inner
/// face `WALL_INSET` inside the map's edge.
pub fn walls(heightmap: &Heightmap) -> [(Vec3, Vec3); 4] {
    let centre = heightmap.centre();
    let reach = 0.5 * heightmap.size() - WALL_INSET + 0.5 * WALL_THICKNESS;
    let length = heightmap.size();
    [Vec2::NEG_Y, Vec2::X, Vec2::Y, Vec2::NEG_X].map(|out| {
        let at = centre + out * reach;
        let size = if out.x == 0.0 {
            Vec3::new(length, WALL_HEIGHT, WALL_THICKNESS)
        } else {
            Vec3::new(WALL_THICKNESS, WALL_HEIGHT, length)
        };
        (Vec3::new(at.x, 0.0, at.y), size)
    })
}

/// Spawns the apron under `terrain` and the walls round the map.
pub fn spawn<M: bevy::pbr::Material>(
    commands: &mut Commands,
    terrain: Entity,
    heightmap: &Heightmap,
    far: Option<&FarLand>,
    material: Handle<M>,
    meshes: &mut Assets<Mesh>,
) {
    commands.spawn((
        TerrainApron,
        Name::new("Terrain apron"),
        Mesh3d(meshes.add(apron_mesh(heightmap, far))),
        MeshMaterial3d(material),
        // Its shadows would fall only on itself, a kilometre off.
        NotShadowCaster,
        Transform::default(),
        ChildOf(terrain),
    ));
    for (at, size) in walls(heightmap) {
        commands.spawn((
            EdgeWall,
            Name::new("Map edge wall"),
            RigidBody::Static,
            Collider::cuboid(size.x, size.y, size.z),
            GameLayer::terrain(),
            Transform::from_translation(at),
        ));
    }
}

#[cfg(test)]
mod tests {
    use bevy::mesh::{Indices, VertexAttributeValues};

    use super::*;
    use crate::world::terrain::HillParams;

    #[test]
    fn the_apron_meets_the_edge_and_faces_up() {
        let heightmap = Heightmap::generate(32, 1.0, HillParams::default());
        let mesh = apron_mesh(&heightmap, None);
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        let points: Vec<Vec3> = positions.iter().copied().map(Vec3::from).collect();
        let (centre, half) = (heightmap.centre(), 0.5 * heightmap.size());
        let mut reach: f32 = 0.0;
        for p in &points {
            let off = (p.xz() - centre).abs().max_element();
            assert!(off >= half - 1e-3, "the apron lies inside the map");
            reach = reach.max(off);
            // On the edge it is at the terrain's height, or a skirt below.
            if (off - half).abs() < 1e-3 {
                let ground = heightmap.height_at(p.x, p.z);
                assert!((p.y - ground).abs() < 1e-3 || (p.y - ground + SKIRT_DEPTH).abs() < 1e-3);
            }
        }
        assert!((reach - half - APRON_WIDTH).abs() < 1e-2);
        let Some(Indices::U32(indices)) = mesh.indices() else {
            panic!("no indices");
        };
        let mut level = 0;
        for triangle in indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| points[triangle[i] as usize]);
            let normal = (b - a).cross(c - a).normalize();
            if normal.y.abs() > 0.1 {
                assert!(normal.y > 0.0, "the apron faces down");
                level += 1;
            } else {
                // The skirt faces the map.
                let inward = Vec3::new(centre.x, 0.0, centre.y) - (a + b + c) / 3.0;
                assert!(normal.dot(inward.with_y(0.0)) > 0.0);
            }
        }
        // Two triangles per metre of edge and per corner; as many skirts.
        assert_eq!(level, 4 * 32 * 2 + 4 * 2);
        assert_eq!(indices.len() / 3, 2 * 4 * 32 * 2 + 4 * 2);
    }

    /// With far land the apron still meets the map's edge at the map's
    /// heights, and its outer edge stands on the far land all the way
    /// round, corners included, with the skirt below it.
    #[test]
    fn the_apron_ends_on_the_far_land() {
        let (_, heightmap) = crate::world::map::tests::slice01();
        let far = crate::world::map::far::tests::slice01_far();
        let mesh = apron_mesh(heightmap, Some(far));
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        let (centre, half) = (heightmap.centre(), 0.5 * heightmap.size());
        let (mut inner, mut outer, mut skirt, mut between) = (0, 0, 0, 0);
        for p in positions.iter().copied().map(Vec3::from) {
            let off = (p.xz() - centre).abs().max_element();
            if (off - half).abs() < 1e-2 {
                let ground = heightmap.height_at(p.x, p.z);
                assert!((p.y - ground).abs() < 1e-3 || (p.y - ground + SKIRT_DEPTH).abs() < 1e-3);
                inner += 1;
            } else if (off - half - APRON_WIDTH).abs() < 1e-2 {
                let land = far.height_at(p.xz());
                if (p.y - land).abs() < 2e-3 {
                    outer += 1;
                } else {
                    assert!((p.y - land + OUTER_SKIRT).abs() < 2e-3, "{p} over {land}");
                    skirt += 1;
                }
            } else {
                assert!(off > half && off < half + APRON_WIDTH);
                between += 1;
            }
        }
        // Four strips of 2,049 lines and four corners of 33 a side.
        assert_eq!(inner, 4 * 2049 * 2 + 4);
        assert_eq!(outer, 4 * 2049 + 4 * (2 * 33 - 1));
        assert_eq!(skirt, 4 * 2049 + 4 * 2 * 33);
        assert_eq!(between, 4 * (33 * 33 - 1 - (2 * 33 - 1)));
    }

    #[test]
    fn the_walls_stand_five_metres_inside_the_edge() {
        let (map, heightmap) = crate::world::map::tests::slice01();
        let (centre, half) = (heightmap.centre(), 0.5 * heightmap.size());
        for (at, size) in walls(heightmap) {
            // The wall's face towards the map's centre.
            let off = at.xz() - centre;
            let thickness = if off.x == 0.0 { size.z } else { size.x };
            let inner = off.abs().max_element() - 0.5 * thickness;
            assert!((half - inner - WALL_INSET).abs() < 1e-3, "{inner}");
            assert_eq!(size.y, WALL_HEIGHT);
        }
        // The spawn point is well inside them.
        let inside = (map.spawn.xz - centre).abs().max_element();
        assert!(inside < half - WALL_INSET - 100.0);
    }
}
