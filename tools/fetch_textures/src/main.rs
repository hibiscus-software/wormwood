/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Downloads the CC0 texture set listed in `assets/textures/manifest.ron`.
//!
//! Sources are Poly Haven and ambientCG only. For each entry the highest
//! resolution the source offers is taken (unless the manifest pins one), and
//! the full PBR set is stored untouched under `assets/source/<category>/<id>/`.
//! Already-downloaded files are skipped.
//!
//! Usage (from the repo root):
//!
//! ```text
//! cargo run -p fetch_textures --release            # fetch everything
//! cargo run -p fetch_textures --release -- --list  # show what would be fetched
//! ```

use std::{
    collections::BTreeMap,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use md5::{Digest, Md5};
use serde::Deserialize;

const MANIFEST: &str = "assets/textures/manifest.ron";
const SOURCE_DIR: &str = "assets/source";
const USER_AGENT: &str = "wormwood-fetch-textures/0.1";

/// Poly Haven map keys forming the full PBR set (OpenGL normal convention,
/// which is what Bevy and glTF expect).
const POLYHAVEN_MAPS: &[&str] = &["Diffuse", "nor_gl", "Rough", "AO", "Displacement"];

#[derive(Deserialize)]
struct Manifest {
    textures: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    source: Source,
    /// Asset ID on the source site, e.g. `aerial_grass_rock` or `Grass004`.
    id: String,
    /// Feature folder the asset belongs to, e.g. `terrain`.
    category: String,
    /// Pin a resolution such as `"8k"`. `None` takes the largest offered.
    #[serde(default)]
    resolution: Option<String>,
}

#[derive(Deserialize, Clone, Copy)]
enum Source {
    PolyHaven,
    AmbientCg,
}

/// One file to download.
struct Download {
    url: String,
    file_name: String,
    size: Option<u64>,
    md5: Option<String>,
    /// ambientCG ships zips that are extracted after download.
    extract: bool,
}

fn main() -> ExitCode {
    let list_only = std::env::args().any(|a| a == "--list");
    match run(list_only) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(list_only: bool) -> Result<(), String> {
    let text = fs::read_to_string(MANIFEST)
        .map_err(|e| format!("cannot read {MANIFEST} (run from the repo root): {e}"))?;
    let manifest: Manifest = ron::from_str(&text).map_err(|e| format!("{MANIFEST}: {e}"))?;

    if manifest.textures.is_empty() {
        println!("{MANIFEST} lists no textures; nothing to do.");
        return Ok(());
    }

    for entry in &manifest.textures {
        let dir = Path::new(SOURCE_DIR).join(&entry.category).join(&entry.id);
        let (resolution, downloads) = match entry.source {
            Source::PolyHaven => polyhaven_downloads(entry)?,
            Source::AmbientCg => ambientcg_downloads(entry)?,
        };
        println!(
            "{} [{}] {} -> {}",
            entry.id,
            source_name(entry.source),
            resolution,
            dir.display()
        );
        for download in downloads {
            let total = download
                .size
                .map(|s| format!("{:.1} MiB", s as f64 / 1_048_576.0))
                .unwrap_or_else(|| "unknown size".into());
            println!("  {} ({total})", download.file_name);
            if !list_only {
                fetch(&download, &dir)?;
            }
        }
    }
    Ok(())
}

fn source_name(source: Source) -> &'static str {
    match source {
        Source::PolyHaven => "Poly Haven",
        Source::AmbientCg => "ambientCG",
    }
}

fn get_json(url: &str) -> Result<serde_json::Value, String> {
    let body = ureq::get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("GET {url}: {e}"))?
        .into_body()
        .read_to_string()
        .map_err(|e| format!("GET {url}: {e}"))?;
    serde_json::from_str(&body).map_err(|e| format!("GET {url}: invalid JSON: {e}"))
}

/// Sort key for resolution labels like `16k`, `8K-PNG`.
fn resolution_rank(label: &str) -> u32 {
    let digits: String = label.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().unwrap_or(0)
}

fn polyhaven_downloads(entry: &Entry) -> Result<(String, Vec<Download>), String> {
    let files = get_json(&format!("https://api.polyhaven.com/files/{}", entry.id))?;
    let mut resolution_used = None;
    let mut downloads = Vec::new();

    for map in POLYHAVEN_MAPS {
        let Some(resolutions) = files.get(*map).and_then(|m| m.as_object()) else {
            eprintln!("  warning: {} has no {map} map", entry.id);
            continue;
        };
        let resolution = match &entry.resolution {
            Some(r) => r.to_lowercase(),
            None => resolutions
                .keys()
                .max_by_key(|k| resolution_rank(k))
                .cloned()
                .ok_or_else(|| format!("{}: {map} lists no resolutions", entry.id))?,
        };
        let file = resolutions
            .get(&resolution)
            .and_then(|formats| formats.get("png"))
            .ok_or_else(|| format!("{}: {map} has no {resolution} PNG", entry.id))?;
        let url = file["url"]
            .as_str()
            .ok_or_else(|| format!("{}: {map} has no url", entry.id))?
            .to_string();
        let file_name = url.rsplit('/').next().unwrap_or(&url).to_string();
        downloads.push(Download {
            url,
            file_name,
            size: file["size"].as_u64(),
            md5: file["md5"].as_str().map(str::to_string),
            extract: false,
        });
        resolution_used = Some(resolution);
    }

    let resolution = resolution_used.ok_or_else(|| format!("{}: no maps found", entry.id))?;
    Ok((resolution, downloads))
}

fn ambientcg_downloads(entry: &Entry) -> Result<(String, Vec<Download>), String> {
    let info = get_json(&format!(
        "https://ambientcg.com/api/v2/full_json?id={}&include=downloadData",
        entry.id
    ))?;
    let options = info["foundAssets"][0]["downloadFolders"]["default"]
        ["downloadFiletypeCategories"]["zip"]["downloads"]
        .as_array()
        .ok_or_else(|| format!("{}: not found on ambientCG", entry.id))?;

    // PNG keeps the source lossless; attributes look like "8K-PNG".
    let mut by_resolution: BTreeMap<u32, &serde_json::Value> = BTreeMap::new();
    for option in options {
        let attribute = option["attribute"].as_str().unwrap_or_default();
        if attribute.ends_with("-PNG") {
            by_resolution.insert(resolution_rank(attribute), option);
        }
    }
    let chosen = match &entry.resolution {
        Some(r) => by_resolution.get(&resolution_rank(r)).copied(),
        None => by_resolution.values().next_back().copied(),
    }
    .ok_or_else(|| format!("{}: requested PNG resolution not offered", entry.id))?;

    let url = chosen["downloadLink"]
        .as_str()
        .ok_or_else(|| format!("{}: no download link", entry.id))?
        .to_string();
    let file_name = url.rsplit('=').next().unwrap_or(&url).to_string();
    let resolution = chosen["attribute"].as_str().unwrap_or("?").to_string();
    Ok((
        resolution,
        vec![Download {
            url,
            file_name,
            size: chosen["size"].as_u64(),
            md5: None,
            extract: true,
        }],
    ))
}

fn fetch(download: &Download, dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let target = dir.join(&download.file_name);
    let marker = dir.join(format!(".{}.extracted", download.file_name));

    if download.extract && marker.exists() {
        println!("    already extracted, skipping");
        return Ok(());
    }
    if !download.extract && target.exists() && is_complete(&target, download)? {
        println!("    present, skipping");
        return Ok(());
    }

    let partial = PathBuf::from(format!("{}.part", target.display()));
    stream_to_file(&download.url, &partial)?;
    if !is_complete(&partial, download)? {
        return Err(format!("{}: size or md5 mismatch", download.file_name));
    }
    fs::rename(&partial, &target).map_err(|e| format!("{}: {e}", target.display()))?;

    if download.extract {
        let file = fs::File::open(&target).map_err(|e| e.to_string())?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
        archive
            .extract(dir)
            .map_err(|e| format!("extract {}: {e}", target.display()))?;
        fs::remove_file(&target).map_err(|e| e.to_string())?;
        fs::write(&marker, b"").map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn stream_to_file(url: &str, path: &Path) -> Result<(), String> {
    let response = ureq::get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .map_err(|e| format!("GET {url}: {e}"))?;
    let mut reader = response
        .into_body()
        .into_with_config()
        .limit(u64::MAX)
        .reader();
    let mut out = io::BufWriter::new(fs::File::create(path).map_err(|e| e.to_string())?);
    let mut buf = vec![0u8; 1 << 20];
    let mut written: u64 = 0;
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("GET {url}: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        written += n as u64;
        print!("\r    {:.1} MiB", written as f64 / 1_048_576.0);
        io::stdout().flush().ok();
    }
    println!();
    out.flush().map_err(|e| e.to_string())
}

fn is_complete(path: &Path, download: &Download) -> Result<bool, String> {
    let len = fs::metadata(path).map_err(|e| e.to_string())?.len();
    if download.size.is_some_and(|size| size != len) {
        return Ok(false);
    }
    let Some(expected) = &download.md5 else {
        return Ok(true);
    };
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Md5::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let digest: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(&digest == expected)
}
