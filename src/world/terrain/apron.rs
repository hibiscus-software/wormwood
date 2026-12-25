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

use avian3d::prelude::*;
use bevy::{light::NotShadowCaster, prelude::*};

use super::{
    heightmap::Heightmap,
    mesh::{SKIRT_DEPTH, ground_mesh, ground_uv},
};
use crate::physics::GameLayer;

/// How far the apron reaches beyond the map's edge, metres.
pub const APRON_WIDTH: f32 = 1000.0;
/// How far inside the map's edge the wall stands, metres.
pub const WALL_INSET: f32 = 5.0;
/// The wall's thickness and height, metres: nothing drives through it or
/// jumps over it.
const WALL_THICKNESS: f32 = 2.0;
const WALL_HEIGHT: f32 = 600.0;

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
pub fn apron_mesh(heightmap: &Heightmap) -> Mesh {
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
        let mut previous: Option<[u32; 3]> = None;
        for i in 0..=last {
            let (col, row) = sample(i);
            let at = heightmap.sample_position(col, row);
            // The apron is level along `out`: only the slope along the
            // edge tilts its normal.
            let (before, after) = (sample(i.saturating_sub(1)), sample((i + 1).min(last)));
            let rise = heightmap.sample(after.0, after.1) - heightmap.sample(before.0, before.1);
            let run = (after.0 + after.1 - before.0 - before.1) as f32 * heightmap.spacing();
            let normal = (Vec3::Y - along * (rise / run)).normalize();
            let column = [
                builder.vertex(at, normal),
                builder.vertex(at + out * APRON_WIDTH, normal),
                builder.vertex(at - Vec3::Y * SKIRT_DEPTH, normal),
            ];
            if let Some(previous) = previous {
                builder.quad([previous[0], column[0], previous[1], column[1]], Vec3::Y);
                builder.quad([previous[0], column[0], previous[2], column[2]], -out);
            }
            previous = Some(column);
        }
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
    material: Handle<M>,
    meshes: &mut Assets<Mesh>,
) {
    commands.spawn((
        TerrainApron,
        Name::new("Terrain apron"),
        Mesh3d(meshes.add(apron_mesh(heightmap))),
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
        let mesh = apron_mesh(&heightmap);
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
