/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A vehicle's own clips (the UAZ-469's fuel caps): only the full-detail
//! file has them. Each file gets one graph with a node for each clip the
//! definition lists, shared by every vehicle spawned from that file.

use std::collections::HashMap;

use bevy::{ecs::system::SystemParam, prelude::*};

use super::{definition::VehicleDef, lod::LevelFiles};

/// The clip player of a spawned level and its graph's nodes, in the order
/// of the definition's `clips`.
#[derive(Clone, Debug)]
pub struct ClipRig {
    pub player: Entity,
    pub nodes: Vec<AnimationNodeIndex>,
}

impl ClipRig {
    /// Plays one clip from its start, alone. It holds its last frame.
    pub fn play(&self, clip: usize, players: &mut Query<&mut AnimationPlayer>) {
        if let (Ok(mut player), Some(&node)) = (players.get_mut(self.player), self.nodes.get(clip))
        {
            player.stop_all();
            player.play(node);
        }
    }

    /// Plays `start` from `seconds` in, in place of `stop`, and leaves
    /// every other clip as it is (one fuel cap does not reset the other).
    /// It holds its last frame.
    pub fn swap(
        &self,
        stop: usize,
        start: usize,
        seconds: f32,
        players: &mut Query<&mut AnimationPlayer>,
    ) {
        if let (Ok(mut player), Some(&stop), Some(&start)) = (
            players.get_mut(self.player),
            self.nodes.get(stop),
            self.nodes.get(start),
        ) {
            player.stop(stop);
            player.start(start).set_seek_time(seconds);
        }
    }
}

#[derive(Resource, Default)]
pub(super) struct Graphs(HashMap<String, (Handle<AnimationGraph>, Vec<AnimationNodeIndex>)>);

#[derive(SystemParam)]
pub(super) struct ClipGraphs<'w> {
    made: ResMut<'w, Graphs>,
    files: Res<'w, LevelFiles>,
    gltfs: Res<'w, Assets<Gltf>>,
    graphs: ResMut<'w, Assets<AnimationGraph>>,
}

impl ClipGraphs<'_> {
    /// Gives the player of a scene of `file` the file's graph.
    pub fn bind(
        &mut self,
        commands: &mut Commands,
        def: &VehicleDef,
        file: &str,
        player: Entity,
    ) -> Option<ClipRig> {
        if def.clips.is_empty() {
            return None;
        }
        if !self.made.0.contains_key(file) {
            let gltf = self.gltfs.get(self.files.0.get(file)?)?;
            let mut graph = AnimationGraph::new();
            let nodes =
                def.clips
                    .iter()
                    .map(|name| {
                        let clip = gltf.named_animations.get(name.as_str()).unwrap_or_else(|| {
                            panic!("vehicle {}: {file} has no clip {name}", def.id)
                        });
                        graph.add_clip(clip.clone(), 1.0, graph.root)
                    })
                    .collect();
            self.made
                .0
                .insert(file.to_owned(), (self.graphs.add(graph), nodes));
        }
        let (graph, nodes) = &self.made.0[file];
        commands
            .entity(player)
            .insert(AnimationGraphHandle(graph.clone()));
        Some(ClipRig {
            player,
            nodes: nodes.clone(),
        })
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<Graphs>();
}
