/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Rebuilds the audio source set from `assets/audio/manifest.ron`.
//!
//! The sources are too large, or not ours to redistribute, so they are not
//! committed: Cody downloads them and points this tool at them. Files are
//! copied byte for byte (already-copied files of the same size are skipped):
//!
//! - `--elevenlabs <dir>`: an ElevenLabs delivery as Cody supplies it, with
//!   the takes in folders named by ID (`<dir>/Wind/W01/*.wav`, any category
//!   folder) and the regenerated set in `<dir>/REDO/<ID>/`. Copied to
//!   `assets/source/audio/elevenlabs/first/<ID>/` and `…/second/<ID>/`, with
//!   their delivered names; `prep_audio` renames them.
//! - `--takes <dir>`: a delivery that is one folder of takes named
//!   `<ID>_<NN>.wav` (the vehicle set). Copied to
//!   `assets/source/audio/elevenlabs/first/<ID>/`.
//! - `--sonniss <dir>`: the folder holding the extracted Sonniss GDC
//!   bundles. Each `sonniss` manifest entry is looked up by file name and
//!   copied to `assets/source/audio/sonniss/<year>/<file>`.
//!
//! Usage (from the repo root):
//!
//! ```text
//! cargo run -p fetch_audio --release -- --elevenlabs C:/path/to/wormwood-audio
//! cargo run -p fetch_audio --release -- --sonniss D:/Sonniss --list
//! ```

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use audio_common::{ELEVENLABS_DIR, MANIFEST, SONNISS_DIR, manifest::Manifest};

/// Folder of the regenerated takes inside a delivery.
const REDO_FOLDER: &str = "REDO";

struct Args {
    elevenlabs: Option<PathBuf>,
    takes: Option<PathBuf>,
    sonniss: Option<PathBuf>,
    list: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        elevenlabs: None,
        takes: None,
        sonniss: None,
        list: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--elevenlabs" => args.elevenlabs = it.next().map(PathBuf::from),
            "--takes" => args.takes = it.next().map(PathBuf::from),
            "--sonniss" => args.sonniss = it.next().map(PathBuf::from),
            "--list" => args.list = true,
            other => return Err(format!("unknown argument {other}")),
        }
    }
    if args.elevenlabs.is_none() && args.takes.is_none() && args.sonniss.is_none() {
        return Err("give --elevenlabs <dir>, --takes <dir> and/or --sonniss <dir>".into());
    }
    Ok(args)
}

fn main() -> ExitCode {
    let result = parse_args().and_then(|args| {
        let manifest = Manifest::load(Path::new(MANIFEST))?;
        let mut copies = Vec::new();
        if let Some(dir) = &args.elevenlabs {
            copies.extend(elevenlabs(&manifest, dir)?);
        }
        if let Some(dir) = &args.takes {
            copies.extend(flat_takes(&manifest, dir)?);
        }
        if let Some(dir) = &args.sonniss {
            copies.extend(sonniss(&manifest, dir)?);
        }
        run(&copies, args.list)
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("fetch_audio: {e}");
            ExitCode::FAILURE
        }
    }
}

/// `<ID>` folders directly under any category folder of `dir` (and of its
/// `REDO` folder for the second delivery).
fn id_folders(dir: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    let read = |p: &Path| fs::read_dir(p).map_err(|e| format!("{}: {e}", p.display()));
    let mut found = BTreeMap::new();
    for category in read(dir)? {
        let category = category.map_err(|e| e.to_string())?.path();
        if !category.is_dir() || category.file_name().is_some_and(|n| n == REDO_FOLDER) {
            continue;
        }
        for id in read(&category)? {
            let id = id.map_err(|e| e.to_string())?.path();
            if id.is_dir()
                && let Some(name) = id.file_name().and_then(|n| n.to_str())
            {
                found.insert(name.to_owned(), id.clone());
            }
        }
    }
    Ok(found)
}

fn wavs(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav")))
        .collect();
    files.sort();
    Ok(files)
}

fn elevenlabs(manifest: &Manifest, dir: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let first = id_folders(dir)?;
    let redo = dir.join(REDO_FOLDER);
    let mut copies = Vec::new();
    for sound in &manifest.elevenlabs {
        let mut any = false;
        let sources = [
            ("first", first.get(&sound.id).cloned()),
            ("second", Some(redo.join(&sound.id)).filter(|p| p.is_dir())),
        ];
        for (folder, source) in sources {
            let Some(source) = source else { continue };
            for file in wavs(&source)? {
                let name = file.file_name().expect("listed file has a name");
                let to = Path::new(ELEVENLABS_DIR)
                    .join(folder)
                    .join(&sound.id)
                    .join(name);
                copies.push((file.clone(), to));
                any = true;
            }
        }
        if !any {
            println!("  missing  {} ({})", sound.id, sound.name);
        }
    }
    Ok(copies)
}

/// The takes of a delivery that is one folder: `<ID>_<NN>.wav` of every
/// ID the manifest has.
fn flat_takes(manifest: &Manifest, dir: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let mut copies = Vec::new();
    for file in wavs(dir)? {
        let name = file.file_name().expect("listed file has a name");
        let id = name.to_string_lossy();
        let Some((id, _)) = id.split_once('_') else {
            continue;
        };
        if manifest.sound(id).is_some() {
            let to = Path::new(ELEVENLABS_DIR).join("first").join(id).join(name);
            copies.push((file.clone(), to));
        }
    }
    Ok(copies)
}

fn sonniss(manifest: &Manifest, dir: &Path) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let mut by_name = BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        for entry in fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                by_name.entry(name.to_owned()).or_insert(path);
            }
        }
    }
    let mut copies = Vec::new();
    for entry in &manifest.sonniss {
        match by_name.get(&entry.file) {
            Some(from) => copies.push((
                from.clone(),
                Path::new(SONNISS_DIR)
                    .join(entry.bundle_year.to_string())
                    .join(&entry.file),
            )),
            None => println!("  missing  Sonniss {} {}", entry.bundle_year, entry.file),
        }
    }
    Ok(copies)
}

fn run(copies: &[(PathBuf, PathBuf)], list: bool) -> Result<(), String> {
    let (mut copied, mut skipped) = (0, 0);
    for (from, to) in copies {
        let size = fs::metadata(from).map_err(|e| e.to_string())?.len();
        if fs::metadata(to).is_ok_and(|m| m.len() == size) {
            skipped += 1;
            continue;
        }
        if list {
            println!("  would copy {} -> {}", from.display(), to.display());
            continue;
        }
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::copy(from, to).map_err(|e| format!("{} -> {}: {e}", from.display(), to.display()))?;
        copied += 1;
    }
    println!(
        "{} files: {copied} copied, {skipped} already present",
        copies.len()
    );
    Ok(())
}
