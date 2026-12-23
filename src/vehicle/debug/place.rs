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
//! a detail level to hold. A vehicle is set square to the ground under its
//! wheels, and one that drives is parked with its handbrake on from its
//! first step, so that it stays where it was put (handoff V5: set level
//! over a slope with the handbrake put on a moment later, it slid 9 m
//! down the meadow). A broken entry stops the game with the reason: a
//! capture of the wrong scene is worse than none.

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

/// Where a vehicle put at `at` (world X and Z) and turned `yaw` radians
/// stands square to the ground: its origin on the plane through the
/// ground under its wheels (`centres`, in its own frame), its vertical
/// along that plane's normal. Without wheels it stands level.
fn stand_on(height: impl Fn(f32, f32) -> f32, centres: &[Vec3], at: Vec2, yaw: f32) -> Transform {
    let turned = Quat::from_rotation_y(yaw);
    let level = Transform::from_xyz(at.x, height(at.x, at.y), at.y).with_rotation(turned);
    // The plane y = a + b x + c z nearest the ground under the wheels, in
    // the turned frame.
    let (mut sums, mut moments) = (Mat3::ZERO, Vec3::ZERO);
    for centre in centres {
        let under = level.transform_point(Vec3::new(centre.x, 0.0, centre.z));
        let row = Vec3::new(1.0, centre.x, centre.z);
        sums += Mat3::from_cols(row * row.x, row * row.y, row * row.z);
        moments += row * height(under.x, under.z);
    }
    if sums.determinant().abs() < 1e-6 {
        return level;
    }
    let plane = sums.inverse() * moments;
    let normal = Vec3::new(-plane.y, 1.0, -plane.z).normalize();
    Transform::from_xyz(at.x, plane.x, at.y)
        .with_rotation(turned * Quat::from_rotation_arc(Vec3::Y, normal))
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
                let at = stand_on(
                    |x, z| heightmap.height_at(x, z),
                    &definition.rig.wheel_centres,
                    Vec2::new(placement.x, placement.z),
                    placement.yaw.to_radians(),
                );
                let mut spawned = commands.spawn(vehicle(&defs, def, finish, at));
                if let Some(level) = placement.level {
                    let mut lod = VehicleLod::new(definition.levels());
                    lod.forced = Some(level.min(definition.levels() - 1));
                    spawned.insert(lod);
                }
                // Parked: one that drives stands with its handbrake on,
                // so that it is where the script put it when the film
                // begins.
                if definition.chassis.is_some() {
                    spawned.insert(VehicleControls {
                        handbrake: true,
                        ..default()
                    });
                }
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

    /// On a slope every wheel's foot is on the ground, and the vehicle
    /// faces the way it was turned.
    #[test]
    fn stands_square_to_a_slope() {
        // Falling 10 degrees towards +X and rising 5 towards -Z.
        let (across, along) = (10f32.to_radians().tan(), 5f32.to_radians().tan());
        let height = |x: f32, z: f32| 3.0 - across * x - along * z;
        let centres = [
            Vec3::new(-0.721, 0.395, -1.19),
            Vec3::new(0.721, 0.395, -1.19),
            Vec3::new(-0.721, 0.395, 1.19),
            Vec3::new(0.721, 0.395, 1.19),
        ];
        for yaw in [0.0f32, 40.0, 135.0, -90.0] {
            let at = stand_on(height, &centres, Vec2::new(12.0, -7.0), yaw.to_radians());
            for centre in centres {
                let foot = at.transform_point(Vec3::new(centre.x, 0.0, centre.z));
                assert!(
                    (foot.y - height(foot.x, foot.z)).abs() < 1e-3,
                    "yaw {yaw}: a wheel stands {} m off the ground",
                    foot.y - height(foot.x, foot.z)
                );
            }
            let ahead = at.rotation * Vec3::NEG_Z;
            let wanted = Quat::from_rotation_y(yaw.to_radians()) * Vec3::NEG_Z;
            assert!(ahead.xz().normalize().dot(wanted.xz()) > 0.999, "yaw {yaw}");
            assert!((at.translation.xz() - Vec2::new(12.0, -7.0)).length() < 1e-5);
        }
        // Nothing to stand on: level.
        let at = stand_on(height, &[], Vec2::ZERO, 0.0);
        assert_eq!(at.rotation, Quat::IDENTITY);
    }

    #[test]
    fn broken_entries_say_why() {
        assert!(parse("uaz469:weathered").is_err());
        assert!(parse("uaz469:weathered:1,2").is_err());
        assert!(parse("uaz469:weathered:1,2,x").is_err());
        assert!(parse("uaz469:weathered:1,2,3:near").is_err());
    }
}
