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
//! each level's normals from the height at that level. Star-bake jobs scale
//! the Milky Way source to physical radiance and splat the Bright Star
//! Catalogue into the base level before the chain is built.
//!
//! A job with `layers` writes a texture array: each layer goes through the
//! same pipeline on its own and the levels are stacked. A layer whose
//! source has not been fetched yet is a flat stand-in, and the array is
//! rebuilt on the next run after its source arrives (any source newer than
//! the output rebuilds it).
//!
//! After the jobs, each of the file's `stacks` lays one tier of an `each`
//! job's outputs into the layers of a texture array (`stack`).
//!
//! Usage (from the repo root):
//!
//! ```text
//! cargo run -p compress_textures --release                 # all jobs
//! cargo run -p compress_textures --release -- --job moon   # one job
//! cargo run -p compress_textures --release -- --force      # overwrite outputs
//! cargo run -p compress_textures --release -- --preview d  # also write leaf atlases to d as PNG
//! ```

mod alpha;
mod color;
mod encode;
mod filter;
mod format;
mod job;
mod ktx_file;
mod leaves;
mod normal;
mod pack;
mod source;
mod stack;
mod starfield;
mod strips;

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
    /// Where to write assembled leaf atlases as PNG, for checking them.
    preview: Option<PathBuf>,
}

fn parse_args() -> Result<Options, String> {
    let mut options = Options {
        jobs: Vec::new(),
        force: false,
        preview: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--force" => options.force = true,
            "--job" => options
                .jobs
                .push(args.next().ok_or("--job needs a job name")?),
            "--preview" => {
                options.preview = Some(PathBuf::from(
                    args.next().ok_or("--preview needs a directory")?,
                ));
            }
            "--help" | "-h" => {
                println!("usage: compress_textures [--job <name>]... [--force] [--preview <dir>]");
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
    let jobs = file.expanded();
    // A name selects a job, or with a trailing `*` every job starting so.
    let named = |name: &String, job: &str| match name.strip_suffix('*') {
        Some(prefix) => job.starts_with(prefix),
        None => job == name,
    };
    let selected =
        |job: &str| options.jobs.is_empty() || options.jobs.iter().any(|n| named(n, job));
    for name in &options.jobs {
        let found = jobs.iter().any(|j| named(name, &j.name))
            || file.stacks.iter().any(|s| named(name, &s.name));
        if !found {
            return Err(format!("no job named {name} in {JOB_FILE}"));
        }
    }

    let total = Instant::now();
    for job in &jobs {
        if !selected(&job.name) {
            continue;
        }
        job.validate()?;
        let started = Instant::now();
        run_job(job, options.force, options.preview.as_deref())?;
        println!(
            "{}: done in {:.1} s",
            job.name,
            started.elapsed().as_secs_f64()
        );
    }
    for stack in file.stacks.iter().filter(|stack| selected(&stack.name)) {
        stack.run(&file, options.force)?;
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

fn run_job(job: &Job, force: bool, preview: Option<&Path>) -> Result<(), String> {
    if let Some(layers) = &job.layers {
        return run_array(job, layers, force);
    }
    println!("{} [{:?}] {}", job.name, job.format, job.source.display());
    let missing = if job.source.exists() {
        job.pack
            .as_ref()
            .and_then(pack::Pack::missing)
            .or_else(|| job.leaves.as_ref().and_then(leaves::Leaves::missing))
    } else {
        Some(job.source.as_path())
    };
    if let Some(path) = missing {
        println!(
            "  {} missing, skipping (run `cargo run -p fetch_textures --release` first)",
            path.display()
        );
        return Ok(());
    }

    let tier_missing = |tier: &Tier| !job.output_path(tier).exists();
    // A bake's tiers and calibration come from one pass: rebuild all or none.
    let coupled = job.star_bake.as_ref().is_some_and(|bake| {
        !bake.calibration_output.exists() || job.tiers.iter().any(tier_missing)
    });
    if coupled && !force {
        println!("  baked outputs incomplete: rebuilding the tiers and the calibration");
    }
    // The plain copy comes from the same pass as the tiers.
    let coupled = coupled || job.plain.as_ref().is_some_and(|path| !path.exists());
    let pending: Vec<&Tier> = job
        .tiers
        .iter()
        .filter(|tier| {
            let rebuild = force || coupled || tier_missing(tier);
            if !rebuild {
                println!(
                    "  {} exists, skipping (--force to rebuild)",
                    job.output_path(tier).display()
                );
            }
            rebuild
        })
        .collect();
    if pending.is_empty() {
        return Ok(());
    }

    let source_size = if job.normal_map.is_some() {
        source::height_dimensions(&job.source)?
    } else {
        source::dimensions(&job.source)?
    };
    println!("  source {}x{}", source_size.0, source_size.1);
    // Strip jobs build their tiers from the strip atlas.
    let (src_w, src_h) = match &job.strips {
        Some(strips) => {
            strips
                .validate(source_size)
                .map_err(|e| format!("job {}: {e}", job.name))?;
            let size = strips.output_size();
            println!("  strip atlas {}x{}", size.0, size.1);
            size
        }
        None => source_size,
    };
    let leaf_layout = job
        .leaves
        .as_ref()
        .map(|leaves| leaves.layout())
        .transpose()
        .map_err(|e| format!("job {}: {e}", job.name))?;
    let (src_w, src_h) = match &leaf_layout {
        Some(layout) => {
            let size = layout.size();
            println!("  leaf atlas {}x{}", size.0, size.1);
            size
        }
        None => (src_w, src_h),
    };
    let sizes: Vec<(usize, usize)> = pending
        .iter()
        .map(|t| job::tier_size(t.width, src_w, src_h))
        .collect();
    for (tier, &(w, _)) in pending.iter().zip(&sizes) {
        if w > src_w {
            return Err(format!(
                "job {}: tier {} ({w} px) is wider than the source ({src_w} px)",
                job.name, tier.name
            ));
        }
    }
    let (base_w, base_h) = sizes.iter().copied().max().expect("a tier is pending");

    let load = |width: usize, height: usize| {
        if job.normal_map.is_some() {
            source::load_height(&job.source, width, height)
        } else if let Some(pack) = &job.pack {
            pack::load(&job.source, pack, width, height)
        } else {
            source::load(&job.source, job.transfer, width, height)
        }
    };
    let base = if let Some(bake) = &job.star_bake {
        star_bake(job, bake, (src_w, src_h), (base_w, base_h))?
    } else if let Some(strips) = &job.strips {
        let (full_w, full_h) = source_size;
        let full = timed(&format!("decode {full_w}x{full_h}"), || {
            load(full_w, full_h)
        })?;
        let atlas = timed("cut strips", || strips.assemble(&full));
        drop(full);
        if (atlas.width, atlas.height) == (base_w, base_h) {
            atlas
        } else {
            filter::resample(&atlas, base_w, base_h)
        }
    } else if let (Some(leaves), Some(layout)) = (&job.leaves, &leaf_layout) {
        let (full_w, full_h) = source_size;
        let full = timed(&format!("decode {full_w}x{full_h}"), || {
            load(full_w, full_h)
        })?;
        let opacity = source::load_channel(&leaves.opacity, full_w, full_h)?;
        let atlas = timed("build leaf atlas", || {
            leaves.assemble(layout, &full, &opacity, job.rgb_normal)
        })
        .map_err(|e| format!("job {}: {e}", job.name))?;
        drop(full);
        if let Some(dir) = preview {
            write_preview(dir, job, &atlas)?;
        }
        if (atlas.width, atlas.height) == (base_w, base_h) {
            atlas
        } else {
            filter::resample(&atlas, base_w, base_h)
        }
    } else {
        timed(&format!("decode + resample to {base_w}x{base_h}"), || {
            load(base_w, base_h)
        })?
    };
    if let Some(path) = &job.plain {
        write_png(path, job, &base, 1024)?;
        println!("  plain copy {}", path.display());
    }
    let alpha_chain = job
        .alpha
        .map(|alpha| {
            source::load_alpha(&job.source, base_w, base_h)
                .map(|base| timed("alpha chain", || alpha.chain(base)))
        })
        .transpose()?;
    let chain = match (&job.alpha, &alpha_chain) {
        // Clear texels with no colour of their own: see `alpha`.
        (Some(alpha), Some(levels)) if alpha.spread => timed("mip chain, colour by alpha", || {
            alpha::spread_chain(base, levels)
        }),
        _ => timed("mip chain", || filter::mip_chain(base)),
    };
    let mut encoded: Vec<Option<Vec<u8>>> = vec![None; chain.len()];

    for (tier, &(w, h)) in pending.iter().zip(&sizes) {
        let path = job.output_path(tier);
        // Power-of-two tiers are a tail of the base chain: share its levels.
        let start = (0..chain.len()).find(|&l| (chain[l].width, chain[l].height) == (w, h));
        let levels: Vec<Vec<u8>> = match start {
            Some(start) => {
                for level in start..chain.len() {
                    if encoded[level].is_none() {
                        let alpha = alpha_chain.as_ref().map(|a| &a[level]);
                        encoded[level] = Some(encode_level(&chain[level], alpha, job, level));
                    }
                }
                encoded[start..]
                    .iter()
                    .map(|l| l.clone().expect("encoded above"))
                    .collect()
            }
            None => {
                let own = filter::mip_chain(filter::resample(&chain[0], w, h));
                let own_alpha = job
                    .alpha
                    .zip(alpha_chain.as_ref())
                    .map(|(alpha, a)| alpha.chain(filter::resample(&a[0], w, h)));
                own.iter()
                    .enumerate()
                    .map(|(level, image)| {
                        let alpha = own_alpha.as_ref().map(|a| &a[level]);
                        encode_level(image, alpha, job, level)
                    })
                    .collect()
            }
        };
        let refs: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
        timed(&format!("write {}", path.display()), || {
            write_atomically(&path, |out| {
                ktx_file::write(out, job.format, w, h, 0, &refs)
            })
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

/// The files a plain or packed job reads.
fn sources(job: &Job) -> Vec<&Path> {
    let mut paths = vec![job.source.as_path()];
    if let Some(pack) = &job.pack {
        paths.extend([pack.green.as_path(), pack.blue.as_path()]);
    }
    paths
}

/// What a layer holds until its source is fetched: a flat mid grey, a
/// flat normal, or rough, unoccluded ground at mid height.
fn stand_in(job: &Job, width: usize, height: usize) -> LinearImage {
    let texel = if job.rgb_normal {
        [0.5, 0.5, 1.0]
    } else if job.pack.is_some() {
        [0.8, 1.0, 0.5]
    } else {
        [0.2, 0.2, 0.2]
    };
    LinearImage {
        width,
        height,
        channels: 3,
        data: texel.repeat(width * height),
    }
}

/// The levels of an array from `start` on: each level's layers one after
/// another. `chains[layer][level]` is that layer's encoded level.
fn stack_layers(chains: &[Vec<Vec<u8>>], start: usize) -> Vec<Vec<u8>> {
    (start..chains[0].len())
        .map(|level| {
            chains
                .iter()
                .flat_map(|chain| chain[level].iter().copied())
                .collect()
        })
        .collect()
}

/// A job with `layers`: one texture array per tier.
fn run_array(job: &Job, layers: &[(String, String)], force: bool) -> Result<(), String> {
    println!("{} [{:?}] {} layers", job.name, job.format, layers.len());
    let jobs: Vec<Job> = layers.iter().map(|(id, res)| job.layer(id, res)).collect();
    let fetched: Vec<bool> = jobs
        .iter()
        .map(|layer| sources(layer).iter().all(|path| path.exists()))
        .collect();
    if !fetched.contains(&true) {
        println!(
            "  no layer's source is there, skipping (run `cargo run -p fetch_textures --release` first)"
        );
        return Ok(());
    }
    for ((id, _), _) in layers
        .iter()
        .zip(&fetched)
        .filter(|(_, fetched)| !**fetched)
    {
        println!("  WARNING: {id} is not fetched: its layer is a flat stand-in until it is");
    }

    // An array is rebuilt when a source is newer than it: a layer fetched
    // since takes the place of its stand-in.
    let modified = |path: &Path| fs::metadata(path).and_then(|meta| meta.modified()).ok();
    let newest = jobs
        .iter()
        .zip(&fetched)
        .filter(|(_, fetched)| **fetched)
        .flat_map(|(layer, _)| sources(layer))
        .filter_map(modified)
        .max();
    let pending: Vec<&Tier> = job
        .tiers
        .iter()
        .filter(|tier| {
            let path = job.output_path(tier);
            let stale = modified(&path).is_none_or(|written| newest.is_some_and(|n| n > written));
            if !force && !stale {
                println!(
                    "  {} is up to date, skipping (--force to rebuild)",
                    path.display()
                );
            }
            force || stale
        })
        .collect();
    if pending.is_empty() {
        return Ok(());
    }

    // Every layer is square and as large as the largest tier.
    let base = pending
        .iter()
        .map(|tier| tier.width)
        .max()
        .expect("a tier is pending");
    for (layer, _) in jobs.iter().zip(&fetched).filter(|(_, fetched)| **fetched) {
        for path in sources(layer) {
            let (w, h) = source::dimensions(path)?;
            if w != h || w < base {
                return Err(format!(
                    "job {}: {} is {w}x{h}; an array's layers are square and at least {base} wide",
                    job.name,
                    path.display()
                ));
            }
        }
    }
    let count = filter::mip_count(base, base);
    for tier in &pending {
        if !tier.width.is_power_of_two() || tier.width > base {
            return Err(format!(
                "job {}: tier {} of an array must be a power of two",
                job.name, tier.name
            ));
        }
    }

    // One layer at a time: the float chain of an 8K layer is a gigabyte.
    let mut chains: Vec<Vec<Vec<u8>>> = Vec::with_capacity(jobs.len());
    for ((layer, fetched), (id, _)) in jobs.iter().zip(&fetched).zip(layers) {
        let started = Instant::now();
        let image = if !*fetched {
            stand_in(layer, base, base)
        } else if let Some(pack) = &layer.pack {
            pack::load(&layer.source, pack, base, base)?
        } else {
            source::load(&layer.source, layer.transfer, base, base)?
        };
        let chain = filter::mip_chain(image);
        chains.push(
            chain
                .iter()
                .map(|level| {
                    if layer.rgb_normal {
                        encode::encode(&normal::from_rgb(level, layer.flip_green), layer.format)
                    } else {
                        encode::encode(level, layer.format)
                    }
                })
                .collect(),
        );
        println!("    layer {id}: {:.1} s", started.elapsed().as_secs_f64());
    }

    for tier in pending {
        let path = job.output_path(tier);
        let start = count - filter::mip_count(tier.width, tier.width);
        let levels = stack_layers(&chains, start);
        let refs: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
        write_atomically(&path, |out| {
            ktx_file::write(out, job.format, tier.width, tier.width, jobs.len(), &refs)
        })
        .map_err(|e| format!("{}: {e}", path.display()))?;
        let bytes: usize = levels.iter().map(Vec::len).sum();
        println!(
            "  {} {0}x{0} x {} layers, {} levels, {:.1} MiB",
            tier.name,
            jobs.len(),
            levels.len(),
            bytes as f64 / 1_048_576.0,
        );
    }
    Ok(())
}

/// Streams the faint layer, bakes the catalogue into it and writes the
/// calibration file. Returns the baked base level.
fn star_bake(
    job: &Job,
    bake: &starfield::StarBake,
    source_size: (usize, usize),
    (base_w, base_h): (usize, usize),
) -> Result<LinearImage, String> {
    let catalog = timed("read catalogue", || starfield::load_catalog(&bake.catalog))?;
    let (faint, stats) = timed(&format!("stream + resample to {base_w}x{base_h}"), || {
        source::load_hdr(&job.source, base_w, base_h)
    })?;
    let source = starfield::source_stats(&stats, source_size);
    let (base, report) = timed("bake (anchor, splat, self-check)", || {
        starfield::bake(faint, source, &catalog, bake)
    })?;
    starfield::print_report(&stats, &report);
    let text = starfield::to_ron(&report)?;
    write_atomically(&bake.calibration_output, |out| {
        out.write_all(text.as_bytes())
    })
    .map_err(|e| format!("{}: {e}", bake.calibration_output.display()))?;
    println!("  wrote {}", bake.calibration_output.display());
    Ok(base)
}

/// Encodes one chain level. For height-derived normal maps `image` is the
/// height at this level and the normals are derived from it first; RGB
/// normal maps are renormalised first. `alpha` is the level's alpha for a
/// cut-out colour map.
fn encode_level(
    image: &LinearImage,
    alpha: Option<&LinearImage>,
    job: &Job,
    level: usize,
) -> Vec<u8> {
    let label = format!(
        "encode level {level} {}x{} {:?}",
        image.width, image.height, job.format
    );
    timed(&label, || match job.normal_map {
        Some(params) => encode::encode(&normal::from_height(image, params), job.format),
        None if job.rgb_normal => {
            encode::encode(&normal::from_rgb(image, job.flip_green), job.format)
        }
        None => match alpha {
            Some(alpha) => encode::encode_with_alpha(image, alpha),
            None => encode::encode(image, job.format),
        },
    })
}

/// Saves a leaf atlas as an 8-bit PNG, at most 2048 px wide, to look at.
fn write_preview(dir: &Path, job: &Job, atlas: &LinearImage) -> Result<(), String> {
    let path = dir.join(format!("{}.png", job.name));
    write_png(&path, job, atlas, 2048)?;
    println!("  preview {}", path.display());
    Ok(())
}

/// Saves `image` as an 8-bit RGB PNG at most `max_width` wide, in the
/// job's transfer.
fn write_png(path: &Path, job: &Job, image: &LinearImage, max_width: usize) -> Result<(), String> {
    let width = image.width.min(max_width);
    let height = job::tier_height(width, image.width, image.height);
    let small = filter::resample(image, width, height);
    let srgb = job.transfer == color::Transfer::Srgb;
    let to_byte = |v: f32| {
        if srgb {
            color::linear_to_srgb_u8(v)
        } else {
            (v.clamp(0.0, 1.0) * 255.0).round() as u8
        }
    };
    let channels = small.channels;
    let bytes: Vec<u8> = small
        .data
        .chunks(channels)
        .flat_map(|texel| {
            let at = |c: usize| to_byte(texel[c.min(channels - 1)]);
            [at(0), at(1), at(2)]
        })
        .collect();
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    image::save_buffer(
        path,
        &bytes,
        width as u32,
        height as u32,
        image::ExtendedColorType::Rgb8,
    )
    .map_err(|e| format!("{}: {e}", path.display()))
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
