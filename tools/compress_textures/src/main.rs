/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Builds the tiered, mipmapped BCn KTX2 textures listed in
//! `assets/textures/compress.ron` from the untouched sources in
//! `assets/source/`.
//!
//! Pipeline per job: decode (EXR and float TIFF streamed) and area-resample
//! in linear light straight to the largest tier needed, build the full mip
//! chain by box filtering each level from the previous one, encode each level
//! once with the ISPC kernels, then write one KTX2 per tier from the matching
//! tail of the chain. Normal-map jobs build the chain on the height and derive
//! each level's normals from the height at that level.
//!
//! Usage (from the repo root):
//!
//! ```text
//! cargo run -p compress_textures --release                 # all jobs
//! cargo run -p compress_textures --release -- --job moon   # one job
//! cargo run -p compress_textures --release -- --force      # overwrite outputs
//! ```

mod color;
mod encode;
mod filter;
mod format;
mod job;
mod ktx_file;
mod normal;
mod source;

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use filter::LinearImage;
use job::{Job, JobFile, Tier};

const JOB_FILE: &str = "assets/textures/compress.ron";

struct Options {
    jobs: Vec<String>,
    force: bool,
}

fn parse_args() -> Result<Options, String> {
    let mut options = Options {
        jobs: Vec::new(),
        force: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--force" => options.force = true,
            "--job" => options
                .jobs
                .push(args.next().ok_or("--job needs a job name")?),
            "--help" | "-h" => {
                println!("usage: compress_textures [--job <name>]... [--force]");
                std::process::exit(0);
            }
            other => return Err(format!("unknown argument {other} (try --help)")),
        }
    }
    Ok(options)
}

fn main() -> ExitCode {
    match parse_args().and_then(|options| run(&options)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run(options: &Options) -> Result<(), String> {
    let text = fs::read_to_string(JOB_FILE)
        .map_err(|e| format!("cannot read {JOB_FILE} (run from the repo root): {e}"))?;
    let file: JobFile = ron::from_str(&text).map_err(|e| format!("{JOB_FILE}: {e}"))?;
    for name in &options.jobs {
        if !file.jobs.iter().any(|j| &j.name == name) {
            return Err(format!("no job named {name} in {JOB_FILE}"));
        }
    }

    let total = Instant::now();
    for job in &file.jobs {
        if !options.jobs.is_empty() && !options.jobs.contains(&job.name) {
            continue;
        }
        job.validate()?;
        let started = Instant::now();
        run_job(job, options.force)?;
        println!(
            "{}: done in {:.1} s",
            job.name,
            started.elapsed().as_secs_f64()
        );
    }
    println!(
        "all jobs finished in {:.1} s",
        total.elapsed().as_secs_f64()
    );
    Ok(())
}

/// Prints `label` and the time `f` took.
fn timed<T>(label: &str, f: impl FnOnce() -> T) -> T {
    let started = Instant::now();
    let value = f();
    println!("    {label}: {:.2} s", started.elapsed().as_secs_f64());
    value
}

fn run_job(job: &Job, force: bool) -> Result<(), String> {
    println!("{} [{:?}] {}", job.name, job.format, job.source.display());
    if !job.source.exists() {
        println!("  source missing, skipping (run `cargo run -p fetch_textures --release` first)");
        return Ok(());
    }

    let pending: Vec<&Tier> = job
        .tiers
        .iter()
        .filter(|tier| {
            let exists = job.output_path(tier).exists();
            if exists && !force {
                println!(
                    "  {} exists, skipping (--force to rebuild)",
                    job.output_path(tier).display()
                );
            }
            force || !exists
        })
        .collect();
    if pending.is_empty() {
        return Ok(());
    }

    let (src_w, src_h) = if job.normal_map.is_some() {
        source::height_dimensions(&job.source)?
    } else {
        source::dimensions(&job.source)?
    };
    println!("  source {src_w}x{src_h}");
    let sizes: Vec<(usize, usize)> = pending
        .iter()
        .map(|t| (t.width, job::tier_height(t.width, src_w, src_h)))
        .collect();
    for (tier, &(w, _)) in pending.iter().zip(&sizes) {
        if w > src_w {
            return Err(format!(
                "job {}: tier {} ({w} px) is wider than the source ({src_w} px)",
                job.name, tier.name
            ));
        }
    }
    let &(base_w, base_h) = sizes.iter().max().expect("pending is not empty");

    let base = timed(&format!("decode + resample to {base_w}x{base_h}"), || {
        if job.normal_map.is_some() {
            source::load_height(&job.source, base_w, base_h)
        } else {
            source::load(&job.source, job.transfer, base_w, base_h)
        }
    })?;
    let chain = timed("mip chain", || filter::mip_chain(base));
    let mut encoded: Vec<Option<Vec<u8>>> = vec![None; chain.len()];

    for (tier, &(w, h)) in pending.iter().zip(&sizes) {
        let path = job.output_path(tier);
        // Power-of-two tiers are a tail of the base chain: share its levels.
        let start = (0..chain.len()).find(|&l| (chain[l].width, chain[l].height) == (w, h));
        let levels: Vec<Vec<u8>> = match start {
            Some(start) => {
                for level in start..chain.len() {
                    if encoded[level].is_none() {
                        encoded[level] = Some(encode_level(&chain[level], job, level));
                    }
                }
                encoded[start..]
                    .iter()
                    .map(|l| l.clone().expect("encoded above"))
                    .collect()
            }
            None => {
                let own = filter::mip_chain(filter::resample(&chain[0], w, h));
                own.iter()
                    .enumerate()
                    .map(|(level, image)| encode_level(image, job, level))
                    .collect()
            }
        };
        let refs: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
        timed(&format!("write {}", path.display()), || {
            write_atomically(&path, |out| ktx_file::write(out, job.format, w, h, &refs))
        })
        .map_err(|e| format!("{}: {e}", path.display()))?;
        let bytes: usize = levels.iter().map(Vec::len).sum();
        println!(
            "  {} {w}x{h}, {} levels, {:.1} MiB",
            tier.name,
            levels.len(),
            bytes as f64 / 1_048_576.0
        );
    }
    Ok(())
}

/// Encodes one chain level. For normal-map jobs `image` is the height at
/// this level and the normals are derived from it first.
fn encode_level(image: &LinearImage, job: &Job, level: usize) -> Vec<u8> {
    let label = format!(
        "encode level {level} {}x{} {:?}",
        image.width, image.height, job.format
    );
    timed(&label, || match job.normal_map {
        Some(params) => encode::encode(&normal::from_height(image, params), job.format),
        None => encode::encode(image, job.format),
    })
}

/// Writes through a `.part` file and renames it into place, so an
/// interrupted run never leaves a truncated texture behind.
fn write_atomically(
    path: &Path,
    write: impl FnOnce(&mut io::BufWriter<fs::File>) -> io::Result<()>,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let partial = PathBuf::from(format!("{}.part", path.display()));
    let mut out = io::BufWriter::with_capacity(1 << 20, fs::File::create(&partial)?);
    write(&mut out)?;
    out.flush()?;
    drop(out);
    fs::rename(&partial, path)
}

#[cfg(test)]
mod pipeline_tests;
