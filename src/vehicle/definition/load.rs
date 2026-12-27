/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Reads the definitions: every `.ron` file in `assets/data/vehicles/`,
//! one vehicle each, in the order of their file names. They are part of
//! the game: a missing folder, a broken file or a node the model does not
//! have stops the start with the reason.

use crate::core::tiered_textures::on_disk;

use super::{BodyKind, Definitions, Model, VehicleDef};
use crate::vehicle::dash::DashRig;

/// The folder of definition files, under `assets/`.
const VEHICLES_FOLDER: &str = "data/vehicles";

impl Definitions {
    pub fn load() -> Self {
        let folder = on_disk(VEHICLES_FOLDER);
        let mut files: Vec<_> = std::fs::read_dir(&folder)
            .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|extension| extension == "ron"))
            .collect();
        files.sort();
        let mut defs: Vec<VehicleDef> = Vec::new();
        for path in files {
            let from = path.display().to_string();
            let text =
                std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{from}: {error}"));
            let mut def = parse(&text, &from);
            def.source = path.clone();
            assert!(
                defs.iter().all(|other| other.id != def.id),
                "{from}: {} is defined twice",
                def.id
            );
            read_models(&mut def, |asset| {
                let file = on_disk(asset);
                std::fs::read_to_string(&file)
                    .unwrap_or_else(|error| panic!("{from}: {}: {error}", file.display()))
            });
            if let Err(reason) = check(&def) {
                panic!("{from}: {reason}");
            }
            def.index_nodes();
            defs.push(def);
        }
        Self(defs)
    }
}

pub(super) fn parse(text: &str, from: &str) -> VehicleDef {
    ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"))
}

/// Reads the first finish's model at every level (the finishes of a level
/// share their nodes and geometry) and checks the other finishes' files
/// are there. `read` hands back the text of an asset path.
pub(super) fn read_models(def: &mut VehicleDef, read: impl Fn(&str) -> String) {
    let id = def.id.clone();
    let models: Vec<Model> = def
        .finishes
        .first()
        .map(|finish| finish.levels.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|level| {
            Model::parse(&read(level)).unwrap_or_else(|reason| panic!("{id}: {level}: {reason}"))
        })
        .collect();
    for finish in def.finishes.iter().skip(1) {
        for level in &finish.levels {
            assert!(
                on_disk(level).is_file(),
                "{id}: finish {} names {level}, which is missing",
                finish.id
            );
        }
    }
    def.triangles = models.iter().map(|model| model.triangles).collect();
    // The wheels are posed at every level: each must have them.
    for (level, model) in models.iter().enumerate().skip(1) {
        for wheel in &def.wheels.nodes {
            assert!(
                model.has(&wheel.node),
                "{id}: level {level} has no node {} (wheel)",
                wheel.node
            );
        }
    }
    def.model = models.into_iter().next().unwrap_or_default();
}

/// What must hold of a definition and its full-detail model.
pub(super) fn check(def: &VehicleDef) -> Result<(), String> {
    let id = &def.id;
    if def.finishes.is_empty() {
        return Err(format!("{id} has no finish"));
    }
    for finish in &def.finishes {
        if finish.levels.len() != def.levels() {
            return Err(format!(
                "{id}: finish {} has {} levels for {} distances",
                finish.id,
                finish.levels.len(),
                def.level_distances.len()
            ));
        }
        if finish.textures.is_empty() {
            return Err(format!("{id}: finish {} has no texture folder", finish.id));
        }
    }
    if !def.level_distances.is_sorted() || def.level_distances.iter().any(|&d| d <= 0.0) {
        return Err(format!("{id}: level distances must rise from above zero"));
    }
    if def.shadows.len() > def.levels() {
        return Err(format!("{id}: more `shadows` entries than levels"));
    }
    if def.mass_kg <= 0.0 || def.inertia().min_element() <= 0.0 {
        return Err(format!("{id} needs a mass and an inertia box"));
    }
    for (name, kind) in def.named_nodes() {
        if !def.model.has(name) {
            return Err(format!("{id}: the model has no node {name} ({kind})"));
        }
    }
    for name in &def.collision {
        let node = def.model.index(name).unwrap_or_default();
        if def.model.nodes[node].shape.is_none() {
            return Err(format!("{id}: node {name} holds no collision shape"));
        }
    }
    if def.options.len() > u32::BITS as usize {
        return Err(format!("{id} has more options than a spawn can name"));
    }
    for option in &def.options {
        for name in &option.nodes {
            if !def.model.has(name) {
                return Err(format!("{id}: the model has no node {name} (option)"));
            }
        }
        for name in &option.collision {
            if !def.collision.contains(name) {
                return Err(format!(
                    "{id}: option {} names {name}, which is no collision shape",
                    option.id
                ));
            }
        }
        if option
            .baked_from
            .is_some_and(|level| level == 0 || level >= def.levels())
        {
            return Err(format!(
                "{id}: option {} is baked from a level it has not",
                option.id
            ));
        }
    }
    for part in &def.parts {
        if part.range.0 > part.range.1 {
            return Err(format!("{id}: part {} has its range backwards", part.node));
        }
    }
    for clip in &def.clips {
        if !def.model.clips.contains(clip) {
            return Err(format!("{id}: the model has no clip {clip}"));
        }
    }
    def.access_rig()
        .map_err(|reason| format!("{id}: {reason}"))?;
    def.fittings_rig()
        .map_err(|reason| format!("{id}: {reason}"))?;
    def.cargo_rig()
        .map_err(|reason| format!("{id}: {reason}"))?;
    def.check_audio()
        .map_err(|reason| format!("{id}: {reason}"))?;
    def.check_effects()
        .map_err(|reason| format!("{id}: {reason}"))?;
    match (def.body, &def.chassis) {
        (BodyKind::Dynamic, None) if !def.wheels.nodes.is_empty() => {
            return Err(format!("{id}: a dynamic body on wheels needs `chassis`"));
        }
        (_, Some(chassis)) => {
            if def.wheels.radius <= 0.0 || def.wheels.width <= 0.0 {
                return Err(format!("{id}: `chassis` needs a wheel radius and width"));
            }
            chassis
                .check(def.wheels.nodes.len())
                .map_err(|reason| format!("{id}: chassis: {reason}"))?;
            if !def
                .parts
                .iter()
                .any(|part| part.node == chassis.steering.wheel_part)
            {
                return Err(format!(
                    "{id}: no part {} for the steering wheel",
                    chassis.steering.wheel_part
                ));
            }
            DashRig::find(def, &chassis.dash).map_err(|reason| format!("{id}: {reason}"))?;
            super::controls::ControlsRig::find(def, &chassis.controls)
                .map_err(|reason| format!("{id}: {reason}"))?;
        }
        _ => {}
    }
    if let Some(wear) = &def.wear {
        wear.check().map_err(|reason| format!("{id}: {reason}"))?;
        if def.fittings.is_none() || def.chassis.is_none() {
            return Err(format!("{id}: `wear` needs `fittings` and `chassis`"));
        }
    }
    Ok(())
}
