/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The files the world needs before play can begin, and how far their
//! loading has got: what the loading screen's bar counts
//! (docs/decisions/0025-menus-loading-presence.md).
//!
//! Whoever asks the asset server for a file the world cannot be shown
//! without passes the handle through [`required`]. Each file is weighed by
//! its size on disk, which is known the moment it is asked for, so the
//! total does not wait for anything to be read. [`RequiredAssets::seal`]
//! fixes the total: what is asked for after it is still waited for
//! ([`RequiredAssets::all_ready`]) but no longer moves the bar.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Mutex,
};

use bevy::{
    asset::{LoadState, RecursiveDependencyLoadState, UntypedAssetId},
    prelude::*,
};

use super::tiered_textures::on_disk;

/// What has been asked for since [`gather`] last ran: load sites have the
/// asset server and nothing else to hand.
static ASKED: Mutex<Vec<(UntypedAssetId, PathBuf)>> = Mutex::new(Vec::new());

/// Marks a file the world needs before play begins, and hands the handle
/// back. Handles that are not of a file (made in code) are left alone.
pub fn required<A: Asset>(handle: Handle<A>) -> Handle<A> {
    if let Some(path) = handle.path()
        && let Ok(mut asked) = ASKED.lock()
    {
        asked.push((handle.id().untyped(), path.path().to_owned()));
    }
    handle
}

/// What a required file is for: which of the loading screen's checks
/// waits for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// The ground under the player: its surface maps and the grass's.
    Terrain,
    /// Everything else: plants, bodies, the sky's maps, sound.
    Objects,
}

impl Need {
    /// Told from where the file lives.
    fn of(path: &Path) -> Self {
        if path.starts_with("textures/ground") || path.starts_with("textures/grass") {
            Self::Terrain
        } else {
            Self::Objects
        }
    }
}

/// Where one asset's loading stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Loading {
    Pending,
    /// Loaded, or no longer held by anyone: nothing waits for it.
    Done,
    Failed,
}

/// One required file.
#[derive(Clone, Debug)]
struct File {
    bytes: u64,
    need: Need,
    /// The assets asked for from it (a model file gives several).
    ids: Vec<UntypedAssetId>,
    /// Every asset of it has loaded, failed or is no longer wanted.
    ready: bool,
    /// An asset of it failed to load.
    failed: bool,
    /// Asked for before the total was fixed: on the bar.
    counted: bool,
}

/// Every required file and where its loading stands.
#[derive(Resource, Clone, Debug, Default)]
pub struct RequiredAssets {
    files: BTreeMap<PathBuf, File>,
    sealed: bool,
}

impl RequiredAssets {
    /// Adds an asset of a file of `bytes`.
    fn add(&mut self, id: UntypedAssetId, path: PathBuf, bytes: u64) {
        let counted = !self.sealed;
        let file = self.files.entry(path.clone()).or_insert_with(|| File {
            bytes,
            need: Need::of(&path),
            ids: Vec::new(),
            ready: false,
            failed: false,
            counted,
        });
        if !file.ids.contains(&id) {
            file.ids.push(id);
            file.ready = false;
        }
    }

    /// Looks at every file still loading: `state` says where an asset
    /// stands.
    fn refresh(&mut self, state: impl Fn(UntypedAssetId) -> Loading) {
        for (path, file) in self.files.iter_mut().filter(|(_, file)| !file.ready) {
            let states = file.ids.iter().map(|id| state(*id));
            let (mut ready, mut failed) = (true, false);
            for state in states {
                ready &= state != Loading::Pending;
                failed |= state == Loading::Failed;
            }
            if failed && !file.failed {
                warn!("loading: {} did not load", path.display());
            }
            file.ready = ready;
            file.failed |= failed;
        }
    }

    /// Fixes the bar's total at the files asked for so far.
    pub fn seal(&mut self) {
        self.sealed = true;
    }

    /// Whether the total is fixed.
    pub fn sealed(&self) -> bool {
        self.sealed
    }

    /// Bytes of the counted files that are ready, and of all of them.
    pub fn bytes(&self) -> (u64, u64) {
        self.files
            .values()
            .filter(|file| file.counted)
            .fold((0, 0), |(done, total), file| {
                (
                    done + if file.ready { file.bytes } else { 0 },
                    total + file.bytes,
                )
            })
    }

    /// Whether every file of a kind is ready, counted or not.
    pub fn ready(&self, need: Need) -> bool {
        self.files
            .values()
            .filter(|file| file.need == need)
            .all(|file| file.ready)
    }

    /// Whether every file is ready, counted or not.
    pub fn all_ready(&self) -> bool {
        self.files.values().all(|file| file.ready)
    }

    /// Whether a file failed to load: what was to be made from it will
    /// not be.
    pub fn any_failed(&self) -> bool {
        self.files.values().any(|file| file.failed)
    }

    /// How many files there are.
    pub fn len(&self) -> usize {
        self.files.len()
    }
}

pub(super) fn build(app: &mut App) {
    app.init_resource::<RequiredAssets>()
        .add_systems(First, gather);
}

/// Takes in what was asked for and looks at how the loading stands.
fn gather(mut assets: ResMut<RequiredAssets>, asset_server: Res<AssetServer>) {
    let asked = ASKED
        .lock()
        .map(|mut asked| std::mem::take(&mut *asked))
        .unwrap_or_default();
    if asked.is_empty() && assets.all_ready() {
        return;
    }
    for (id, path) in asked {
        let bytes = std::fs::metadata(on_disk(&path.to_string_lossy())).map_or(0, |m| m.len());
        assets.add(id, path, bytes);
    }
    assets.refresh(|id| match asset_server.get_load_states(id) {
        None => Loading::Done,
        Some((LoadState::Failed(_), ..)) | Some((.., RecursiveDependencyLoadState::Failed(_))) => {
            Loading::Failed
        }
        Some((load, _, dependencies)) if load.is_loaded() && dependencies.is_loaded() => {
            Loading::Done
        }
        Some(_) => Loading::Pending,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(index: u128) -> UntypedAssetId {
        AssetId::<Image>::Uuid {
            uuid: bevy::asset::uuid::Uuid::from_u128(index),
        }
        .untyped()
    }

    #[test]
    fn the_bar_counts_bytes_of_what_was_asked_for_before_the_seal() {
        let mut assets = RequiredAssets::default();
        assets.add(id(1), "textures/ground/turf_albedo.high.ktx2".into(), 300);
        assets.add(id(2), "models/vegetation/oak.glb".into(), 100);
        // A second asset of the same file is the same file.
        assets.add(id(3), "models/vegetation/oak.glb".into(), 100);
        assert_eq!(assets.len(), 2);
        assert_eq!(assets.bytes(), (0, 400));

        let done = |done: bool| {
            if done {
                Loading::Done
            } else {
                Loading::Pending
            }
        };
        assets.refresh(|asset| done(asset == id(1) || asset == id(2)));
        assert_eq!(assets.bytes(), (300, 400));
        assert!(assets.ready(Need::Terrain));
        assert!(!assets.ready(Need::Objects));

        assets.seal();
        // Asked for late: waited for, but not on the bar.
        assets.add(id(4), "textures/character/skin.high.ktx2".into(), 50);
        assert_eq!(assets.bytes(), (300, 400));
        assets.refresh(|asset| done(asset != id(4)));
        assert_eq!(assets.bytes(), (400, 400));
        assert!(!assets.all_ready());
        // A file that fails is not waited for, and is remembered.
        assert!(!assets.any_failed());
        assets.refresh(|_| Loading::Failed);
        assert!(assets.all_ready());
        assert!(assets.any_failed());
    }

    #[test]
    fn a_new_asset_of_a_ready_file_is_waited_for() {
        let mut assets = RequiredAssets::default();
        assets.add(id(1), "models/a.glb".into(), 10);
        assets.refresh(|_| Loading::Done);
        assert!(assets.all_ready());
        assets.add(id(2), "models/a.glb".into(), 10);
        assert!(!assets.all_ready());
        // The same asset asked for again changes nothing.
        assets.refresh(|_| Loading::Done);
        assets.add(id(2), "models/a.glb".into(), 10);
        assert!(assets.all_ready());
    }
}
