/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the asset server read: for every file its size, when it was
//! opened and when the asset made from it had finished loading.
//!
//! The opening is seen by a reader wrapped round the default one; the end
//! by the asset events of the kinds the game loads. Loaders read files
//! whole, so the size on disk is the bytes read.

use std::{
    collections::BTreeMap,
    fmt::Write as _,
    path::{Path, PathBuf},
    sync::Mutex,
};

use bevy::{
    asset::io::{
        AssetReader, AssetReaderError, AssetSource, AssetSourceBuilder, AssetSourceId,
        ErasedAssetReader, PathStream, Reader,
    },
    gltf::Gltf,
    prelude::*,
    shader::Shader,
};
use bevy_seedling::prelude::AudioSample;

use super::QUIET_SECONDS;
use crate::core::{profile, tiered_textures::on_disk};

/// One file the asset server opened.
#[derive(Clone, Copy, Debug)]
struct Read {
    bytes: u64,
    /// Times the file was opened: more than once is a file loaded again.
    times: u32,
    opened: f64,
    /// When the asset (the last of them, for a file of several) was ready.
    loaded: Option<f64>,
}

static READS: Mutex<BTreeMap<PathBuf, Read>> = Mutex::new(BTreeMap::new());

/// The default reader, with every file it opens written down.
struct WatchedReader(Box<dyn ErasedAssetReader>);

impl AssetReader for WatchedReader {
    async fn read<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        let bytes = std::fs::metadata(on_disk(&path.to_string_lossy())).map_or(0, |m| m.len());
        if let Ok(mut reads) = READS.lock() {
            reads
                .entry(path.to_owned())
                .or_insert(Read {
                    bytes,
                    times: 0,
                    opened: profile::seconds(),
                    loaded: None,
                })
                .times += 1;
        }
        self.0.read(path).await
    }

    async fn read_meta<'a>(&'a self, path: &'a Path) -> Result<impl Reader + 'a, AssetReaderError> {
        self.0.read_meta(path).await
    }

    async fn read_directory<'a>(
        &'a self,
        path: &'a Path,
    ) -> Result<Box<PathStream>, AssetReaderError> {
        self.0.read_directory(path).await
    }

    async fn is_directory<'a>(&'a self, path: &'a Path) -> Result<bool, AssetReaderError> {
        self.0.is_directory(path).await
    }
}

/// Puts the watching reader in place of the default one. Call before
/// Bevy's default plugins are added.
pub fn register_reader(app: &mut App) {
    if !profile::enabled() {
        return;
    }
    app.register_asset_source(
        AssetSourceId::Default,
        AssetSourceBuilder::new(|| {
            Box::new(WatchedReader(AssetSource::get_default_reader(
                "assets".to_owned(),
            )()))
        }),
    );
}

pub(super) fn build(app: &mut App) {
    app.add_systems(
        Last,
        (
            (
                loaded::<Image>,
                loaded::<Mesh>,
                loaded::<Gltf>,
                loaded::<Shader>,
                loaded::<AudioSample>,
            ),
            report,
        )
            .chain(),
    );
}

/// Writes down when the assets of a kind finished loading.
fn loaded<A: Asset>(mut events: MessageReader<AssetEvent<A>>, server: Res<AssetServer>) {
    for event in events.read() {
        let AssetEvent::LoadedWithDependencies { id } = event else {
            continue;
        };
        let Some(path) = server.get_path(*id) else {
            continue;
        };
        if let Ok(mut reads) = READS.lock()
            && let Some(read) = reads.get_mut(path.path())
        {
            read.loaded = Some(profile::seconds());
        }
    }
}

/// What a file is, from its name.
fn kind(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "glb" | "gltf" => "models",
        "ktx2" | "png" | "jpg" | "exr" => "textures",
        "wav" | "flac" | "ogg" => "sounds",
        "wesl" | "wgsl" => "shaders",
        _ => "other",
    }
}

/// Slowest files listed in the report.
const LISTED: usize = 8;

/// Reports once the reads have gone quiet, and again if more follow.
fn report(mut reported: Local<(usize, usize)>) {
    let Ok(reads) = READS.lock() else {
        return;
    };
    let done = reads.values().filter(|r| r.loaded.is_some()).count();
    if (reads.len(), done) == *reported {
        return;
    }
    let now = profile::seconds();
    let latest = reads
        .values()
        .map(|r| r.loaded.unwrap_or(r.opened))
        .fold(0.0, f64::max);
    if now - latest < QUIET_SECONDS {
        return;
    }
    *reported = (reads.len(), done);

    // Files, bytes, summed load seconds and the last to finish, by kind.
    let mut kinds: BTreeMap<&str, (usize, u64, f64, f64, u32, u64)> = BTreeMap::new();
    for (path, read) in reads.iter() {
        let entry = kinds.entry(kind(path)).or_default();
        entry.0 += 1;
        entry.1 += read.bytes;
        entry.4 += read.times;
        entry.5 += read.bytes * u64::from(read.times);
        if let Some(loaded) = read.loaded {
            entry.2 += loaded - read.opened;
            entry.3 = entry.3.max(loaded);
        }
    }
    const MIB: f64 = 1024.0 * 1024.0;
    for (kind, (files, bytes, seconds, last, times, read)) in &kinds {
        info!(
            "profile: assets: {kind}: {files} files, {:.1} MiB on disk, opened {times} times \
             ({:.1} MiB read), {seconds:.2} s of loading summed, last ready at {last:.3} s",
            *bytes as f64 / MIB,
            *read as f64 / MIB
        );
    }
    if let Some((path, read)) = reads
        .iter()
        .filter(|(_, r)| r.loaded.is_some())
        .max_by(|a, b| a.1.loaded.partial_cmp(&b.1.loaded).unwrap())
    {
        info!(
            "profile: {:8.3} s  last asset ready ({}); {} of {} files never reported ready",
            read.loaded.unwrap_or(0.0),
            path.display(),
            reads.len() - done,
            reads.len()
        );
    }
    let mut slowest: Vec<(&PathBuf, f64, u64)> = reads
        .iter()
        // A shader is ready when its imports are: that wait is not a load.
        .filter(|(path, _)| kind(path) != "shaders")
        .filter_map(|(path, r)| r.loaded.map(|l| (path, l - r.opened, r.bytes)))
        .collect();
    slowest.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (path, seconds, bytes) in slowest.iter().take(LISTED) {
        info!(
            "profile: assets: slow: {seconds:.2} s, {:.1} MiB, {}",
            *bytes as f64 / (1024.0 * 1024.0),
            path.display()
        );
    }

    let Some(folder) = std::env::var_os(profile::ENV_VAR)
        .map(PathBuf::from)
        .filter(|folder| folder.is_dir())
    else {
        return;
    };
    let mut csv = String::from("path,kind,bytes,times_opened,opened_s,ready_s\n");
    for (path, read) in reads.iter() {
        let _ = write!(
            csv,
            "{},{},{},{},{:.3},",
            path.display(),
            kind(path),
            read.bytes,
            read.times,
            read.opened
        );
        if let Some(loaded) = read.loaded {
            let _ = write!(csv, "{loaded:.3}");
        }
        csv.push('\n');
    }
    let file = folder.join("assets.csv");
    if let Err(err) = std::fs::write(&file, csv) {
        error!("profile: cannot write {}: {err}", file.display());
    }
}
