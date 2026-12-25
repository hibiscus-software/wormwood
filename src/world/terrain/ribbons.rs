/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Road ribbons: thin strips of mesh laid along the roads' centre lines,
//! carrying what runs along a road and so cannot come from the ground's
//! tiled sets: the polished wheel bands, the oil and the cracks of asphalt,
//! and the ruts of a track (`assets/shaders/terrain/ribbon.wesl`).
//!
//! A ribbon lies on the terrain (`Heightmap::height_at` and [`LIFT`]), is
//! drawn blended over the ground with a depth bias, and has a row of
//! vertices every metre. The ribbons are cut into the terrain's 64 m cells
//! so that they cull with it, and fade out with distance. Nothing is laid
//! where the line has no surface (the bridge, the brook crossings), nor
//! along footpaths, whose strip the ground has already.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::VisibilityRange,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    pbr::{Material, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};

use super::{CHUNK_CELLS, Heightmap};
use crate::{
    app::AppState,
    world::map::{MapDef, RoadClass, RoadSurface, Roads},
};

const SHADER: &str = "shaders/terrain/ribbon.wesl";

/// Distance between rows of vertices along a ribbon, metres.
const STEP: f32 = 1.0;
/// How far a ribbon lies above the terrain, metres.
const LIFT: f32 = 0.02;
/// Vertices across a ribbon.
const ACROSS: usize = 5;
/// No ribbon is laid where a road has broken up more than this towards
/// its end (`RoadAt::broken`).
const BROKEN: f32 = 0.2;
/// The asphalt's ribbon stops this far inside the carriageway's edge,
/// metres: the ground breaks the edge off short of the line.
const INSET: f32 = 0.2;
/// Ribbons are gone beyond this distance, metres.
const FADE: f32 = 140.0;
/// Depth bias of the ribbons against the ground under them.
const DEPTH_BIAS: f32 = 16.0;

/// What a ribbon carries, as the shader numbers them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RibbonKind {
    /// Asphalt of a main road: two lanes of wheel bands, oil, cracks.
    Main = 0,
    /// Asphalt of a side street: the same, narrower and more broken.
    Street = 1,
    /// A track: two ruts.
    Track = 2,
}

impl RibbonKind {
    const ALL: [Self; 3] = [Self::Main, Self::Street, Self::Track];

    fn of(class: RoadClass) -> Option<Self> {
        match class {
            RoadClass::PavedMain => Some(Self::Main),
            RoadClass::PavedStreet => Some(Self::Street),
            RoadClass::Track | RoadClass::ForestTrack => Some(Self::Track),
            RoadClass::Path => None,
        }
    }

    fn paved(self) -> bool {
        self != Self::Track
    }
}

/// Uniform block shared with `ribbon.wesl`.
#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct RibbonParams {
    /// x: the kind ([`RibbonKind`]). y: half the ribbon's width, metres.
    /// z: the distance at which it has faded out, metres.
    pub shape: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct RibbonMaterial {
    #[uniform(0)]
    pub params: RibbonParams,
}

impl Material for RibbonMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }

    fn depth_bias(&self) -> f32 {
        DEPTH_BIAS
    }

    // A ribbon is a stain on the ground: it has no depth of its own and
    // throws no shadow.
    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// The triangles of one kind of ribbon in one cell.
#[derive(Clone, Debug, Default)]
pub struct RibbonGeometry {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    /// U: metres from the centre line. V: metres along the road.
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
}

/// A row of vertices across a road.
struct Row {
    /// On the centre line, world XZ.
    at: Vec2,
    /// Unit vector across the road.
    across: Vec2,
    /// Metres along the road.
    along: f32,
}

/// Half the width of a road's ribbon, metres.
fn half_width(kind: RibbonKind, width: f32) -> f32 {
    if kind.paved() {
        0.5 * width - INSET
    } else {
        0.5 * width
    }
}

/// The ribbons of a map's roads, by the 64 m cell their pieces lie in and
/// by kind, together with half the width of each kind.
pub fn geometry(
    roads: &Roads,
    surface: &RoadSurface,
    heightmap: &Heightmap,
) -> (
    HashMap<(IVec2, RibbonKind), RibbonGeometry>,
    HashMap<RibbonKind, f32>,
) {
    let cell = CHUNK_CELLS as f32 * heightmap.spacing();
    let mut ribbons: HashMap<(IVec2, RibbonKind), RibbonGeometry> = HashMap::new();
    let mut halves = HashMap::new();
    for road in roads.iter() {
        let Some(kind) = RibbonKind::of(road.class) else {
            continue;
        };
        let half = half_width(kind, road.width);
        halves.entry(kind).or_insert(half);

        // The baked points and the middle of each stretch between them:
        // a row every metre.
        let mut places = Vec::with_capacity(road.points.len() * 2);
        for pair in road.points.windows(2) {
            let (a, b) = (pair[0].at.xz(), pair[1].at.xz());
            let pieces = (a.distance(b) / STEP).round().max(1.0) as usize;
            for i in 0..pieces {
                places.push((
                    a.lerp(b, i as f32 / pieces as f32),
                    pair[0].gap || pair[1].gap,
                ));
            }
        }
        let last = &road.points[road.points.len() - 1];
        places.push((last.at.xz(), true));

        let mut along = 0.0;
        let rows: Vec<Row> = (0..places.len())
            .map(|i| {
                let before = places[i.saturating_sub(1)].0;
                let after = places[(i + 1).min(places.len() - 1)].0;
                if i > 0 {
                    along += places[i].0.distance(before);
                }
                Row {
                    at: places[i].0,
                    across: (after - before).normalize_or_zero().perp(),
                    along,
                }
            })
            .collect();

        for (i, pair) in rows.windows(2).enumerate() {
            // `places[i].1`: the stretch that starts here has no surface.
            if places[i].1 {
                continue;
            }
            let middle = 0.5 * (pair[0].at + pair[1].at);
            // Nor one where the road has begun to break up towards its end.
            if surface.at(middle).broken > BROKEN {
                continue;
            }
            let key = (
                ((middle - heightmap.origin()) / cell).floor().as_ivec2(),
                kind,
            );
            let out = ribbons.entry(key).or_default();
            let base = out.positions.len() as u32;
            for row in pair {
                for j in 0..ACROSS {
                    let offset = half * (2.0 * j as f32 / (ACROSS - 1) as f32 - 1.0);
                    let p = row.at + row.across * offset;
                    out.positions
                        .push([p.x, heightmap.height_at(p.x, p.y) + LIFT, p.y]);
                    out.normals.push(heightmap.normal_at(p.x, p.y).to_array());
                    out.uvs.push([offset, row.along]);
                }
            }
            let n = ACROSS as u32;
            for j in 0..n - 1 {
                let (a, b, c, d) = (base + j, base + j + 1, base + n + j, base + n + j + 1);
                out.indices.extend([a, b, c, b, d, c]);
            }
        }
    }
    (ribbons, halves)
}

fn mesh(geometry: RibbonGeometry) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, geometry.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, geometry.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, geometry.uvs)
    .with_inserted_indices(Indices::U32(geometry.indices))
}

/// A ribbon's entity.
#[derive(Component, Debug)]
pub struct RoadRibbon;

fn spawn_ribbons(
    mut commands: Commands,
    map: Option<Res<MapDef>>,
    heightmap: Res<Heightmap>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<RibbonMaterial>>,
) {
    let Some(map) = map else {
        return;
    };
    let _span = crate::core::profile::span("world::terrain::ribbons::spawn");
    let (ribbons, halves) = geometry(&map.roads, &map.road_surface, &heightmap);
    let materials: HashMap<RibbonKind, Handle<RibbonMaterial>> = RibbonKind::ALL
        .iter()
        .filter_map(|kind| {
            let half = *halves.get(kind)?;
            let material = RibbonMaterial {
                params: RibbonParams {
                    shape: Vec4::new(*kind as u8 as f32, half, FADE, 0.0),
                },
            };
            Some((*kind, materials.add(material)))
        })
        .collect();
    let count = ribbons.len();
    for ((cell, kind), geometry) in ribbons {
        commands.spawn((
            RoadRibbon,
            Name::new(format!("Road ribbon {},{} {kind:?}", cell.x, cell.y)),
            Mesh3d(meshes.add(mesh(geometry))),
            MeshMaterial3d(materials[&kind].clone()),
            NotShadowCaster,
            VisibilityRange {
                start_margin: 0.0..0.0,
                end_margin: FADE..FADE,
                use_aabb: true,
            },
            Transform::default(),
        ));
    }
    info!("{count} road ribbons laid");
}

pub(super) fn build(app: &mut App) {
    app.add_plugins(MaterialPlugin::<RibbonMaterial>::default())
        .add_systems(OnEnter(AppState::InGame), spawn_ribbons);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::tests::slice01;

    /// Ribbons lie on the ground, face up, stay in their cells and leave
    /// out the bridge and the footpaths.
    #[test]
    fn slice01_ribbons_lie_on_the_roads() {
        let (map, heightmap) = slice01();
        let (ribbons, halves) = geometry(&map.roads, &map.road_surface, heightmap);
        assert!((halves[&RibbonKind::Main] - 3.3).abs() < 1e-4);
        assert!(
            halves.contains_key(&RibbonKind::Street) && halves.contains_key(&RibbonKind::Track)
        );
        let cell = CHUNK_CELLS as f32 * heightmap.spacing();
        let mut triangles = 0;
        for ((at, kind), ribbon) in &ribbons {
            assert_eq!(ribbon.positions.len(), ribbon.uvs.len());
            for (p, uv) in ribbon.positions.iter().zip(&ribbon.uvs) {
                let lift = p[1] - heightmap.height_at(p[0], p[2]);
                assert!(
                    (lift - LIFT).abs() < 1e-3,
                    "{p:?} is {lift} m off the ground"
                );
                assert!(uv[0].abs() <= halves[kind] + 1e-3);
                // Within its cell, give or take the road's width and a row.
                let local = (Vec2::new(p[0], p[2]) - heightmap.origin()) / cell - at.as_vec2();
                assert!(
                    local.min_element() > -0.1 && local.max_element() < 1.1,
                    "{local}"
                );
                // Not on the bridge's deck.
                assert!(
                    !(p[2] > -568.0 && p[2] < -492.0 && (p[0] - 300.0).abs() < 5.0),
                    "a ribbon on the bridge at {p:?}"
                );
            }
            for triangle in ribbon.indices.chunks_exact(3) {
                let [a, b, c] =
                    [0, 1, 2].map(|i| Vec3::from(ribbon.positions[triangle[i] as usize]));
                assert!((b - a).cross(c - a).y > 0.0, "a triangle faces down");
                triangles += 1;
            }
        }
        // Some 4.4 km of paved road and track at eight triangles a metre.
        assert!(triangles > 25_000, "{triangles} triangles");
    }
}
