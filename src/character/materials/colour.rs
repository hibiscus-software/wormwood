/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Colour as parameters. [`CharacterColours`] sits on a character from the
//! moment it is chosen, filled from `characters.ron`; change it and the
//! character's own materials follow:
//!
//! - skin tint: on the material that names a `tint_mask` (the body and
//!   hands; the mask keeps palms, soles and nails out of it),
//! - iris: on the material that names `iris_pupil` and `iris_edge` (an eye
//!   whose map has its iris painted names neither and keeps its colour),
//! - hair: the base colour of the hair, brow, beard and moustache cards.
//!
//! Skin and eyes are Bevy's standard material with one extension
//! (`assets/shaders/character/colour.wesl`); the cards stay standard. Each
//! character gets its own copies of the materials it colours, so two
//! characters from the same files can differ; the textures are shared.

use std::collections::{BTreeMap, HashMap};

use bevy::{
    gltf::GltfMaterialExtras,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};

use super::{BoundTextures, TextureFolders, load_map, named_maps};
use crate::{
    character::model::{
        Character, CharacterChosen, CharacterLibrary, CharacterPart, CharacterReady, MeshNode,
        PartKind,
    },
    core::{TextureQuality, tiered_textures::tier_name},
};

const SHADER: &str = "shaders/character/colour.wesl";

/// The colours of a character, linear RGB.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct CharacterColours {
    /// Factor on the body's skin; white leaves it as it was baked.
    pub skin_tint: Vec3,
    /// Factor on the grey iris at the pupil's edge.
    pub iris_inner: Vec3,
    /// Factor on the grey iris at its rim.
    pub iris_outer: Vec3,
    /// Colour of the cards of each hair part the character has.
    pub hair: BTreeMap<PartKind, Vec3>,
}

impl CharacterColours {
    /// One colour for the whole iris.
    pub fn set_iris(&mut self, colour: Vec3) {
        self.iris_inner = colour;
        self.iris_outer = colour;
    }

    /// One colour for all the hair: head, brows, beard and moustache.
    pub fn set_hair(&mut self, colour: Vec3) {
        for hair in self.hair.values_mut() {
            *hair = colour;
        }
    }
}

#[derive(ShaderType, Clone, Copy, Debug, Default)]
pub struct ColourParams {
    /// rgb: the skin tint. w: 1 where the material takes it.
    tint: Vec4,
    /// rgb: iris colour at the pupil's edge. w: 1 where the material is an
    /// eye.
    iris_inner: Vec4,
    /// rgb: iris colour at the rim.
    iris_outer: Vec4,
    /// x: the pupil's radius, y: the iris's, in texture units.
    iris: Vec4,
}

/// What the colour shader adds to the standard material.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
pub struct ColourExtension {
    #[uniform(100)]
    params: ColourParams,
    /// R: where the skin tint must not reach.
    #[texture(101)]
    #[sampler(102)]
    tint_mask: Option<Handle<Image>>,
}

impl MaterialExtension for ColourExtension {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
}

pub type ColourMaterial = ExtendedMaterial<StandardMaterial, ColourExtension>;

/// The materials of a character that its colours go into.
#[derive(Component, Clone, Debug, Default)]
struct ColouredMaterials {
    extended: Vec<Handle<ColourMaterial>>,
    hair: Vec<(PartKind, Handle<StandardMaterial>)>,
}

pub(super) fn build(app: &mut App) {
    app.add_plugins(MaterialPlugin::<ColourMaterial>::default())
        .add_observer(colours_from_library)
        .add_observer(own_materials)
        .add_systems(Update, apply);
}

/// A character starts with the colours its entry gives it.
fn colours_from_library(
    chosen: On<CharacterChosen>,
    mut commands: Commands,
    characters: Query<&Character>,
    library: Res<CharacterLibrary>,
) {
    let Some(entry) = characters
        .get(chosen.entity)
        .ok()
        .and_then(|character| library.characters.get(&character.id))
    else {
        return;
    };
    let hair = [
        (PartKind::Hair, &entry.hair),
        (PartKind::Brows, &entry.brows),
        (PartKind::Beard, &entry.beard),
        (PartKind::Moustache, &entry.moustache),
    ]
    .into_iter()
    .filter_map(|(kind, hair)| Some((kind, Vec3::from(hair.as_ref()?.colour))))
    .collect();
    // An eye with its iris painted has no iris material to colour.
    let (iris_inner, iris_outer) = entry.eyes.map_or((Vec3::ONE, Vec3::ONE), |eyes| {
        (eyes.iris_inner.into(), eyes.iris_outer.into())
    });
    commands.entity(chosen.entity).insert(CharacterColours {
        skin_tint: entry.skin_tint.into(),
        iris_inner,
        iris_outer,
        hair,
    });
}

/// A number a material's extras give as text.
fn number(maps: &HashMap<String, String>, key: &str) -> Option<f32> {
    maps.get(key)?.parse().ok()
}

/// Gives a character that has just been put together its own copies of
/// the materials its colours go into.
#[allow(clippy::too_many_arguments)]
fn own_materials(
    ready: On<CharacterReady>,
    mut commands: Commands,
    quality: Res<TextureQuality>,
    asset_server: Res<AssetServer>,
    children: Query<&Children>,
    mut parts: Query<(&CharacterPart, &TextureFolders, &mut BoundTextures)>,
    nodes: Query<(&MeshNode, &Children)>,
    primitives: Query<(
        &MeshMaterial3d<StandardMaterial>,
        Option<&GltfMaterialExtras>,
    )>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut extended: ResMut<Assets<ColourMaterial>>,
) {
    let tier = tier_name(quality.0);
    let mut coloured = ColouredMaterials::default();
    let Ok(part_entities) = children.get(ready.entity) else {
        return;
    };
    for &part_entity in part_entities {
        let Ok((part, folders, mut bound)) = parts.get_mut(part_entity) else {
            continue;
        };
        // One copy of each of the part's materials, however many
        // primitives use it.
        let mut hair_copies: HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>> =
            HashMap::new();
        let mut extended_copies: HashMap<AssetId<StandardMaterial>, Handle<ColourMaterial>> =
            HashMap::new();
        for node in children.iter_descendants(part_entity) {
            let Ok((mesh_node, node_primitives)) = nodes.get(node) else {
                continue;
            };
            for &primitive in node_primitives {
                let Ok((material, extras)) = primitives.get(primitive) else {
                    continue;
                };
                let source = material.id();
                if matches!(
                    mesh_node.kind,
                    PartKind::Hair | PartKind::Brows | PartKind::Beard | PartKind::Moustache
                ) {
                    let copy = match hair_copies.get(&source) {
                        Some(copy) => copy.clone(),
                        None => {
                            let Some(base) = standard.get(source).cloned() else {
                                continue;
                            };
                            let copy = standard.add(base);
                            hair_copies.insert(source, copy.clone());
                            coloured.hair.push((part.kind, copy.clone()));
                            copy
                        }
                    };
                    commands.entity(primitive).insert(MeshMaterial3d(copy));
                    continue;
                }
                let Some(maps) = extras.and_then(named_maps) else {
                    continue;
                };
                let iris = number(&maps, "iris_pupil").zip(number(&maps, "iris_edge"));
                let mask = maps.get("tint_mask");
                if iris.is_none() && mask.is_none() {
                    continue;
                }
                let copy = match extended_copies.get(&source) {
                    Some(copy) => copy.clone(),
                    None => {
                        let Some(base) = standard.get(source).cloned() else {
                            continue;
                        };
                        let tint_mask = mask.and_then(|stem| {
                            load_map(&asset_server, &folders.0, stem, tier, false)
                        });
                        bound.0.extend(tint_mask.clone());
                        let (pupil, edge) = iris.unwrap_or_default();
                        let copy = extended.add(ColourMaterial {
                            base,
                            extension: ColourExtension {
                                params: ColourParams {
                                    tint: Vec3::ONE.extend(f32::from(tint_mask.is_some())),
                                    iris_inner: Vec3::ONE.extend(f32::from(iris.is_some())),
                                    iris_outer: Vec4::ONE,
                                    iris: Vec4::new(pupil, edge, 0.0, 0.0),
                                },
                                tint_mask,
                            },
                        });
                        extended_copies.insert(source, copy.clone());
                        coloured.extended.push(copy.clone());
                        copy
                    }
                };
                commands
                    .entity(primitive)
                    .remove::<MeshMaterial3d<StandardMaterial>>()
                    .insert(MeshMaterial3d(copy));
            }
        }
    }
    commands.entity(ready.entity).insert(coloured);
}

/// A character whose colours or materials have changed.
type Recoloured = Or<(Changed<CharacterColours>, Changed<ColouredMaterials>)>;

fn apply(
    characters: Query<(&CharacterColours, &ColouredMaterials), Recoloured>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut extended: ResMut<Assets<ColourMaterial>>,
) {
    for (colours, coloured) in &characters {
        for handle in &coloured.extended {
            let Some(mut material) = extended.get_mut(handle) else {
                continue;
            };
            let params = &mut material.extension.params;
            params.tint = colours.skin_tint.extend(params.tint.w);
            params.iris_inner = colours.iris_inner.extend(params.iris_inner.w);
            params.iris_outer = colours.iris_outer.extend(1.0);
        }
        for (kind, handle) in &coloured.hair {
            let (Some(colour), Some(mut material)) =
                (colours.hair.get(kind), standard.get_mut(handle))
            else {
                continue;
            };
            material.base_color = Color::linear_rgb(colour.x, colour.y, colour.z);
        }
    }
}
