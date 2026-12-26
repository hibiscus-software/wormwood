/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Tracers (handoff W4): a bullet of a tracer load is drawn as a streak
//! of its colour from where it lights to where it has burnt out. The
//! streak is as long as the bullet goes in a moment (`tracer.streak_s`),
//! which is what an eye or a shutter makes of it.

use std::collections::HashMap;

use bevy::prelude::*;

use super::{Rules, world::Bullets};

/// The streak of one bullet.
#[derive(Component)]
struct Streak(u32);

/// The streaks' shape and their materials by colour.
#[derive(Resource, Default)]
struct Looks {
    mesh: Option<Handle<Mesh>>,
    colours: HashMap<[u32; 3], Handle<StandardMaterial>>,
}

/// Where a streak is: its middle, its length and the way it lies. None
/// while the bullet has not lit or has burnt out.
pub fn streak(
    at: Vec3,
    velocity: Vec3,
    travelled: f32,
    (from, to): (f32, f32),
    streak_s: f32,
) -> Option<(Vec3, f32, Vec3)> {
    if travelled < from || travelled > to {
        return None;
    }
    let way = velocity.try_normalize()?;
    // No longer than it has burnt.
    let length = (velocity.length() * streak_s)
        .min(travelled - from)
        .max(0.05);
    Some((at - way * (0.5 * length), length, way))
}

fn draw(
    mut commands: Commands,
    (time, rules, bullets): (Res<Time<Fixed>>, Res<Rules>, Res<Bullets>),
    mut looks: ResMut<Looks>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut streaks: Query<(Entity, &Streak, &mut Transform, &mut Visibility)>,
) {
    // Between two steps a bullet is where it is going.
    let ahead = time.overstep().as_secs_f32();
    let rules = &rules.tracer;
    let mut drawn: Vec<u32> = Vec::new();
    for (entity, streak_of, mut placed, mut shown) in &mut streaks {
        let Some(shot) = bullets.flying().find(|shot| shot.id == streak_of.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        drawn.push(shot.id);
        let lit = shot.round.tracer.and_then(|tracer| {
            let moved = shot.velocity * ahead;
            streak(
                shot.at + moved,
                shot.velocity,
                shot.travelled + moved.length(),
                (tracer.from_m, tracer.to_m),
                rules.streak_s,
            )
        });
        match lit {
            Some((middle, length, way)) => {
                *placed = Transform {
                    translation: middle,
                    rotation: Quat::from_rotation_arc(Vec3::Y, way),
                    scale: Vec3::new(rules.radius_m, length, rules.radius_m),
                };
                *shown = Visibility::Inherited;
            }
            None => *shown = Visibility::Hidden,
        }
    }
    for shot in bullets.flying() {
        let Some(tracer) = shot.round.tracer else {
            continue;
        };
        if drawn.contains(&shot.id) {
            continue;
        }
        let mesh = looks
            .mesh
            .get_or_insert_with(|| meshes.add(Cylinder::new(1.0, 1.0)))
            .clone();
        let (r, g, b) = tracer.colour;
        let material = looks
            .colours
            .entry([r.to_bits(), g.to_bits(), b.to_bits()])
            .or_insert_with(|| {
                let bright = rules.brightness;
                materials.add(StandardMaterial {
                    base_color: Color::linear_rgb(r * bright, g * bright, b * bright),
                    unlit: true,
                    ..default()
                })
            })
            .clone();
        commands.spawn((
            Streak(shot.id),
            Name::new("Tracer"),
            Mesh3d(mesh),
            MeshMaterial3d(material),
            bevy::light::NotShadowCaster,
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Looks>().add_systems(Update, draw);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tracer is dark until it lights and after it has burnt out, and
    /// its streak lies behind the bullet, no longer than it has burnt.
    #[test]
    fn a_tracer_burns_between_its_distances() {
        let burn = (70.0, 800.0);
        let velocity = Vec3::NEG_Z * 800.0;
        let at = |travelled: f32| streak(Vec3::NEG_Z * travelled, velocity, travelled, burn, 0.012);
        assert_eq!(at(10.0), None);
        assert_eq!(at(69.9), None);
        assert_eq!(at(800.1), None);
        let (middle, length, way) = at(400.0).unwrap();
        assert!((length - 9.6).abs() < 1e-3);
        assert!((middle.z + 400.0 - 4.8).abs() < 1e-3);
        assert_eq!(way, Vec3::NEG_Z);
        // Just lit: only as long as it has burnt.
        let (_, length, _) = at(72.0).unwrap();
        assert!((length - 2.0).abs() < 1e-3);
    }
}
