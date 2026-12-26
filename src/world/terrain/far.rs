/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The land beyond the chunked ground, out to the horizon: nested square
//! rings of flat grid that follow the camera, each ring's cells twice the
//! size of the ring inside it, stood on the far land's coarse heights in
//! the vertex shader (`shaders/terrain/far.wesl`; handoff M5, decision
//! 0049).
//!
//! There are [`LEVELS`] levels of `2 * HALF` cells a side. Level 0's
//! cells are the raster's own (32 m); it is a whole square, and every
//! other level is a ring round the level inside it. Two meshes serve all
//! of them, in cells: the shader places a level from its middle and the
//! edge of its cells, which [`follow`] keeps in the material.
//!
//! - **No swimming.** A level's middle is snapped to two of its own
//!   cells, counted from the raster's corner, so a vertex is always at
//!   the same place in the world.
//! - **No cracks.** Over the outer [`MORPH`] cells of a level its
//!   vertices move onto the next level's grid; on the edge itself the two
//!   are the same surface.
//! - **No gap at the near ground.** The rings are not drawn inside the
//!   square of the map and its apron, less [`OVERLAP`]; the apron's outer
//!   edge stands at the far land's heights and has a skirt (`apron`).
//!
//! The rings cast no shadow and nothing collides with them.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, MeshTag, PrimitiveTopology},
    pbr::{Material, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat},
    shader::ShaderRef,
    transform::TransformSystems,
};

use super::{apron::APRON_WIDTH, ground::map_image, heightmap::Heightmap};
use crate::{player::PlayerCamera, world::map::FarLand};

const SHADER: &str = "shaders/terrain/far.wesl";
const PREPASS_SHADER: &str = "shaders/terrain/far_prepass.wesl";

/// Levels of rings (as `LEVELS` in `far.wesl`). With 32 m cells the last
/// level's cells are 1,024 m and it reaches 65 km from the camera.
pub const LEVELS: usize = 6;
/// Half a level's side, in its own cells.
pub const HALF: i32 = 64;
/// Half the side of the hole in a ring, in its own cells: one cell less
/// than the level inside it covers at the least, so the two overlap by a
/// cell or more and the shader cuts the ring off at the inner level's
/// edge.
const HOLE: i32 = HALF / 2 - 1;
/// Over how many cells from its outer edge a level moves onto the next
/// level's grid.
const MORPH: f32 = 8.0;
/// How far the rings reach under the apron's outer edge, metres.
pub const OVERLAP: f32 = 16.0;
/// Texels a side of the colour and the slope textures: the raster,
/// resampled to a power of two for a whole mip chain.
const TEXTURE_SIDE: usize = 2048;
/// What a slope of one is stored as in the slope map (a slope of a third is
/// the steepest it holds; the placeholder has none over 0.14).
const SLOPE_SCALE: f32 = 3.0;

/// As `FarParams` in `far.wesl`.
#[derive(Clone, Debug, PartialEq, ShaderType)]
pub struct FarParams {
    /// Per level: xy the world XZ of its middle, z the edge of its cells.
    pub levels: [Vec4; LEVELS],
    /// xy: world XZ of the rasters' first sample. z: samples a metre.
    /// w: the index of the last sample of a row.
    pub raster: Vec4,
    /// x: the height a sample of 0 stands for. y: metres a step of the
    /// sample. z: half a level's side, cells. w: the cells of the morph.
    pub heights: Vec4,
    /// The square where nearer ground is drawn: its -X, -Z corner and its
    /// +X, +Z corner, world XZ.
    pub hole: Vec4,
    /// x: what a slope of one is stored as in the slope map.
    pub shade: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct FarMaterial {
    #[uniform(0)]
    pub params: FarParams,
    /// The heights as they are stored: read by sample, not filtered.
    #[texture(1, sample_type = "u_int")]
    pub heights: Handle<Image>,
    /// The colour, sRGB bytes in a linear texture.
    #[texture(2)]
    #[sampler(3)]
    pub colour: Handle<Image>,
    /// The slope of the heights along X and Z.
    #[texture(4)]
    pub slope: Handle<Image>,
}

impl Material for FarMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }

    fn prepass_fragment_shader() -> ShaderRef {
        PREPASS_SHADER.into()
    }

    // The rings throw pixels away (inside the level within, and where the
    // nearer ground is). Bevy's depth prepass runs a material's fragment
    // shader only for one that may discard, which is what a mask says.
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(0.5)
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// One level of the far terrain.
#[derive(Component, Debug)]
pub struct FarRing;

/// The far terrain's material and the grid its levels stand on.
#[derive(Resource, Clone, Debug)]
pub struct FarTerrain {
    material: Handle<FarMaterial>,
    /// World XZ of the raster's first sample, and its cell.
    origin: Vec2,
    cell: f32,
}

/// The edge of a level's cells, metres.
pub fn level_cell(cell: f32, level: usize) -> f32 {
    cell * (1u32 << level) as f32
}

/// The middle of a level whose cells are `cell` metres when the eye is at
/// `eye`: the nearest place that is a whole number of two cells from the
/// raster's corner.
pub fn level_middle(origin: Vec2, cell: f32, eye: Vec2) -> Vec2 {
    origin + ((eye - origin) / (2.0 * cell)).round() * (2.0 * cell)
}

fn levels(origin: Vec2, cell: f32, eye: Vec2) -> [Vec4; LEVELS] {
    std::array::from_fn(|level| {
        let cell = level_cell(cell, level);
        level_middle(origin, cell, eye).extend(cell).extend(0.0)
    })
}

/// The mesh of a level, in cells from its middle: a flat grid of
/// `2 * HALF` cells a side, less the cells within `hole` of the middle.
/// Every cell is cut from +X, -Z to -X, +Z, as `far.wesl` assumes.
pub fn level_mesh(hole: Option<i32>) -> Mesh {
    let side = (2 * HALF + 1) as u32;
    let mut positions = Vec::with_capacity((side * side) as usize);
    for z in -HALF..=HALF {
        for x in -HALF..=HALF {
            positions.push([x as f32, 0.0, z as f32]);
        }
    }
    let mut indices = Vec::new();
    for z in -HALF..HALF {
        for x in -HALF..HALF {
            if hole.is_some_and(|hole| x >= -hole && x < hole && z >= -hole && z < hole) {
                continue;
            }
            let a = (z + HALF) as u32 * side + (x + HALF) as u32;
            let (b, c, d) = (a + 1, a + side, a + side + 1);
            indices.extend([a, c, b, b, c, d]);
        }
    }
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

/// The heights as a texture of their own 16-bit samples.
fn height_image(far: &FarLand) -> Image {
    let side = far.side() as u32;
    Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        far.samples()
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect(),
        TextureFormat::R16Uint,
        RenderAssetUsages::RENDER_WORLD,
    )
}

/// The raster resampled to [`TEXTURE_SIDE`] texels over the same square:
/// what `sample` gives at each texel's middle, in samples from the corner.
fn resampled(far: &FarLand, sample: impl Fn(Vec2) -> [u8; 4]) -> Vec<[u8; 4]> {
    let last = (far.side() - 1) as f32;
    let mut texels = Vec::with_capacity(TEXTURE_SIDE * TEXTURE_SIDE);
    for row in 0..TEXTURE_SIDE {
        for col in 0..TEXTURE_SIDE {
            let uv = (Vec2::new(col as f32, row as f32) + 0.5) / TEXTURE_SIDE as f32;
            texels.push(sample(uv * last));
        }
    }
    texels
}

/// The colour raster, between its samples.
fn colour_texels(far: &FarLand) -> Vec<[u8; 4]> {
    resampled(far, |g| {
        let (col, row) = (
            (g.x as usize).min(far.side() - 2),
            (g.y as usize).min(far.side() - 2),
        );
        let (fx, fz) = (g.x - col as f32, g.y - row as f32);
        let at = |col: usize, row: usize| Vec3::from(far.colour(col, row).map(f32::from));
        let north = at(col, row).lerp(at(col + 1, row), fx);
        let south = at(col, row + 1).lerp(at(col + 1, row + 1), fx);
        let colour = north.lerp(south, fz).round();
        [colour.x as u8, colour.y as u8, colour.z as u8, 255]
    })
}

/// The slope of the far land along X and Z, over two cells.
fn slope_texels(far: &FarLand) -> Vec<[u8; 4]> {
    let cell = far.cell();
    resampled(far, |g| {
        let at = far.origin() + g * cell;
        let slope = Vec2::new(
            far.height_at(at + Vec2::X * cell) - far.height_at(at - Vec2::X * cell),
            far.height_at(at + Vec2::Y * cell) - far.height_at(at - Vec2::Y * cell),
        ) / (2.0 * cell);
        let stored = ((slope * SLOPE_SCALE).clamp(Vec2::NEG_ONE, Vec2::ONE) * 0.5 + 0.5) * 255.0;
        [stored.x.round() as u8, stored.y.round() as u8, 0, 255]
    })
}

/// The square the rings leave to the map and its apron.
pub fn near_square(heightmap: &Heightmap) -> (Vec2, Vec2) {
    let reach = APRON_WIDTH - OVERLAP;
    (
        heightmap.origin() - reach,
        heightmap.origin() + heightmap.size() + reach,
    )
}

/// Spawns the far terrain round a map that has far land.
pub fn spawn(
    commands: &mut Commands,
    heightmap: &Heightmap,
    far: &FarLand,
    start: Vec2,
    meshes: &mut Assets<Mesh>,
    images: &mut Assets<Image>,
    materials: &mut Assets<FarMaterial>,
) {
    let (low, step) = far.decode();
    let (near_low, near_high) = near_square(heightmap);
    let material = materials.add(FarMaterial {
        params: FarParams {
            levels: levels(far.origin(), far.cell(), start),
            raster: far
                .origin()
                .extend(1.0 / far.cell())
                .extend((far.side() - 1) as f32),
            heights: Vec4::new(low, step, HALF as f32, MORPH),
            hole: Vec4::new(near_low.x, near_low.y, near_high.x, near_high.y),
            shade: Vec4::new(SLOPE_SCALE, 0.0, 0.0, 0.0),
        },
        heights: images.add(height_image(far)),
        colour: images.add(map_image(&colour_texels(far), TEXTURE_SIDE)),
        slope: images.add(map_image(&slope_texels(far), TEXTURE_SIDE)),
    });
    let (whole, ring) = (
        meshes.add(level_mesh(None)),
        meshes.add(level_mesh(Some(HOLE))),
    );
    for level in 0..LEVELS {
        commands.spawn((
            FarRing,
            Name::new(format!("Far terrain level {level}")),
            Mesh3d(if level == 0 {
                whole.clone()
            } else {
                ring.clone()
            }),
            MeshMaterial3d(material.clone()),
            MeshTag::new(level as u32),
            // The shader stands the vertices; the mesh says nothing about
            // where they are.
            NoFrustumCulling,
            NotShadowCaster,
            Transform::default(),
        ));
    }
    commands.insert_resource(FarTerrain {
        material,
        origin: far.origin(),
        cell: far.cell(),
    });
}

/// Keeps the levels round the camera. A level moves only when the camera
/// has gone two of its cells, so the material is written on few frames.
fn follow(
    far: Res<FarTerrain>,
    camera: Single<&GlobalTransform, With<PlayerCamera>>,
    mut materials: ResMut<Assets<FarMaterial>>,
) {
    let levels = levels(far.origin, far.cell, camera.translation().xz());
    if materials
        .get(&far.material)
        .is_some_and(|material| material.params.levels != levels)
        && let Some(mut material) = materials.get_mut(&far.material)
    {
        material.params.levels = levels;
    }
}

pub(super) fn build(app: &mut App) {
    app.add_plugins(MaterialPlugin::<FarMaterial>::default())
        .add_systems(
            PostUpdate,
            follow
                .after(TransformSystems::Propagate)
                .run_if(resource_exists::<FarTerrain>),
        );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::{far::tests::slice01_far, tests::slice01};

    fn triangles(mesh: &Mesh) -> usize {
        mesh.indices().expect("indexed").len() / 3
    }

    /// The meshes: a whole square and a ring, cut the way the shader
    /// takes them to be, and how much the six levels draw.
    #[test]
    fn two_meshes_make_six_levels() {
        let (whole, ring) = (level_mesh(None), level_mesh(Some(HOLE)));
        let cells = (2 * HALF * 2 * HALF) as usize;
        assert_eq!(triangles(&whole), 2 * cells);
        let hole = (2 * HOLE * 2 * HOLE) as usize;
        assert_eq!(triangles(&ring), 2 * (cells - hole));
        let total = triangles(&whole) + (LEVELS - 1) * triangles(&ring);
        println!(
            "far terrain: {} + {} x {} = {total} triangles, {} vertices a mesh",
            triangles(&whole),
            LEVELS - 1,
            triangles(&ring),
            whole.count_vertices()
        );
        assert!(total < 170_000);

        // Up, and cut from +X, -Z to -X, +Z: the first cell's two
        // triangles share the corners (x + 1, z) and (x, z + 1).
        let positions: Vec<Vec3> = whole
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3())
            .expect("positions")
            .iter()
            .copied()
            .map(Vec3::from)
            .collect();
        let Some(Indices::U32(indices)) = whole.indices() else {
            panic!("no indices");
        };
        for triangle in indices.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| positions[triangle[i] as usize]);
            assert!((b - a).cross(c - a).y > 0.0, "a triangle faces down");
        }
        let low = Vec3::new(-HALF as f32, 0.0, -HALF as f32);
        let shared: Vec<Vec3> = indices[..3]
            .iter()
            .filter(|i| indices[3..6].contains(i))
            .map(|i| positions[*i as usize] - low)
            .collect();
        assert_eq!(shared.len(), 2);
        assert!(shared.contains(&Vec3::X) && shared.contains(&Vec3::Z));
        // Nothing of the ring lies in its hole.
        let Some(Indices::U32(indices)) = ring.indices() else {
            panic!("no indices");
        };
        for triangle in indices.chunks_exact(3) {
            let middle = triangle
                .iter()
                .map(|i| positions[*i as usize])
                .sum::<Vec3>()
                / 3.0;
            assert!(middle.xz().abs().max_element() > HOLE as f32);
        }
    }

    /// Wherever the camera is, every level stands on its own grid, the
    /// level inside a ring covers the ring's hole, and the inner level's
    /// edge runs along lines of the ring's grid, well inside the part of
    /// the ring that has not begun to move onto a coarser grid: what the
    /// shader needs for the two to be one surface there.
    #[test]
    fn the_levels_nest_wherever_the_camera_is() {
        let far = slice01_far();
        let (origin, cell) = (far.origin(), far.cell());
        let mut state = 0x2545_f491_u32;
        let mut unit = || {
            state = state.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
            (state >> 8) as f32 / (1u32 << 24) as f32
        };
        for _ in 0..5_000 {
            let eye = origin + Vec2::new(unit(), unit()) * far.size();
            let levels = levels(origin, cell, eye);
            for (level, at) in levels.iter().enumerate() {
                let size = level_cell(cell, level);
                assert_eq!(at.z, size);
                // On its grid, and round the camera.
                let steps = (at.xy() - origin) / (2.0 * size);
                assert_eq!(steps, steps.round(), "level {level} is off its grid");
                assert!((eye - at.xy()).abs().max_element() <= size + 1e-2);
                if level == 0 {
                    continue;
                }
                let inner = levels[level - 1];
                let reach = HALF as f32 * inner.z;
                // The inner level's edges, in this level's cells from its
                // middle: whole numbers, outside the hole, inside the morph.
                for edge in [inner.xy() - reach, inner.xy() + reach] {
                    let cells = (edge - at.xy()) / size;
                    assert_eq!(cells, cells.round());
                    let out = cells.abs().min_element();
                    assert!(out >= HOLE as f32, "the hole shows at level {level}");
                    assert!(cells.abs().max_element() <= HALF as f32 - MORPH - 1.0);
                }
            }
        }
    }

    /// The rings leave the map and its apron alone and reach a little
    /// under the apron's edge; the innermost level covers that edge from
    /// anywhere on the map.
    #[test]
    fn the_rings_reach_under_the_apron() {
        let (_, heightmap) = slice01();
        let far = slice01_far();
        let (low, high) = near_square(heightmap);
        let apron = (
            heightmap.origin() - APRON_WIDTH,
            heightmap.origin() + heightmap.size() + APRON_WIDTH,
        );
        assert_eq!(low - apron.0, Vec2::splat(OVERLAP));
        assert_eq!(apron.1 - high, Vec2::splat(OVERLAP));
        // The last level reaches the far land's edge from anywhere on the
        // map.
        let cell = level_cell(far.cell(), LEVELS - 1);
        let reach = (HALF - 2) as f32 * cell;
        let furthest = (far.origin() + far.size() - heightmap.origin())
            .max(heightmap.origin() + heightmap.size() - far.origin())
            .max_element();
        assert!(reach > furthest, "{reach} m of {furthest} m");
    }

    /// The textures made from the rasters: the colour is the raster's,
    /// and the slope map says which way the land rises.
    #[test]
    fn the_textures_are_the_rasters() {
        let far = slice01_far();
        let colour = colour_texels(far);
        assert_eq!(colour.len(), TEXTURE_SIDE * TEXTURE_SIDE);
        // A texel's middle, in samples; where it falls on a sample the
        // colour is that sample's to a step.
        let (col, row) = (1024, 512);
        let g = (Vec2::new(col as f32, row as f32) + 0.5) / TEXTURE_SIDE as f32
            * (far.side() - 1) as f32;
        let near = far.colour(g.x.round() as usize, g.y.round() as usize);
        let texel = colour[row * TEXTURE_SIDE + col];
        for channel in 0..3 {
            assert!((i32::from(texel[channel]) - i32::from(near[channel])).abs() < 40);
        }

        let slope = slope_texels(far);
        let (mut agree, mut steep, mut steepest) = (0, 0, 0.0f32);
        for row in (8..TEXTURE_SIDE - 8).step_by(23) {
            for col in (8..TEXTURE_SIDE - 8).step_by(29) {
                let uv = (Vec2::new(col as f32, row as f32) + 0.5) / TEXTURE_SIDE as f32;
                let at = far.origin() + uv * far.size();
                let texel = slope[row * TEXTURE_SIDE + col];
                let stored = (Vec2::new(f32::from(texel[0]), f32::from(texel[1])) / 255.0 * 2.0
                    - 1.0)
                    / SLOPE_SCALE;
                steepest = steepest.max(stored.abs().max_element());
                let rise = far.height_at(at + Vec2::X * 64.0) - far.height_at(at - Vec2::X * 64.0);
                if rise.abs() > 0.5 {
                    steep += 1;
                    if rise.signum() == stored.x.signum() {
                        agree += 1;
                    }
                }
            }
        }
        println!("far land: the steepest slope stored is {steepest}, {agree} of {steep} agree");
        assert!(
            steepest < 0.98 / SLOPE_SCALE,
            "a slope is cut off at {steepest}"
        );
        assert!(steep > 20, "{steep} places with a slope");
        assert!(agree * 10 >= steep * 9, "{agree} of {steep} slopes agree");
    }
}
