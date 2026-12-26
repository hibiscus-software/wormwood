/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! **Temporary crossings of the first slice. Handoff B6 builds the real
//! bridges and deletes this module** (and its line in `world/mod.rs`);
//! nothing else refers to it.
//!
//! Until then the roads must be passable, so the gaps the road data
//! leaves over water are closed with plain boxes that are plainly
//! stand-ins:
//!
//! - the Tysna bridge: a flat slab on four piers where `tysna_bridge`
//!   runs, its top at the deck level the roads were graded to;
//! - two decks of planks over the Mill brook, where the Kalynivka track
//!   and the ford path cross it.
//!
//! Each has a collider on the terrain's layer and says what it is for
//! grip and sound: the slab tarmac, the planks gravel (there is no
//! timber surface yet).

use avian3d::prelude::*;
use bevy::prelude::*;

use super::{
    map::{MapDef, Road},
    terrain::{Surface, SurfaceTag},
};
use crate::{app::AppState, physics::GameLayer};

/// The map these crossings belong to.
const MAP: &str = "slice01";

/// The bridge's road, the width of its slab and its thickness, metres.
const BRIDGE_ROAD: &str = "tysna_bridge";
const BRIDGE_WIDTH: f32 = 9.0;
const SLAB: f32 = 0.8;
/// How far the slab reaches into the abutment at each end, metres.
const SLAB_BEARING: f32 = 1.0;
/// The piers: how many, their size across the river and along it, and
/// how far below the river's surface (Y = 0) they stand, metres.
const PIERS: usize = 4;
const PIER_SIZE: Vec2 = Vec2::new(7.0, 1.2);
const PIER_FOOT: f32 = -6.0;

/// A deck of planks: the road it carries, about where (the map's XZ), and
/// its width, metres.
const DECKS: [(&str, Vec2, f32); 2] = [
    ("kalynivka_track", Vec2::new(-112.0, -265.0), 4.0),
    ("ford_path_south", Vec2::new(-27.0, -452.0), 1.5),
];
/// A deck is found within this distance of where it should be, metres.
const DECK_SEARCH: f32 = 15.0;
/// Thickness of a deck, how far it lies above the ground at its ends and
/// how far it reaches onto the bank at each end, metres.
const PLANKS: f32 = 0.15;
const DECK_LIFT: f32 = 0.06;
const DECK_BEARING: f32 = 0.3;

/// A box from one end of a crossing to the other.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    /// The middles of its two ends, on its top face.
    pub from: Vec3,
    pub to: Vec3,
    pub width: f32,
    pub thickness: f32,
}

impl Span {
    fn length(&self) -> f32 {
        self.from.distance(self.to)
    }

    /// Where the middle of the box stands, facing along the span.
    fn transform(&self) -> Transform {
        let along = (self.to - self.from).normalize();
        let top = 0.5 * (self.from + self.to);
        let up = Vec3::Y.reject_from_normalized(along).normalize();
        Transform::from_translation(top - up * (0.5 * self.thickness)).looking_to(along, up)
    }

    fn size(&self) -> Vec3 {
        Vec3::new(self.width, self.thickness, self.length())
    }
}

/// The run of a road's points without a surface that lies nearest
/// `near`: the last point before it and the first after it.
fn gap_near(road: &Road, near: Vec2) -> Option<(Vec3, Vec3)> {
    road.gaps()
        .into_iter()
        .map(|(first, last)| {
            let from = road.points[first.saturating_sub(1)].at;
            let to = road.points[(last + 1).min(road.points.len() - 1)].at;
            (from, to)
        })
        .min_by(|a, b| {
            let distance = |ends: &(Vec3, Vec3)| (0.5 * (ends.0 + ends.1)).xz().distance(near);
            distance(a).total_cmp(&distance(b))
        })
        .filter(|(from, to)| (0.5 * (*from + *to)).xz().distance(near) < DECK_SEARCH)
}

/// The slab of the bridge: over the whole of the bridge's road, and
/// [`SLAB_BEARING`] into the abutment at either end.
pub fn bridge_slab(map: &MapDef) -> Option<Span> {
    let road = map.roads.named(BRIDGE_ROAD)?;
    let (from, to) = (road.points.first()?.at, road.points.last()?.at);
    let along = (to - from).normalize();
    Some(Span {
        from: from - along * SLAB_BEARING,
        to: to + along * SLAB_BEARING,
        width: BRIDGE_WIDTH,
        thickness: SLAB,
    })
}

/// Where the bridge's piers stand in the river (world XZ), with half
/// their length (across the road) and half their thickness, metres. The
/// water breaks behind them.
pub fn bridge_piers(map: &MapDef) -> Vec<(Vec2, f32, f32)> {
    let Some(slab) = bridge_slab(map) else {
        return Vec::new();
    };
    (0..PIERS)
        .map(|i| {
            let t = (i as f32 + 0.5) / PIERS as f32;
            (
                slab.from.lerp(slab.to, t).xz(),
                0.5 * PIER_SIZE.x,
                0.5 * PIER_SIZE.y,
            )
        })
        .collect()
}

/// The plank decks over the brook.
pub fn plank_decks(map: &MapDef) -> Vec<Span> {
    DECKS
        .iter()
        .filter_map(|(name, near, width)| {
            let (from, to) = gap_near(map.roads.named(name)?, map.place(*near))?;
            let along = (to - from).with_y(0.0).normalize();
            let lift = Vec3::Y * DECK_LIFT;
            Some(Span {
                from: from - along * DECK_BEARING + lift,
                to: to + along * DECK_BEARING + lift,
                width: *width,
                thickness: PLANKS,
            })
        })
        .collect()
}

/// A temporary crossing's part.
#[derive(Component, Debug)]
pub struct TemporaryCrossing;

fn spawn_crossings(
    mut commands: Commands,
    map: Option<Res<MapDef>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Some(map) = map.filter(|map| map.name == MAP) else {
        return;
    };
    // Flat, untextured: nobody should take these for the real thing.
    let concrete = materials.add(StandardMaterial {
        base_color: Color::srgb(0.44, 0.44, 0.42),
        perceptual_roughness: 0.9,
        ..default()
    });
    let timber = materials.add(StandardMaterial {
        base_color: Color::srgb(0.33, 0.27, 0.2),
        perceptual_roughness: 0.85,
        ..default()
    });
    let mut span = |name: &str, span: Span, material: &Handle<StandardMaterial>, surface| {
        let size = span.size();
        commands.spawn((
            TemporaryCrossing,
            Name::new(name.to_owned()),
            Mesh3d(meshes.add(Cuboid::new(size.x, size.y, size.z))),
            MeshMaterial3d(material.clone()),
            RigidBody::Static,
            Collider::cuboid(size.x, size.y, size.z),
            GameLayer::terrain(),
            SurfaceTag(surface),
            span.transform(),
        ));
    };

    if let Some(slab) = bridge_slab(&map) {
        span("Temporary bridge slab", slab, &concrete, Surface::Tarmac);
        // The piers, evenly under the slab, across the road.
        let along = (slab.to - slab.from).normalize();
        let under = slab.from.y - SLAB;
        for i in 0..PIERS {
            let t = (i as f32 + 0.5) / PIERS as f32;
            let foot = slab.from.lerp(slab.to, t).with_y(PIER_FOOT);
            let pier = Span {
                from: foot - along * (0.5 * PIER_SIZE.y) + Vec3::Y * (under - PIER_FOOT),
                to: foot + along * (0.5 * PIER_SIZE.y) + Vec3::Y * (under - PIER_FOOT),
                width: PIER_SIZE.x,
                thickness: under - PIER_FOOT,
            };
            span("Temporary bridge pier", pier, &concrete, Surface::Tarmac);
        }
    }
    for deck in plank_decks(&map) {
        span("Temporary plank deck", deck, &timber, Surface::Gravel);
    }
}

pub(super) struct CrossingsPlugin;

impl Plugin for CrossingsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(AppState::InGame), spawn_crossings);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::map::tests::slice01;

    /// The slab is where the handoff puts it, and the decks close the two
    /// gaps over the brook from bank to bank.
    #[test]
    fn the_crossings_close_the_gaps_in_the_roads() {
        let (map, heightmap) = slice01();
        let slab = bridge_slab(map).unwrap();
        let moved = Vec3::new(map.offset.x, 0.0, map.offset.y);
        assert!(
            slab.from.distance(Vec3::new(300.0, 7.0, -571.0) + moved) < 0.01,
            "{slab:?}"
        );
        assert!(
            slab.to.distance(Vec3::new(300.0, 7.0, -489.0) + moved) < 0.01,
            "{slab:?}"
        );
        assert!(
            slab.transform()
                .translation
                .distance(Vec3::new(300.0, 6.6, -530.0) + moved)
                < 1e-3
        );
        // Its ends rest on the abutments, level with the road on them.
        for end in [slab.from, slab.to] {
            let step = (heightmap.height_at(end.x, end.z) - end.y).abs();
            assert!(step < 0.03, "a step of {step} m at {end}");
        }

        let decks = plank_decks(map);
        assert_eq!(decks.len(), 2);
        assert_eq!((decks[0].width, decks[1].width), (4.0, 1.5));
        for deck in decks {
            assert!((4.0..20.0).contains(&deck.length()), "{deck:?}");
            // Each end is flush with the track where its surface stops, a
            // bearing's length in from the end, and runs into the bank
            // beyond.
            let along = (deck.to - deck.from).with_y(0.0).normalize() * DECK_BEARING;
            for on_track in [deck.from + along, deck.to - along] {
                let above = on_track.y - heightmap.height_at(on_track.x, on_track.z);
                assert!(
                    (0.0..0.15).contains(&above),
                    "{deck:?}: {above} m above the track"
                );
            }
            // And it spans water.
            let middle = 0.5 * (deck.from + deck.to);
            assert!(heightmap.height_at(middle.x, middle.z) < middle.y - 0.2);
        }
    }
}
