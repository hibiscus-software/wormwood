/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The far wood: the trees of the cells whose plants do not stand in the
//! world, as one mesh per 64 m cell (docs/decisions/0018-performance.md,
//! "08c").
//!
//! The mesh holds a card for every plant of the cell that has an impostor
//! and is tall enough to be seen from where the stood plants end. A card's
//! four vertices carry the plant's foot, the space its views show (its
//! scale applied), its turn and its layer; `impostor.wesl` stands the card
//! up, turns it about the trunk and lights it exactly as it does a single
//! plant's card. Every plant's views come from one binding: an array with
//! a layer per plant, stacked by `compress_textures` from the single
//! impostors' textures, in the order of the plants' names.
//!
//! `world::vegetation::placement` builds the meshes with the plan and
//! shows each exactly while its cell's plants are not all stood.

use std::sync::Arc;

use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    mesh::{Indices, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin},
    platform::collections::HashMap,
    prelude::*,
    render::{
        render_resource::{
            AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError, VertexFormat,
        },
        storage::ShaderBuffer,
    },
    shader::ShaderRef,
};

use super::impostor::{self, CUTOFF, Extent, ImpostorIndex, ImpostorParams};
use crate::{
    core::tiered_textures::load_tier,
    world::{
        terrain::Heightmap,
        vegetation::{
            placement::{Placed, foot},
            season::Foliage,
            species::{SpeciesTable, SurfaceSets},
            wind::PlantFrame,
        },
    },
};

const SHADER: &str = "shaders/vegetation/impostor.wesl";
const PREPASS_SHADER: &str = "shaders/vegetation/impostor_prepass.wesl";
/// The arrays, without map and tier: `compress.ron`, `stacks`.
const TEXTURES: &str = "textures/vegetation/far";
/// The tier of the single impostors the arrays are stacked from: views of
/// 256 pixels.
const TIER: &str = "high";

/// A plant shorter than this many pixels where the stood plants end is
/// left out of the far wood, on a screen this high with this field of
/// view (the default one).
const SMALLEST_PIXELS: f32 = 4.0;
const SCREEN_HEIGHT: f32 = 1440.0;
const FIELD_OF_VIEW_DEGREES: f32 = 75.0;

/// How far a card's top can lean in the wind, as a share of its height
/// (`TRUNK_LIMIT` in `wind.wesl`): the bounds hold it.
const LEAN: f32 = 0.1;

/// The space a card's views show, metres from the foot with the plant's
/// scale applied (half width, lower edge, upper edge), and its layer.
pub const ATTRIBUTE_EXTENT: MeshVertexAttribute =
    MeshVertexAttribute::new("FarWood_Extent", 0x7765_6700_0004, VertexFormat::Float32x4);

/// The plant's own +X axis in the world, XZ.
pub const ATTRIBUTE_AXIS: MeshVertexAttribute =
    MeshVertexAttribute::new("FarWood_Axis", 0x7765_6700_0005, VertexFormat::Float32x2);

/// The height below which a plant has no far card, metres, where the
/// stood plants end `stand_range` metres away.
pub fn shortest(stand_range: f32) -> f32 {
    let screen = 2.0 * stand_range * (0.5 * FIELD_OF_VIEW_DEGREES.to_radians()).tan();
    SMALLEST_PIXELS / SCREEN_HEIGHT * screen
}

/// The layer of each plant that has an impostor, by file stem, and what
/// its views show: the plants in the order of their names, as
/// `compress_textures` stacks them.
#[derive(Resource, Clone, Debug, Default)]
pub struct FarLayers(Arc<HashMap<String, (u32, Extent)>>);

impl FarLayers {
    pub fn of(index: &ImpostorIndex) -> Self {
        let mut stems: Vec<&String> = index.plants.keys().collect();
        stems.sort();
        Self(Arc::new(
            stems
                .into_iter()
                .enumerate()
                .map(|(layer, stem)| (stem.clone(), (layer as u32, index.plants[stem])))
                .collect(),
        ))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    fn get(&self, stem: &str) -> Option<(u32, Extent)> {
        self.0.get(stem).copied()
    }
}

/// The file stem of a plant's model.
fn stem_of(table: &SpeciesTable, species: &str, age: &str, pick: u32) -> Option<String> {
    let path = table.get(species)?.model(age, pick)?;
    let file = path.rsplit('/').next()?;
    file.strip_suffix(".glb").map(str::to_owned)
}

/// One plant of the far wood.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarCard {
    /// Its foot in the world.
    pub foot: Vec3,
    pub layer: u32,
    /// What its views show, metres from the foot, scale applied.
    pub half_width: f32,
    pub bottom: f32,
    pub top: f32,
    /// Turn about Y, radians.
    pub yaw: f32,
}

/// The cards of a cell's plants: every plant at least `shortest` high
/// that has an impostor, in the plan's order.
pub fn cards(
    plants: &[Placed],
    table: &SpeciesTable,
    layers: &FarLayers,
    heights: &Heightmap,
    shortest: f32,
) -> Vec<FarCard> {
    plants
        .iter()
        .filter(|plant| plant.height >= shortest)
        .filter_map(|plant| {
            let stem = stem_of(table, plant.species, plant.age, plant.pick)?;
            let (layer, extent) = layers.get(&stem)?;
            Some(FarCard {
                // Where the plant itself stands, so the card does not
                // step as it takes over.
                foot: Vec3::new(plant.xz.x, foot(heights, table, plant).height, plant.xz.y),
                layer,
                half_width: extent.half_width * plant.scale,
                bottom: extent.bottom * plant.scale,
                top: extent.top * plant.scale,
                yaw: plant.yaw,
            })
        })
        .collect()
}

/// The mesh of a cell's cards, about `origin`, and its bounds: the space
/// the cards can sweep as they turn and lean. None without cards.
pub fn mesh(cards: &[FarCard], origin: Vec3) -> Option<(Mesh, Aabb)> {
    if cards.is_empty() {
        return None;
    }
    let corners = 4 * cards.len();
    let mut positions = Vec::with_capacity(corners);
    let mut uvs = Vec::with_capacity(corners);
    let mut extents = Vec::with_capacity(corners);
    let mut axes = Vec::with_capacity(corners);
    let mut indices = Vec::with_capacity(6 * cards.len());
    let (mut min, mut max) = (Vec3::MAX, Vec3::MIN);
    for (i, card) in cards.iter().enumerate() {
        let foot = card.foot - origin;
        let (sin, cos) = card.yaw.sin_cos();
        // A view's rows run down from its top edge.
        for uv in [[0.0, 1.0], [1.0, 1.0], [1.0, 0.0], [0.0, 0.0]] {
            positions.push(foot.to_array());
            uvs.push(uv);
            extents.push([card.half_width, card.bottom, card.top, card.layer as f32]);
            // Where a turn about Y takes +X.
            axes.push([cos, -sin]);
        }
        let first = 4 * i as u32;
        indices.extend([0, 1, 2, 0, 2, 3].map(|corner| first + corner));
        let reach = card.half_width + LEAN * card.top.max(0.0);
        min = min.min(foot + Vec3::new(-reach, card.bottom.min(0.0), -reach));
        max = max.max(foot + Vec3::new(reach, card.top, reach));
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(ATTRIBUTE_EXTENT, extents)
    .with_inserted_attribute(ATTRIBUTE_AXIS, axes)
    .with_inserted_indices(Indices::U32(indices));
    Some((mesh, Aabb::from_min_max(min, max)))
}

/// The views of every plant, a layer each, and each layer's colours
/// (`far_plants` in `impostor.wesl`).
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct FarWoodMaterial {
    /// Only what all plants share: the views' grid and the cut-off. `grid.w`
    /// is the distance at which the cards end, metres.
    #[uniform(0)]
    pub params: ImpostorParams,
    #[texture(1, dimension = "2d_array")]
    #[sampler(2)]
    pub albedo: Handle<Image>,
    #[texture(3, dimension = "2d_array")]
    pub normal: Handle<Image>,
    #[texture(4, dimension = "2d_array")]
    pub pack: Handle<Image>,
    #[storage(5, read_only)]
    pub frame: Handle<ShaderBuffer>,
    #[texture(6)]
    #[sampler(7)]
    pub gusts: Handle<Image>,
    /// Per layer: the leaves' colour and translucency, the bark's colour
    /// and the share of the leaves that are on the plant.
    #[storage(8, read_only)]
    pub plants: Handle<ShaderBuffer>,
}

impl Material for FarWoodMaterial {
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

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Mask(CUTOFF)
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.vertex.buffers = vec![layout.0.get_layout(&[
            Mesh::ATTRIBUTE_POSITION.at_shader_location(0),
            Mesh::ATTRIBUTE_UV_0.at_shader_location(1),
            ATTRIBUTE_EXTENT.at_shader_location(2),
            ATTRIBUTE_AXIS.at_shader_location(3),
        ])?];
        descriptor.primitive.cull_mode = None;
        // The shaders are the single impostors', told that the plant is in
        // the vertices and its views in a layer.
        descriptor.vertex.shader_defs.push("FAR_WOOD".into());
        if let Some(fragment) = descriptor.fragment.as_mut() {
            fragment.shader_defs.push("FAR_WOOD".into());
            fragment
                .shader_defs
                .push("STANDARD_MATERIAL_DIFFUSE_TRANSMISSION".into());
        }
        Ok(())
    }
}

/// What a layer's plant wears.
#[derive(Clone, Debug, PartialEq)]
struct Surface {
    /// Its leaf set and the set's own colour, before the season's tint.
    leaf: String,
    own: Vec3,
    translucency: f32,
    bark: Vec3,
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            leaf: String::new(),
            own: Vec3::ONE,
            translucency: 0.3,
            bark: Vec3::ONE,
        }
    }
}

/// The surface of every layer's plant, from the species that grow it.
fn surfaces(layers: &FarLayers, table: &SpeciesTable, sets: &SurfaceSets) -> Vec<Surface> {
    let colour = |c: Option<(f32, f32, f32)>| c.map_or(Vec3::ONE, Vec3::from);
    let mut surfaces = vec![Surface::default(); layers.len()];
    for species in &table.0 {
        let leaf = sets.leaf.get(&species.leaf);
        for age in &species.ages {
            for pick in 0..age.variants.max(1) {
                let layer = stem_of(table, &species.name, &age.name, pick)
                    .and_then(|stem| layers.get(&stem));
                if let Some((layer, _)) = layer {
                    surfaces[layer as usize] = Surface {
                        leaf: species.leaf.clone(),
                        own: colour(leaf.map(|set| set.colour)),
                        translucency: leaf.map_or(0.3, |set| set.translucency),
                        bark: colour(sets.bark.get(&species.bark).map(|set| set.colour)),
                    };
                }
            }
        }
    }
    surfaces
}

/// The buffer's floats: per layer the leaves' colour and translucency,
/// then the bark's colour and the leaves' density.
fn plant_data(surfaces: &[Surface], foliage: &Foliage) -> Vec<f32> {
    surfaces
        .iter()
        .flat_map(|surface| {
            let leaf = foliage.colour(&surface.leaf, surface.own);
            let bark = surface.bark;
            [
                leaf.x,
                leaf.y,
                leaf.z,
                surface.translucency,
                bark.x,
                bark.y,
                bark.z,
                foliage.density(&surface.leaf),
            ]
        })
        .collect()
}

/// The far wood's one material. Absent while its textures are missing.
#[derive(Resource, Debug)]
pub struct FarWood {
    pub material: Handle<FarWoodMaterial>,
    albedo: Handle<Image>,
    plants: Handle<ShaderBuffer>,
    surfaces: Vec<Surface>,
    /// Whether the arrays have been seen to hold a layer per plant.
    checked: bool,
    usable: bool,
}

impl FarWood {
    /// False once the arrays turn out not to match the plants.
    pub fn usable(&self) -> bool {
        self.usable
    }

    /// Gives the cards the leaves' state.
    pub fn set_leaves(&self, foliage: &Foliage, buffers: &mut Assets<ShaderBuffer>) {
        if let Some(mut buffer) = buffers.get_mut(&self.plants) {
            *buffer = ShaderBuffer::new(
                plant_data(&self.surfaces, foliage),
                RenderAssetUsages::RENDER_WORLD,
            );
        }
    }
}

/// Makes the material once the wind's buffer is there.
#[expect(
    clippy::too_many_arguments,
    reason = "everything a material is made of"
)]
fn create(
    mut commands: Commands,
    layers: Res<FarLayers>,
    index: Res<ImpostorIndex>,
    table: Res<SpeciesTable>,
    sets: Res<SurfaceSets>,
    foliage: Res<Foliage>,
    frame: Res<PlantFrame>,
    asset_server: Res<AssetServer>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<FarWoodMaterial>>,
    mut tried: Local<bool>,
) {
    if std::mem::replace(&mut *tried, true) || layers.len() == 0 {
        return;
    }
    let get = |map: &str, srgb: bool| {
        load_tier(
            &asset_server,
            &format!("{TEXTURES}/{map}"),
            TIER,
            srgb,
            impostor::sampler(),
        )
    };
    let maps = get("albedo", true)
        .and_then(|albedo| Ok((albedo, get("normal", false)?, get("pack", false)?)));
    let (albedo, normal, pack) = match maps {
        Ok(maps) => maps,
        Err(file) => {
            warn!(
                "far wood textures missing ({file}): no tree is drawn beyond the plants that \
                 stand. Run `cargo run -p compress_textures --release`."
            );
            return;
        }
    };
    let surfaces = surfaces(&layers, &table, &sets);
    let plants = buffers.add(ShaderBuffer::new(
        plant_data(&surfaces, &foliage),
        RenderAssetUsages::RENDER_WORLD,
    ));
    let rows = index.views.div_ceil(index.columns);
    let material = materials.add(FarWoodMaterial {
        params: ImpostorParams {
            leaf_colour: Vec4::ONE,
            bark_colour: Vec4::ONE,
            extent: Vec4::new(0.0, 0.0, 0.0, CUTOFF),
            grid: Vec4::new(
                index.views as f32,
                index.columns as f32,
                rows as f32,
                super::lod::IMPOSTOR_END,
            ),
        },
        albedo: albedo.clone(),
        normal,
        pack,
        frame: frame.buffer.clone(),
        gusts: frame.gusts.clone(),
        plants: plants.clone(),
    });
    commands.insert_resource(FarWood {
        material,
        albedo,
        plants,
        surfaces,
        checked: false,
        usable: true,
    });
}

/// Once the albedo array is read: it must hold a layer per plant, or the
/// cards would show one another's plants.
fn check(mut wood: ResMut<FarWood>, layers: Res<FarLayers>, images: Res<Assets<Image>>) {
    if wood.checked {
        return;
    }
    let Some(image) = images.get(&wood.albedo) else {
        return;
    };
    let found = image.texture_descriptor.size.depth_or_array_layers as usize;
    wood.checked = true;
    if found != layers.len() {
        wood.usable = false;
        error!(
            "far wood: the arrays hold {found} layers and {} plants have impostors; no far \
             tree is drawn. Run `cargo run -p compress_textures --release`.",
            layers.len()
        );
    }
}

pub(super) fn build(app: &mut App) {
    let layers = FarLayers::of(app.world().resource::<ImpostorIndex>());
    app.add_plugins(MaterialPlugin::<FarWoodMaterial>::default())
        .insert_resource(layers)
        .add_systems(
            Update,
            (
                create.run_if(resource_exists::<PlantFrame>),
                check.run_if(resource_exists::<FarWood>),
            ),
        );
}

#[cfg(test)]
mod tests {
    use bevy::mesh::VertexAttributeValues;

    use super::*;

    fn card(x: f32, layer: u32) -> FarCard {
        FarCard {
            foot: Vec3::new(x, 3.0, -20.0),
            layer,
            half_width: 4.0,
            bottom: -0.5,
            top: 20.0,
            yaw: 0.5,
        }
    }

    #[test]
    fn a_mesh_has_four_corners_a_card_at_its_foot() {
        let origin = Vec3::new(64.0, 0.0, -64.0);
        let cards = [card(70.0, 3), card(100.0, 11)];
        let (mesh, aabb) = mesh(&cards, origin).unwrap();
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("no positions");
        };
        let Some(VertexAttributeValues::Float32x4(extents)) = mesh.attribute(ATTRIBUTE_EXTENT)
        else {
            panic!("no extents");
        };
        assert_eq!(positions.len(), 8);
        assert_eq!(mesh.indices().unwrap().len(), 12);
        for (i, card) in cards.iter().enumerate() {
            for corner in 0..4 {
                assert_eq!(
                    Vec3::from(positions[4 * i + corner]),
                    card.foot - origin,
                    "card {i}"
                );
                assert_eq!(
                    extents[4 * i + corner],
                    [4.0, -0.5, 20.0, card.layer as f32]
                );
            }
        }
        // The bounds hold both cards whichever way they face, and their
        // lean.
        let (min, max) = (Vec3::from(aabb.min()), Vec3::from(aabb.max()));
        assert!(
            min.x <= 6.0 - 4.0 && max.x >= 36.0 + 4.0 + 2.0,
            "{min} {max}"
        );
        assert!(min.y <= 2.5 && max.y >= 23.0, "{min} {max}");
        assert!(super::mesh(&[], origin).is_none());
    }

    #[test]
    fn layers_follow_the_plants_names() {
        let extent = Extent {
            half_width: 1.0,
            bottom: 0.0,
            top: 2.0,
        };
        let index = ImpostorIndex {
            views: 8,
            columns: 4,
            plants: [
                "scots_pine_mature_01",
                "aspen_young_00",
                "scots_pine_mature_00",
            ]
            .into_iter()
            .map(|stem| (stem.to_owned(), extent))
            .collect(),
        };
        let layers = FarLayers::of(&index);
        assert_eq!(layers.len(), 3);
        assert_eq!(layers.get("aspen_young_00").unwrap().0, 0);
        assert_eq!(layers.get("scots_pine_mature_00").unwrap().0, 1);
        assert_eq!(layers.get("scots_pine_mature_01").unwrap().0, 2);
        assert!(layers.get("oak_mature_00").is_none());
    }

    #[test]
    fn the_cut_is_four_pixels_where_the_plants_end() {
        // 200 m on High: 0.85 m.
        assert!(
            (shortest(200.0) - 0.853).abs() < 0.005,
            "{}",
            shortest(200.0)
        );
        assert!(shortest(130.0) < shortest(280.0));
    }

    #[test]
    fn the_buffer_is_two_colours_a_layer() {
        let surface = Surface {
            leaf: "birch".to_owned(),
            own: Vec3::new(0.8, 0.5, 0.4),
            translucency: 0.25,
            bark: Vec3::new(0.9, 0.9, 0.8),
        };
        let mut foliage = Foliage::default();
        foliage.sets.insert(
            "birch".to_owned(),
            crate::world::vegetation::season::LeafState {
                tint: (1.0, 0.9, 0.5),
                density: 0.6,
                fall: 0.0,
            },
        );
        let data = plant_data(&[Surface::default(), surface], &foliage);
        assert_eq!(data.len(), 16);
        assert_eq!(&data[..4], &[1.0, 1.0, 1.0, 0.3]);
        assert_eq!(&data[8..], &[0.8, 0.45, 0.2, 0.25, 0.9, 0.9, 0.8, 0.6]);
    }
}
