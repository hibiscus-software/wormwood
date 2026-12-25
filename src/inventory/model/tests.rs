/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The assembled model checked in numbers: where the parts sit, the box
//! the whole fills, and how its moving parts move. These stand in for
//! looking at it (the models are LFS files: without them the tests that
//! need them say so and pass).

use bevy::prelude::*;

use super::*;
use crate::inventory::{
    defs::{Motion, StateDef},
    fitting::{Builds, assemble, parts},
    instance::Location,
};

struct Bench {
    defs: Definitions,
    items: Items,
}

impl Bench {
    /// The shipped data with a build made, or nothing where the models
    /// are not on disk.
    fn with(build: &str) -> Option<(Self, ItemId)> {
        let defs = Definitions::from_repository();
        let missing = defs
            .iter()
            .filter(|(_, def)| def.assembles() && defs.rig_of(def).is_none())
            .count();
        if missing > 0 {
            eprintln!("skipped: {missing} weapon models are not on disk (git lfs pull)");
            return None;
        }
        let builds = Builds::from_repository(&defs);
        let build = builds.0.iter().find(|b| b.name == build).unwrap();
        let mut items = Items::default();
        let root = assemble(&mut items, &defs, build, Location::World);
        Some((Self { defs, items }, root))
    }

    fn spec(&self, root: ItemId) -> Spec {
        Spec::of(&self.items, &self.defs, root)
    }

    fn index(&self, spec: &Spec, id: &str) -> usize {
        let def = self.defs.find(id).unwrap();
        spec.parts.iter().position(|part| part.def == def).unwrap()
    }

    fn set(&mut self, root: ItemId, id: &str, state: &str, value: u8) {
        let def = self.defs.find(id).unwrap();
        let part = parts(&self.items, &self.defs, root)
            .into_iter()
            .find(|part| self.items.get(*part).unwrap().def == def)
            .unwrap();
        let state = usize::from(self.defs.get(def).state(state).unwrap());
        self.items.get_mut(part).unwrap().states[state] = value;
    }
}

/// The default rifle is a rifle: muzzle forward of the stock, about 86 cm
/// long unfolded, and no wider than its parts. Folded it is shorter by
/// most of the stock and wider by it.
#[test]
fn the_default_build_is_the_size_of_a_rifle() {
    let Some((mut bench, rifle)) = Bench::with("BRN-180 default") else {
        return;
    };
    let open = bench.spec(rifle).bounds(&bench.defs).unwrap();
    let size = open.size();
    assert!((0.80..0.90).contains(&size.z), "length {size}");
    assert!((0.22..0.33).contains(&size.y), "height {size}");
    assert!(size.x < 0.09, "width {size}");
    // -Z is the muzzle: the compensator ends the rifle forward, the
    // butt pad behind.
    assert!(
        (open.min.z + 0.5044).abs() < 0.002,
        "muzzle at {}",
        open.min.z
    );
    assert!(open.max.z > 0.25, "butt at {}", open.max.z);

    bench.set(rifle, "MOD_STOCKADPT_SIG_1913_LPT", "hinge", 1);
    let folded = bench.spec(rifle).bounds(&bench.defs).unwrap();
    assert!(
        folded.size().z < size.z - 0.12,
        "folded {} against {}",
        folded.size().z,
        size.z
    );
    assert!(folded.min.x < open.min.x - 0.03, "it folds to the left");
    assert_eq!(folded.min.z, open.min.z, "the muzzle stays where it is");
}

/// Parts sit where the manifests put them, and what rides on a socket
/// follows the node it is on.
#[test]
fn parts_sit_where_the_data_says() {
    let Some((mut bench, rifle)) = Bench::with("BRN-180 full") else {
        return;
    };
    let spec = bench.spec(rifle);
    let places = spec.places(&bench.defs);
    let at = |id: &str| Vec3::from(places[bench.index(&spec, id)].at.translation);
    assert!(at("WPN_AR_BRN180").length() < 1e-6);
    let barrel = at("MOD_BARREL_BRN180_556_13P9IN");
    assert!(barrel.distance(Vec3::new(0.00107052, 0.0715863, -0.26152281)) < 1e-6);
    // The stock is on the adapter's socket (under its hinge), the pad on
    // the stock's.
    let adapter = at("MOD_STOCKADPT_SIG_1913_LPT");
    let stock = at("MOD_STOCK_MAGPUL_CTR");
    let socket = Vec3::new(0.0024, -0.0835, 0.0517);
    assert!(stock.distance(adapter + socket) < 2e-4, "{stock}");
    let pad = at("MOD_BUTTPAD_MAGPUL_CTR");
    assert!(pad.z > stock.z + 0.07, "the pad is behind the stock");

    // The muzzle device hides the barrel's thread protector, and the
    // deepest part that offers a contact is the one that has it.
    let barrel_index = bench.index(&spec, "MOD_BARREL_BRN180_556_13P9IN");
    let rig = bench
        .defs
        .rig_of(bench.defs.get(spec.parts[barrel_index].def))
        .unwrap();
    assert_eq!(
        places[barrel_index].hidden,
        [rig.node("Thread_relief").unwrap()]
    );
    let contacts = crate::inventory::model::contacts(&spec, &bench.defs);
    let muzzle = contacts.iter().find(|c| c.name == "muzzle").unwrap();
    assert_eq!(muzzle.part, bench.index(&spec, "MOD_SUPP_OCL_POLONIUM"));
    assert!(
        muzzle.at.translation.z < -0.61,
        "the bore exit of the suppressor"
    );
    let support = contacts.iter().find(|c| c.name == "support").unwrap();
    assert_eq!(
        support.part,
        bench.index(&spec, "MOD_FGRIP_BCM_MOD_3_MLOK_BLK")
    );
    assert_eq!(contacts.iter().filter(|c| c.name == "leaf").count(), 1);
    // A contact's +Y points out of the surface it is on: the grip's out
    // of its right side, the handguard's support down, the shoulder's
    // back from the butt.
    let out = |name: &str| {
        let contact = contacts.iter().find(|c| c.name == name).unwrap();
        contact.at.transform_vector3(Vec3::Y)
    };
    assert!(out("grip").distance(Vec3::X) < 1e-3, "{}", out("grip"));
    assert!(out("support_forward").distance(Vec3::NEG_Y) < 1e-3);
    assert!(
        out("shoulder").distance(Vec3::Z) < 1e-3,
        "{}",
        out("shoulder")
    );
    assert!(
        out("trigger").distance(Vec3::NEG_Z) < 0.02,
        "{}",
        out("trigger")
    );
    assert!(
        out("selector").distance(Vec3::NEG_X) < 0.02,
        "{}",
        out("selector")
    );

    // Extended, the stock's slide carries the pad and the shoulder back.
    bench.set(rifle, "MOD_STOCK_MAGPUL_CTR", "length", 1);
    let longer = bench.spec(rifle);
    let moved = longer.places(&bench.defs);
    let pad_now = Vec3::from(
        moved[bench.index(&longer, "MOD_BUTTPAD_MAGPUL_CTR")]
            .at
            .translation,
    );
    assert!((pad_now.z - pad.z - 0.08092).abs() < 1e-4, "{pad_now}");
    assert_ne!(spec.key(&bench.defs), longer.key(&bench.defs));
}

/// The selector's three places are the rest pose, a quarter turn and a
/// half turn about its own axis; every other state ends where its clip
/// ends.
#[test]
fn states_put_the_nodes_where_the_clips_end() {
    let Some((bench, rifle)) = Bench::with("BRN-180 default") else {
        return;
    };
    let lower = bench.defs.get(bench.items.get(rifle).unwrap().def);
    let rig = bench.defs.rig_of(lower).unwrap();
    let selector = rig.node("selector_011").unwrap();
    let rest = rig.rest()[selector].rotation;
    for (value, degrees) in [(0u8, 0.0f32), (1, 90.0), (2, 180.0)] {
        let pose = pose::settled(rig, lower, &[value, 0, 0, 0]);
        let turned = rest.angle_between(pose[selector].rotation).to_degrees();
        assert!((turned - degrees).abs() < 0.01, "value {value}: {turned}");
    }
    // Semi is where the model's own selector clip ends.
    let mut clip_end = rig.rest();
    rig.clip("Selector_Fire").unwrap().apply(9.0, &mut clip_end);
    let semi = pose::settled(rig, lower, &[1, 0, 0, 0]);
    assert!(
        semi[selector]
            .rotation
            .angle_between(clip_end[selector].rotation)
            < 1e-4
    );

    // At rest every state leaves the model as it was delivered.
    for (_, def) in bench.defs.iter().filter(|(_, def)| def.assembles()) {
        let rig = bench.defs.rig_of(def).unwrap();
        let pose = pose::settled(rig, def, &vec![0; def.states().len()]);
        for (node, (now, rest)) in pose.iter().zip(rig.rest()).enumerate() {
            assert!(
                now.translation.distance(rest.translation) < 1e-5
                    && now.rotation.angle_between(rest.rotation) < 1e-4,
                "{}: node {} is off its rest pose at rest",
                def.id,
                rig.nodes[node].name
            );
        }
    }
    // The bolt held back is 73 mm behind where it rests.
    let upper = bench
        .defs
        .get(bench.defs.find("MOD_UPPER_BRN180_GEN3").unwrap());
    let rig = bench.defs.rig_of(upper).unwrap();
    let back = pose::settled(rig, upper, &[1]);
    for name in ["BCG", "Charging_handle"] {
        let node = rig.node(name).unwrap();
        let moved = back[node].translation - rig.rest()[node].translation;
        assert!(moved.distance(Vec3::new(0.0, 0.0, 0.073)) < 1e-6);
    }
}

/// A rig of one node and two clips that slide it out and back in a
/// second.
fn slider() -> (Rig, StateDef) {
    let mut bytes = Vec::new();
    for number in [
        0.0f32, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0,
    ] {
        bytes.extend_from_slice(&number.to_le_bytes());
    }
    let gltf = r#"{
        "scenes": [{"nodes": [0]}],
        "nodes": [{"name": "slide"}],
        "buffers": [{"uri": "a.bin", "byteLength": 56}],
        "bufferViews": [
            {"buffer": 0, "byteOffset": 0, "byteLength": 8},
            {"buffer": 0, "byteOffset": 8, "byteLength": 24},
            {"buffer": 0, "byteOffset": 32, "byteLength": 24}
        ],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 2, "type": "SCALAR"},
            {"bufferView": 1, "componentType": 5126, "count": 2, "type": "VEC3"},
            {"bufferView": 2, "componentType": 5126, "count": 2, "type": "VEC3"}
        ],
        "animations": [
            {"name": "Out", "channels": [{"sampler": 0, "target": {"node": 0, "path": "translation"}}],
             "samplers": [{"input": 0, "output": 1}]},
            {"name": "In", "channels": [{"sampler": 0, "target": {"node": 0, "path": "translation"}}],
             "samplers": [{"input": 0, "output": 2}]}
        ]
    }"#;
    let rig = Rig::parse(gltf, |_| Some(bytes.clone())).unwrap();
    let state = StateDef {
        id: "slide".to_owned(),
        label: "Slide".to_owned(),
        values: vec!["In".to_owned(), "Out".to_owned()],
        motion: Motion::Clips {
            to_moved: "Out".to_owned(),
            to_rest: "In".to_owned(),
            delay: (0.0, 0.0),
            with: None,
        },
        menu: None,
        handled: None,
        stands: None,
    };
    (rig, state)
}

/// A clip plays to its end and holds; turned back midway, the opposite
/// clip starts as far from its end as this one was from its start, so
/// the node does not jump.
#[test]
fn a_move_turned_back_midway_does_not_jump() {
    let (rig, state) = slider();
    let z = |moving: &Moving| {
        let mut pose = rig.rest();
        moving.apply(&rig, &state, &mut pose);
        pose[0].translation.z
    };
    let mut moving = Moving::at(0);
    assert_eq!(z(&moving), 0.0);
    moving.turn_to(Some(&rig), &state, 1);
    moving.advance(&rig, &state, 0.3);
    assert!(moving.active && (z(&moving) - 0.3).abs() < 1e-6);

    moving.turn_to(Some(&rig), &state, 0);
    assert!((z(&moving) - 0.3).abs() < 1e-6, "no jump: {}", z(&moving));
    moving.advance(&rig, &state, 0.2);
    assert!((z(&moving) - 0.1).abs() < 1e-6);
    moving.advance(&rig, &state, 0.2);
    assert!(!moving.active && z(&moving) == 0.0, "it holds the end");

    moving.turn_to(Some(&rig), &state, 1);
    moving.advance(&rig, &state, 2.0);
    assert!(!moving.active && z(&moving) == 1.0);
}

/// A turn eases from where it is, also when it is sent elsewhere midway.
#[test]
fn a_turn_eases_from_where_it_is() {
    let (rig, _) = slider();
    let state = StateDef {
        id: "lever".to_owned(),
        label: "Lever".to_owned(),
        values: vec!["A".to_owned(), "B".to_owned(), "C".to_owned()],
        motion: Motion::Turn {
            node: "slide".to_owned(),
            axis: (0.0, 1.0, 0.0),
            degrees: vec![0.0, 90.0, 180.0],
            seconds: 0.18,
        },
        menu: None,
        handled: None,
        stands: None,
    };
    let angle = |moving: &Moving| {
        let mut pose = rig.rest();
        moving.apply(&rig, &state, &mut pose);
        pose[0].rotation.to_axis_angle().1.to_degrees()
    };
    let mut moving = Moving::at(0);
    moving.turn_to(Some(&rig), &state, 1);
    moving.advance(&rig, &state, 0.09);
    assert!(
        (angle(&moving) - 45.0).abs() < 0.01,
        "half way at half time"
    );
    moving.turn_to(Some(&rig), &state, 2);
    assert!((angle(&moving) - 45.0).abs() < 0.01, "no jump");
    moving.advance(&rig, &state, 0.18);
    assert!(!moving.active && (angle(&moving) - 180.0).abs() < 0.01);
}
