/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Scripted placement, for captures and films:
//!
//! `WORMWOOD_VEHICLES=<vehicle>:<finish>:<x>,<z>,<yaw>[:<level>][;...]`
//! puts vehicles on the terrain when play begins: world X and Z in metres,
//! yaw in degrees (0 faces north, -Z; positive turns left), and optionally
//! a detail level to hold. A vehicle that drives is parked with its
//! handbrake on. A broken entry stops the game with the reason:
//! a capture of the wrong scene is worse than none.

use bevy::prelude::*;

use crate::world::terrain::Heightmap;

use super::super::{Definitions, VehicleControls, VehicleLod, vehicle};

const VARIABLE: &str = "WORMWOOD_VEHICLES";

/// One entry of the variable.
#[derive(Debug, PartialEq)]
struct Placement {
    vehicle: String,
    finish: String,
    x: f32,
    z: f32,
    yaw: f32,
    level: Option<usize>,
}

fn parse(text: &str) -> Result<Vec<Placement>, String> {
    text.split(';')
        .filter(|entry| !entry.trim().is_empty())
        .map(|entry| {
            let fields: Vec<&str> = entry.trim().split(':').collect();
            let [vehicle, finish, at, rest @ ..] = fields.as_slice() else {
                return Err(format!("{entry:?}: want <vehicle>:<finish>:<x>,<z>,<yaw>"));
            };
            let numbers: Vec<f32> = at
                .split(',')
                .map(|number| number.trim().parse::<f32>())
                .collect::<Result<_, _>>()
                .map_err(|error| format!("{entry:?}: {error}"))?;
            let [x, z, yaw] = numbers.as_slice() else {
                return Err(format!("{entry:?}: want three numbers, x, z and yaw"));
            };
            let level = match rest {
                [] => None,
                [level] => Some(
                    level
                        .parse::<usize>()
                        .map_err(|error| format!("{entry:?}: level: {error}"))?,
                ),
                _ => return Err(format!("{entry:?}: too many fields")),
            };
            Ok(Placement {
                vehicle: (*vehicle).to_owned(),
                finish: (*finish).to_owned(),
                x: *x,
                z: *z,
                yaw: *yaw,
                level,
            })
        })
        .collect()
}

pub(super) fn build(app: &mut App) {
    let Ok(text) = std::env::var(VARIABLE) else {
        return;
    };
    let placements = parse(&text).unwrap_or_else(|reason| panic!("{VARIABLE}: {reason}"));
    app.add_systems(
        Update,
        (move |mut commands: Commands,
               defs: Res<Definitions>,
               heightmap: Res<Heightmap>,
               mut done: Local<bool>| {
            if std::mem::replace(&mut *done, true) {
                return;
            }
            for placement in &placements {
                let def = defs
                    .find(&placement.vehicle)
                    .unwrap_or_else(|| panic!("{VARIABLE}: no vehicle {}", placement.vehicle));
                let definition = defs.get(def);
                let finish = definition.finish(&placement.finish).unwrap_or_else(|| {
                    panic!(
                        "{VARIABLE}: {} has no finish {}",
                        placement.vehicle, placement.finish
                    )
                });
                let ground = heightmap.height_at(placement.x, placement.z);
                let at = Transform::from_xyz(placement.x, ground, placement.z)
                    .with_rotation(Quat::from_rotation_y(placement.yaw.to_radians()));
                let mut spawned = commands.spawn(vehicle(&defs, def, finish, at));
                if let Some(level) = placement.level {
                    let mut lod = VehicleLod::new(definition.levels());
                    lod.forced = Some(level.min(definition.levels() - 1));
                    spawned.insert(lod);
                }
                // Parked: one that drives stands with its handbrake on,
                // so that it is where the script put it when the film
                // begins.
                let placed = spawned.id();
                commands.queue(move |world: &mut World| {
                    if let Some(mut controls) = world.get_mut::<VehicleControls>(placed) {
                        controls.handbrake = true;
                    }
                });
            }
        })
        .run_if(resource_exists::<Heightmap>),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_parse() {
        let placements =
            parse("uaz469:weathered:5,-8,30; uaz469_wreck:rusted:0,12.5,-90:2").unwrap();
        assert_eq!(placements.len(), 2);
        assert_eq!(placements[0].finish, "weathered");
        assert_eq!(
            (placements[0].x, placements[0].z, placements[0].yaw),
            (5.0, -8.0, 30.0)
        );
        assert_eq!(placements[0].level, None);
        assert_eq!(placements[1].vehicle, "uaz469_wreck");
        assert_eq!(placements[1].level, Some(2));
    }

    #[test]
    fn broken_entries_say_why() {
        assert!(parse("uaz469:weathered").is_err());
        assert!(parse("uaz469:weathered:1,2").is_err());
        assert!(parse("uaz469:weathered:1,2,x").is_err());
        assert!(parse("uaz469:weathered:1,2,3:near").is_err());
    }
}
