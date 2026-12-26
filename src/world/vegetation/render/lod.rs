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
//!
//! The full mesh of a tree casts no shadow: it is 150 to 330 thousand
//! triangles and would be drawn again into every shadow cascade it
//! touches. While it is shown, a copy of the reduced mesh that only the
//! lights see casts in its place (docs/decisions/0018-performance.md,
//! "08c").
//!
//! The card casts too, on every tier ("08f"): were it not to, a tree's
//! shadow would appear from nothing as its mesh took over, some 50 m off.
//! It is drawn only into the cascades its shadow can be read in
//! (`render::FarCaster`).
//!
//! A plant's file is asked for once, whole, and its meshes go to the
//! render world only. Asking for its four primitives by label read the
//! file four times (Bevy starts a load of the file for every label not
//! yet known), so a plant stood before its file has been read gets its
//! meshes when it has ([`PlantModels`]).

use bevy::{
    asset::RenderAssetUsages,
    camera::{
        primitives::Aabb,
        visibility::{NoAutoAabb, RenderLayers, VisibilityRange},
    },
    ecs::system::SystemParam,
    gltf::{Gltf, GltfLoaderSettings, GltfMesh},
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
    render::{FarCaster, SHADOW_ONLY_LAYER},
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
/// Plants at least this tall (at their grown size) cast their shadow from
/// the reduced mesh while the full one is shown, metres. The full mesh of
/// a smaller plant is small, and casts for itself.
const STAND_IN_HEIGHT: f32 = 2.0;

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

/// The meshes of a plant file: the full and the reduced mesh, each its
/// bark and its leaves. None where the file has no such primitive.
type Levels = [[Option<Handle<Mesh>>; 2]; 2];

/// A plant file that has been asked for.
#[derive(Debug)]
struct Model {
    gltf: Handle<Gltf>,
    /// Its meshes, once it has been read.
    levels: Option<Levels>,
}

/// The plant files asked for so far, each once.
#[derive(Resource, Debug, Default)]
pub struct PlantModels {
    models: Vec<Model>,
    by_path: HashMap<String, usize>,
}

impl PlantModels {
    /// The model of a file, asked for on first use: every mesh of it, for
    /// the render world only (nothing reads a plant's mesh on the CPU),
    /// and nothing else the file may hold.
    fn of(&mut self, path: &str, asset_server: &AssetServer) -> usize {
        if let Some(model) = self.by_path.get(path) {
            return *model;
        }
        let gltf = required(
            asset_server
                .load_builder()
                .with_settings(|settings: &mut GltfLoaderSettings| {
                    settings.load_meshes = RenderAssetUsages::RENDER_WORLD;
                    settings.load_materials = RenderAssetUsages::empty();
                    settings.load_cameras = false;
                    settings.load_lights = false;
                    settings.load_animations = false;
                })
                .load(path.to_owned()),
        );
        self.models.push(Model { gltf, levels: None });
        self.by_path.insert(path.to_owned(), self.models.len() - 1);
        self.models.len() - 1
    }
}

/// The meshes of a file that has been read: the first two meshes are the
/// full and the reduced one, the first two primitives of each the bark
/// and the leaves.
fn levels_of(gltf: &Gltf, meshes: &Assets<GltfMesh>) -> Levels {
    let part = |level: usize, part: usize| {
        let mesh = meshes.get(gltf.meshes.get(level)?)?;
        mesh.primitives.get(part).map(|p| p.mesh.clone())
    };
    [[part(0, 0), part(0, 1)], [part(1, 0), part(1, 1)]]
}

/// A level of a plant that waits for its file to be read: which model,
/// which mesh of it and which primitive.
#[derive(Component, Clone, Copy, Debug)]
struct AwaitsMesh {
    model: usize,
    level: usize,
    part: usize,
}

/// Gives the plants that were stood before their files were read their
/// meshes, as the files arrive.
fn give_meshes(
    mut commands: Commands,
    mut models: ResMut<PlantModels>,
    gltfs: Res<Assets<Gltf>>,
    gltf_meshes: Res<Assets<GltfMesh>>,
    waiting: Query<(Entity, &AwaitsMesh)>,
) {
    if waiting.is_empty() {
        return;
    }
    for model in models.models.iter_mut().filter(|m| m.levels.is_none()) {
        if let Some(gltf) = gltfs.get(&model.gltf) {
            model.levels = Some(levels_of(gltf, &gltf_meshes));
        }
    }
    for (entity, awaits) in &waiting {
        let Some(levels) = &models.models[awaits.model].levels else {
            continue;
        };
        let mut level = commands.entity(entity);
        level.remove::<AwaitsMesh>();
        if let Some(mesh) = &levels[awaits.level][awaits.part] {
            level.insert(Mesh3d(mesh.clone()));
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
    models: ResMut<'w, PlantModels>,
    images: ResMut<'w, Assets<Image>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<PlantMaterial>>,
    impostors: ResMut<'w, Assets<ImpostorMaterial>>,
}

/// A plant: the root of its levels of detail.
#[derive(Component, Clone, Copy, Debug)]
pub struct Plant;

/// The range of the reduced mesh that casts for the full one: from the
/// plant itself to where the reduced mesh that is drawn begins to cast
/// (a caster is in the shadow maps to the outer ends of its range, so that
/// one casts from where its fade begins).
fn stand_in_range(near_end: f32) -> VisibilityRange {
    let end = near_end * (1.0 - CROSSFADE);
    VisibilityRange {
        start_margin: 0.0..0.0,
        end_margin: end..end,
        use_aabb: false,
    }
}

/// Steps to each doubling of a plant's detail distances.
const RANGE_STEPS: f32 = 8.0;

/// A detail distance on a fixed ladder (steps of about 9%). Every plant
/// has its own size, and Bevy keeps a slot for every distinct
/// `VisibilityRange` it has ever seen, 65,535 at most and never freed:
/// distances straight from the size filled them as plants streamed in,
/// and then the ground, the grass and the water were no longer drawn.
fn snap(distance: f32) -> f32 {
    (((distance.max(0.01)).log2() * RANGE_STEPS).round() / RANGE_STEPS).exp2()
}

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
        let (near_end, mesh_end) = (snap(near_end.min(0.5 * mesh_end)), snap(mesh_end));

        // The file's meshes, or for a file still being read the note that
        // gets a level its mesh when it has been.
        let model = self.models.of(&path, &self.asset_server);
        let ready = self.models.models[model].levels.clone();
        let dress = |entity: &mut EntityCommands, level: usize, part: usize| match &ready {
            Some(levels) => {
                if let Some(mesh) = &levels[level][part] {
                    entity.insert(Mesh3d(mesh.clone()));
                }
            }
            None => {
                entity.insert(AwaitsMesh { model, level, part });
            }
        };
        // What a level has before its mesh.
        let unmeshed = || (Transform::default(), Visibility::default());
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

        // The reduced mesh casts for the full one.
        let stand_in = height >= STAND_IN_HEIGHT;
        let root = commands
            .spawn((Name::new(stem), Plant, transform, Visibility::default()))
            .with_children(|plant| {
                for (mesh, range) in levels {
                    let silent = shadows_off() || (stand_in && mesh == 0);
                    let mut limbs =
                        plant.spawn((unmeshed(), MeshMaterial3d(bark.clone()), range.clone()));
                    dress(&mut limbs, mesh, 0);
                    if silent {
                        limbs.insert(NotShadowCaster);
                    }
                    let mut crown = plant.spawn((
                        unmeshed(),
                        MeshMaterial3d(leaves.clone()),
                        TransmittedShadowReceiver,
                        range,
                    ));
                    dress(&mut crown, mesh, 1);
                    // Rain stops under a crown: its leaves go into the
                    // cover map, cut to their outlines (so a bare crown
                    // shelters nothing).
                    if height >= SHELTER_HEIGHT {
                        crown.insert(RainCover);
                    }
                    if silent {
                        crown.insert(NotShadowCaster);
                    }
                }
                if stand_in && !shadows_off() {
                    // Seen by the lights alone, and only while the full
                    // mesh is what the camera sees.
                    for (part, material) in [(0, &bark), (1, &leaves)] {
                        let mut caster = plant.spawn((
                            unmeshed(),
                            MeshMaterial3d(material.clone()),
                            RenderLayers::layer(SHADOW_ONLY_LAYER),
                            stand_in_range(near_end),
                        ));
                        dress(&mut caster, 1, part);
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
                    // The card casts on every tier, so that a tree's shadow
                    // is there before its mesh is, and only into the
                    // cascades its shadow can be read in (handoff 08f).
                    if shadows_off() {
                        far.insert(NotShadowCaster);
                    } else {
                        far.insert(FarCaster {
                            height: extent.top * scale,
                        });
                    }
                }
            })
            .id();
        Some(root)
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<ImpostorCache>()
        .init_resource::<PlantModels>()
        .add_systems(Update, give_meshes);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reduced mesh that casts for the full one stops casting exactly
    /// where the reduced mesh that is drawn starts: no gap in the shadow
    /// and no plant drawn into the shadow maps twice.
    #[test]
    fn the_stand_in_casts_until_the_reduced_mesh_does() {
        let near_end = 12.0;
        let stand_in = stand_in_range(near_end);
        let reduced = range(near_end, 50.0, false, false);
        assert_eq!(stand_in.start_margin, 0.0..0.0);
        assert_eq!(stand_in.end_margin.end, reduced.start_margin.start);
        assert_eq!(stand_in.end_margin.start, stand_in.end_margin.end);
    }

    /// Plants of every size share a few distances: Bevy's table of
    /// ranges has 65,535 slots and never frees one.
    #[test]
    fn plants_of_every_size_share_few_ranges() {
        let mut seen = std::collections::HashSet::new();
        for step in 0..100_000 {
            let distance = 1.0 + step as f32 * 0.02;
            let snapped = snap(distance);
            assert!((snapped / distance - 1.0).abs() < 0.05, "{distance}");
            assert!(snap(distance + 0.02) >= snapped);
            seen.insert(snapped.to_bits());
        }
        assert!(seen.len() < 100, "{} distances", seen.len());
    }
}
