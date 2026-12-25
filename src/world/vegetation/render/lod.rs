/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Plants in the world, with their levels of detail: the full mesh near
//! the camera, the reduced mesh at mid range and the impostor beyond, each
//! handed over to the next through Bevy's visibility ranges (a dither
//! pattern that one level fades out of as the next fades in, so nothing
//! pops).
//!
//! Every level of every plant of one kind shares its mesh and material, so
//! Bevy draws them instanced.

use bevy::{
    camera::{
        primitives::Aabb,
        visibility::{NoAutoAabb, VisibilityRange},
    },
    ecs::system::SystemParam,
    gltf::GltfAssetLabel,
    light::{NotShadowCaster, TransmittedShadowReceiver},
    platform::collections::HashMap,
    prelude::*,
};

use super::{
    impostor::{self, ImpostorColours, ImpostorIndex, ImpostorMaterial},
    material::PlantMaterial,
    surfaces::{PlantSurfaces, SurfaceAssets},
};
use crate::{
    core::{GrassQuality, TextureQuality, loading::required, tiered_textures::on_disk},
    weather::precipitation::occlusion::RainCover,
    world::vegetation::{
        season::Foliage,
        species::{SpeciesTable, SurfaceSets},
        wind::PlantFrame,
    },
};

/// Share of a level's range over which it hands over to the next.
const CROSSFADE: f32 = 0.15;
/// Where the impostors end, metres: past anything the haze lets through.
pub(super) const IMPOSTOR_END: f32 = 4000.0;
/// A plant with no impostor is hidden at this many times its height: it
/// is then a few pixels tall.
const HIDE_AT_HEIGHTS: f32 = 60.0;

/// Plants at least this tall keep the rain off what is under them, metres.
const SHELTER_HEIGHT: f32 = 4.0;

/// Set to `0` to stop every plant casting shadows, to measure what the
/// shadows of plants cost (docs/decisions/0018-performance.md).
const SHADOWS_ENV_VAR: &str = "WORMWOOD_DEBUG_TREE_SHADOWS";

fn shadows_off() -> bool {
    static OFF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OFF.get_or_init(|| std::env::var(SHADOWS_ENV_VAR).is_ok_and(|v| v.trim() == "0"))
}

/// What has been made so far for the impostors.
#[derive(Resource, Default)]
pub struct ImpostorCache {
    card: Option<Handle<Mesh>>,
    /// By plant file stem; none where the textures are missing.
    materials: HashMap<String, Option<Handle<ImpostorMaterial>>>,
    /// The leaf set of each, and its own colour before the season's tint.
    leaves: HashMap<String, (String, Vec3)>,
    /// Whether a model file is there, by asset path.
    models: HashMap<String, bool>,
    warned: bool,
}

impl ImpostorCache {
    /// Whether the views of every impostor made so far have been read: a
    /// plant that has just been stood shows its card.
    pub fn ready(&self, asset_server: &AssetServer, materials: &Assets<ImpostorMaterial>) -> bool {
        self.materials.values().flatten().all(|handle| {
            materials.get(handle).is_some_and(|material| {
                [&material.albedo, &material.normal, &material.pack]
                    .into_iter()
                    .all(|map| asset_server.is_loaded(map.id()))
            })
        })
    }

    /// Gives the impostor materials made so far the leaves' state.
    pub fn set_leaves(&self, foliage: &Foliage, materials: &mut Assets<ImpostorMaterial>) {
        for (stem, handle) in &self.materials {
            let (Some(handle), Some((set, own))) = (handle, self.leaves.get(stem)) else {
                continue;
            };
            let colour = foliage.colour(set, *own);
            let density = foliage.density(set);
            if let Some(mut material) = materials.get_mut(handle)
                && (material.params.leaf_colour.truncate() != colour
                    || material.params.bark_colour.w != density)
            {
                let through = material.params.leaf_colour.w;
                material.params.leaf_colour = colour.extend(through);
                material.params.bark_colour.w = density;
            }
        }
    }
}

/// Everything needed to stand a plant in the world.
#[derive(SystemParam)]
pub struct PlantSpawner<'w> {
    species: Res<'w, SpeciesTable>,
    sets: Res<'w, SurfaceSets>,
    index: Res<'w, ImpostorIndex>,
    texture_quality: Res<'w, TextureQuality>,
    /// Vegetation follows the grass tier until it has one of its own.
    detail: Res<'w, GrassQuality>,
    asset_server: Res<'w, AssetServer>,
    frame: Res<'w, PlantFrame>,
    foliage: Res<'w, Foliage>,
    surfaces: ResMut<'w, PlantSurfaces>,
    cache: ResMut<'w, ImpostorCache>,
    images: ResMut<'w, Assets<Image>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<PlantMaterial>>,
    impostors: ResMut<'w, Assets<ImpostorMaterial>>,
}

/// A plant: the root of its levels of detail.
#[derive(Component, Clone, Copy, Debug)]
pub struct Plant;

fn range(start: f32, end: f32, first: bool, last: bool) -> VisibilityRange {
    let fade = |at: f32, abrupt: bool| {
        if abrupt {
            at..at
        } else {
            at * (1.0 - CROSSFADE)..at
        }
    };
    VisibilityRange {
        start_margin: fade(start, first),
        end_margin: fade(end, last && end >= IMPOSTOR_END),
        use_aabb: false,
    }
}

impl PlantSpawner<'_> {
    /// Whether every plant stood so far can show its card
    /// ([`ImpostorCache::ready`]).
    pub fn cards_ready(&self) -> bool {
        self.cache.ready(&self.asset_server, &self.impostors)
    }

    /// Stands the `pick`th plant of a species and age at `transform`
    /// (translation, a turn about Y and a uniform scale). None if the
    /// species, the age or the model file is missing.
    pub fn spawn(
        &mut self,
        commands: &mut Commands,
        species: &str,
        age: &str,
        pick: u32,
        transform: Transform,
    ) -> Option<Entity> {
        let kind = self.species.get(species)?;
        let path = kind.model(age, pick)?;
        let present = match self.cache.models.get(&path) {
            Some(present) => *present,
            None => {
                let present = on_disk(&path).is_file();
                self.cache.models.insert(path.clone(), present);
                present
            }
        };
        if !present {
            return None;
        }
        let stem = path
            .rsplit('/')
            .next()
            .and_then(|file| file.strip_suffix(".glb"))?
            .to_owned();
        let height = kind.height(age)?;

        let mut assets = SurfaceAssets {
            sets: &self.sets,
            quality: self.texture_quality.0,
            asset_server: &self.asset_server,
            images: &mut self.images,
            materials: &mut self.materials,
            frame: &self.frame,
            foliage: &self.foliage,
        };
        let bark = self.surfaces.bark(&kind.bark, &mut assets);
        let leaves = self.surfaces.leaf(&kind.leaf, &mut assets);

        // The impostor, where one was baked and compressed.
        let extent = self.index.plants.get(&stem).copied();
        let impostor = extent.and_then(|extent| {
            if let Some(known) = self.cache.materials.get(&stem) {
                return known.clone().map(|material| (extent, material));
            }
            let colour = |c: Option<(f32, f32, f32)>| c.map_or(Vec3::ONE, Vec3::from);
            let leaf = self.sets.leaf.get(&kind.leaf);
            let own = colour(leaf.map(|s| s.colour));
            self.cache
                .leaves
                .insert(stem.clone(), (kind.leaf.clone(), own));
            let colours = ImpostorColours {
                leaf: self.foliage.colour(&kind.leaf, own),
                density: self.foliage.density(&kind.leaf),
                bark: colour(self.sets.bark.get(&kind.bark).map(|s| s.colour)),
                translucency: leaf.map_or(0.3, |s| s.translucency),
            };
            let made = impostor::material(
                &self.index,
                &stem,
                extent,
                colours,
                self.texture_quality.0,
                &self.frame,
                &self.asset_server,
            );
            let handle = match made {
                Ok(material) => Some(self.impostors.add(material)),
                Err(file) => {
                    if !self.cache.warned {
                        self.cache.warned = true;
                        warn!(
                            "plant impostor textures missing ({file}, maybe more); far plants \
                             keep their meshes. Run bake_impostors, then compress_textures."
                        );
                    }
                    None
                }
            };
            self.cache.materials.insert(stem.clone(), handle.clone());
            handle.map(|material| (extent, material))
        });

        let budget = self.detail.0.budget();
        let scale = transform.scale.y;
        let near_end = budget.tree_near * scale.max(0.5);
        let mesh_end = match impostor {
            Some(_) => budget.tree_mesh * scale.max(0.5),
            None => (height * scale * HIDE_AT_HEIGHTS).max(2.0 * near_end),
        };
        let near_end = near_end.min(0.5 * mesh_end);

        let primitive = |mesh: usize, primitive: usize| -> Handle<Mesh> {
            required(
                self.asset_server
                    .load(GltfAssetLabel::Primitive { mesh, primitive }.from_asset(path.clone())),
            )
        };
        // Near and mid mesh: bark is the first primitive, leaves the second.
        let levels = [
            (0, range(0.0, near_end, true, false)),
            (1, range(near_end, mesh_end, false, impostor.is_none())),
        ];
        let card = impostor.as_ref().map(|_| {
            self.cache
                .card
                .get_or_insert_with(|| self.meshes.add(impostor::card_mesh()))
                .clone()
        });

        let root = commands
            .spawn((Name::new(stem), Plant, transform, Visibility::default()))
            .with_children(|plant| {
                for (mesh, range) in levels {
                    let mut limbs = plant.spawn((
                        Mesh3d(primitive(mesh, 0)),
                        MeshMaterial3d(bark.clone()),
                        range.clone(),
                    ));
                    if shadows_off() {
                        limbs.insert(NotShadowCaster);
                    }
                    let mut crown = plant.spawn((
                        Mesh3d(primitive(mesh, 1)),
                        MeshMaterial3d(leaves.clone()),
                        TransmittedShadowReceiver,
                        range,
                    ));
                    // Rain stops under a crown: its leaves go into the
                    // cover map, cut to their outlines (so a bare crown
                    // shelters nothing).
                    if height >= SHELTER_HEIGHT {
                        crown.insert(RainCover);
                    }
                    if shadows_off() {
                        crown.insert(NotShadowCaster);
                    }
                }
                if let (Some((extent, material)), Some(card)) = (impostor, card) {
                    // The card turns about the trunk: its bounds are the
                    // space it can sweep.
                    let reach = extent.half_width;
                    let mut far = plant.spawn((
                        Mesh3d(card),
                        MeshMaterial3d(material),
                        Aabb::from_min_max(
                            Vec3::new(-reach, extent.bottom, -reach),
                            Vec3::new(reach, extent.top, reach),
                        ),
                        NoAutoAabb,
                        TransmittedShadowReceiver,
                        range(mesh_end, IMPOSTOR_END, false, true),
                    ));
                    if !budget.tree_far_shadows || shadows_off() {
                        far.insert(NotShadowCaster);
                    }
                }
            })
            .id();
        Some(root)
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<ImpostorCache>();
}
