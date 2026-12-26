/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Stitches the prepared takes of one loop ID into one long seamless loop.
//! Run after `prep_audio`.
//!
//! The takes (`assets/source/audio/prepared/<ID>_<NN>.wav`) are chained in
//! take order with equal-power crossfades (constant power for uncorrelated
//! material such as wind and rain), and the end is crossfaded into the
//! start, so the file repeats without a seam. Mono and stereo takes are
//! never mixed: each width is a separate set and the larger set is used
//! (stereo on a tie). If the set is shorter than the minimum length, pieces
//! of the takes, cut at changing places, are appended (each with its own
//! crossfade) until it is long enough, so no part repeats back to back.
//!
//! A sound the manifest marks `own_length` is not chained: its first take
//! is closed on itself at nearly its own length, trimmed by up to a
//! quarter of a second to where its end carries on into its start best,
//! with a crossfade that keeps the level: half a second, or a shorter
//! one where the ends are then alike (a steady tone). Its report gives
//! the sound's strongest low tones (an engine's firing) and the step in
//! level and in colour across the join against the steps elsewhere.
//!
//! The loop is written as 24-bit PCM to `assets/audio/<category>/<ID>.wav`,
//! with a report of the level in one-second windows across every seam.
//!
//! Usage (from the repo root):
//!
//! ```text
//! cargo run -p make_loop --release                   # every loop ID prepared
//! cargo run -p make_loop --release -- W01 W02        # some IDs
//! cargo run -p make_loop --release -- --crossfade 4  # seconds, 2 to 4
//! cargo run -p make_loop --release -- --min 60       # minimum length, s
//! ```

use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use audio_common::{
    AUDIO_DIR, MANIFEST, PREPARED_DIR,
    analysis::{band_levels, bands, loudness, rms_db, strongest_tones},
    dsp::{append_crossfaded, close_loop, close_own_loop},
    manifest::{Kind, Manifest, Sound},
    wav::{self, Audio},
};

const DEFAULT_CROSSFADE: f64 = 3.0;
const CROSSFADE_RANGE: (f64, f64) = (2.0, 4.0);
const DEFAULT_MIN_SECONDS: f64 = 60.0;
/// Length of an extension piece, seconds.
const PIECE_SECONDS: f64 = 12.0;
/// At each seam the outgoing piece may lose up to this much of its end and
/// the incoming piece of its start, in these steps, so the crossfade joins
/// stretches of similar level.
const MAX_TRIM_SECONDS: f64 = 3.0;
const TRIM_STEP_SECONDS: f64 = 0.25;
/// Where pieces are cut, as a share of the room in the take, round by round.
const PIECE_PLACES: [f64; 5] = [0.5, 0.2, 0.8, 0.35, 0.65];
/// An own-length loop: the crossfades tried, seconds, longest first, and
/// the most one is as a share of the take; a shorter one is used where it
/// makes the ends this alike; the most trimmed off the end, seconds.
const OWN_CROSSFADES: [f64; 4] = [0.5, 0.2, 0.08, 0.03];
const OWN_CROSSFADE_SHARE: f64 = 0.1;
const OWN_ALIKE: f64 = 0.8;
const OWN_MAX_TRIM: f64 = 0.25;
/// The windows the join of an own-length loop is measured in, seconds.
const SEAM_WINDOW: f64 = 0.1;
/// A join is to be checked by ear when its step is above these (dB of
/// level, dB of one band against the rest) and above nearly every step
/// elsewhere in the loop.
const SEAM_LEVEL_DB: f64 = 1.5;
const SEAM_COLOUR_DB: f64 = 3.0;
/// Where an own-length loop's strongest tones are looked for, Hz, and
/// how many are given.
const TONES_HZ: (f64, f64) = (12.0, 320.0);
const TONES: usize = 8;

struct Args {
    ids: Vec<String>,
    crossfade: f64,
    min_seconds: f64,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        ids: Vec::new(),
        crossfade: DEFAULT_CROSSFADE,
        min_seconds: DEFAULT_MIN_SECONDS,
    };
    let mut it = std::env::args().skip(1);
    let number = |it: &mut std::iter::Skip<std::env::Args>, name: &str| -> Result<f64, String> {
        let value = it.next().ok_or(format!("{name} needs a value"))?;
        value.parse().map_err(|_| format!("bad {name} {value}"))
    };
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--crossfade" => {
                args.crossfade =
                    number(&mut it, "--crossfade")?.clamp(CROSSFADE_RANGE.0, CROSSFADE_RANGE.1);
            }
            "--min" => args.min_seconds = number(&mut it, "--min")?,
            id if !id.starts_with('-') => args.ids.push(id.to_owned()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(args)
}

fn main() -> ExitCode {
    match parse_args().and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("make_loop: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), String> {
    let manifest = Manifest::load(Path::new(MANIFEST))?;
    let mut done = 0;
    for sound in manifest
        .elevenlabs
        .iter()
        .filter(|s| s.kind == Kind::Loop)
        .filter(|s| args.ids.is_empty() || args.ids.contains(&s.id))
    {
        let takes = prepared_takes(&sound.id)?;
        if takes.is_empty() {
            if !args.ids.is_empty() {
                println!("{}: no prepared takes (run prep_audio)", sound.id);
            }
            continue;
        }
        if sound.own_length {
            close_own(sound, &takes[0])?;
        } else {
            stitch(sound, &takes, &args)?;
        }
        done += 1;
    }
    println!("{done} loops written");
    Ok(())
}

fn prepared_takes(id: &str) -> Result<Vec<PathBuf>, String> {
    let prefix = format!("{id}_");
    let Ok(entries) = fs::read_dir(PREPARED_DIR) else {
        return Ok(Vec::new());
    };
    let mut takes: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "wav")
                && p.file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with(&prefix))
        })
        .collect();
    takes.sort();
    Ok(takes)
}

fn stitch(sound: &Sound, paths: &[PathBuf], args: &Args) -> Result<(), String> {
    let takes: Vec<(String, Audio)> = paths
        .iter()
        .map(|p| {
            let name = p
                .file_stem()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned());
            wav::read(p).map(|a| (name, a))
        })
        .collect::<Result<_, _>>()?;
    let (stereo, mono): (Vec<_>, Vec<_>) =
        takes.into_iter().partition(|(_, a)| a.channels.len() >= 2);
    let (set, other, width) = if stereo.len() >= mono.len() {
        (stereo, mono, "stereo")
    } else {
        (mono, stereo, "mono")
    };
    let names: Vec<&str> = set.iter().map(|(n, _)| n.as_str()).collect();
    if !other.is_empty() {
        let left: Vec<&str> = other.iter().map(|(n, _)| n.as_str()).collect();
        println!(
            "{}: {width} set {names:?}; not mixed with {left:?}",
            sound.id
        );
    }
    let rate = set[0].1.rate;
    let channels = set[0].1.channels.len();
    let overlap = (args.crossfade * f64::from(rate)) as usize;

    // The chain: every take, then middle pieces until long enough.
    let mut pieces: Vec<(String, Vec<Vec<f32>>)> = set
        .iter()
        .map(|(n, a)| (n.clone(), a.channels.clone()))
        .collect();
    let length = |pieces: &[Vec<Vec<f32>>]| {
        let total: usize = pieces.iter().map(|c| c[0].len()).sum();
        // n pieces in a circle have n seams.
        total.saturating_sub(pieces.len() * overlap)
    };
    let piece = (PIECE_SECONDS * f64::from(rate)) as usize;
    let min_frames = (args.min_seconds * f64::from(rate)) as usize;
    let max_trim = (MAX_TRIM_SECONDS * f64::from(rate)) as usize;
    let step = (TRIM_STEP_SECONDS * f64::from(rate)) as usize;
    let mut k = 0;
    let trimmed = loop {
        let trimmed = trim_for_seams(&pieces, overlap, max_trim, step);
        if length(&trimmed) >= min_frames {
            break trimmed;
        }
        // Take from each take in turn, starting with the second so a piece
        // never follows the take it came from; each round cuts at a new
        // place in the takes.
        let (name, audio) = &set[(k + 1) % set.len()];
        let n = audio.frames();
        let size = piece.min(n);
        let at = PIECE_PLACES[(k / set.len()) % PIECE_PLACES.len()];
        let start = ((n - size) as f64 * at) as usize;
        pieces.push((
            format!("{name}[{:.0}%]", at * 100.0),
            audio
                .channels
                .iter()
                .map(|c| c[start..start + size].to_vec())
                .collect(),
        ));
        k += 1;
        if k > 64 {
            return Err(format!(
                "{}: takes too short to reach the minimum",
                sound.id
            ));
        }
    };

    let mut out: Vec<Vec<f32>> = vec![Vec::new(); channels];
    let mut seams = Vec::new();
    for (i, piece) in trimmed.iter().enumerate() {
        if i > 0 {
            seams.push(out[0].len() - overlap.min(out[0].len()));
        }
        for (c, channel) in out.iter_mut().enumerate() {
            append_crossfaded(channel, &piece[c], if i == 0 { 0 } else { overlap });
        }
    }
    for channel in &mut out {
        close_loop(channel, overlap);
    }
    // Closing moves the tail into the head: the other seams keep their
    // place and the closing seam is at the start.
    seams.insert(0, 0);

    let audio = Audio::new(rate, out);
    let (lufs, peak) = loudness(&audio)?;
    let path = Path::new(AUDIO_DIR)
        .join(&sound.category)
        .join(format!("{}.wav", sound.id));
    wav::write_i24(&path, &audio)?;
    println!(
        "{} {}: {} {width} pieces {:?}, {:.1} s, {lufs:.1} LUFS, {peak:.1} dBTP -> {}",
        sound.id,
        sound.name,
        pieces.len(),
        pieces.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        audio.seconds(),
        path.display()
    );
    print_seams(&audio, &seams, overlap);
    Ok(())
}

/// Closes one take on itself at nearly its own length.
fn close_own(sound: &Sound, path: &Path) -> Result<(), String> {
    let take = wav::read(path)?;
    let rate = f64::from(take.rate);
    let max_trim = (OWN_MAX_TRIM * rate) as usize;
    let frames = |seconds: f64| (seconds.min(OWN_CROSSFADE_SHARE * take.seconds()) * rate) as usize;
    let close = |overlap: usize| {
        let mut channels = take.channels.clone();
        let (trim, likeness) = close_own_loop(&mut channels, overlap, max_trim);
        (channels, overlap, trim, likeness)
    };
    let (channels, overlap, trim, likeness) = OWN_CROSSFADES[1..]
        .iter()
        .map(|&seconds| close(frames(seconds)))
        .find(|closed| closed.3 >= OWN_ALIKE)
        .unwrap_or_else(|| close(frames(OWN_CROSSFADES[0])));
    let audio = Audio::new(take.rate, channels);
    let (lufs, peak) = loudness(&audio)?;
    let out = Path::new(AUDIO_DIR)
        .join(&sound.category)
        .join(format!("{}.wav", sound.id));
    wav::write_i24(&out, &audio)?;
    println!(
        "{} {}: own length, {} {:.2} s -> {:.2} s ({:.0} ms off the end, {:.0} ms crossfade, \
         ends alike {likeness:.2}), {}, {lufs:.1} LUFS, {peak:.1} dBTP -> {}",
        sound.id,
        sound.name,
        path.file_stem()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned()),
        take.seconds(),
        audio.seconds(),
        trim as f64 / rate * 1_000.0,
        overlap as f64 / rate * 1_000.0,
        if audio.channels.len() >= 2 {
            "stereo"
        } else {
            "mono"
        },
        out.display()
    );
    let tones: Vec<String> = strongest_tones(&audio, TONES_HZ.0, TONES_HZ.1, TONES)
        .iter()
        .map(|(hz, db)| format!("{hz:.1} Hz ({db:.0} dB)"))
        .collect();
    println!("    strongest tones: {}", tones.join(", "));
    print_own_seam(&audio, overlap);
    Ok(())
}

/// The step in level and in colour from each tenth of a second of a loop
/// to the next: the largest across the join (from the last window to the
/// end of the crossfade) against those of the rest.
fn print_own_seam(audio: &Audio, overlap: usize) {
    let window = (SEAM_WINDOW * f64::from(audio.rate)) as usize;
    let n = audio.frames();
    let count = n / window.max(1);
    if count < 4 {
        return;
    }
    let bands = bands(audio);
    // Each window's level, and each band's against it.
    let measured: Vec<(f64, [f64; 4])> = (0..count)
        .map(|at| {
            // The last window ends where the loop does.
            let start = if at + 1 == count {
                n - window
            } else {
                at * window
            };
            let levels = band_levels(&bands, start, window);
            let whole = 10.0
                * levels
                    .iter()
                    .map(|db| 10f64.powf(db / 10.0))
                    .sum::<f64>()
                    .log10();
            (whole, levels.map(|db| db - whole))
        })
        .collect();
    let step = |a: usize, b: usize| {
        let (from, to) = (&measured[a], &measured[b]);
        let colour = (0..4)
            // A band with next to nothing in it has no colour to change.
            .filter(|&band| from.1[band] > -30.0 || to.1[band] > -30.0)
            .map(|band| (to.1[band] - from.1[band]).abs())
            .fold(0.0, f64::max);
        ((to.0 - from.0).abs(), colour)
    };
    // The join's steps: into the first window and through the crossfade.
    let across = overlap.div_ceil(window) + 1;
    let (mut seam, mut rest) = ((0.0f64, 0.0f64), Vec::new());
    for at in 0..count {
        let (level, colour) = step(at, (at + 1) % count);
        if at + 1 == count || at < across {
            seam = (seam.0.max(level), seam.1.max(colour));
        } else {
            rest.push((level, colour));
        }
    }
    let nearly_all = |pick: fn(&(f64, f64)) -> f64| {
        let mut sorted: Vec<f64> = rest.iter().map(pick).collect();
        sorted.sort_by(f64::total_cmp);
        sorted.get(sorted.len() * 95 / 100).copied().unwrap_or(0.0)
    };
    let (level, colour) = (nearly_all(|step| step.0), nearly_all(|step| step.1));
    let check = seam.0 > level.max(SEAM_LEVEL_DB) || seam.1 > colour.max(SEAM_COLOUR_DB);
    println!(
        "    join: level step {:.1} dB, colour step {:.1} dB \
         (elsewhere, 95th percentile: {level:.1} dB, {colour:.1} dB){}",
        seam.0,
        seam.1,
        if check { "  CHECK" } else { "" }
    );
}

/// The pieces with their ends trimmed so that, at every seam (including
/// the closing one), the crossfade windows of the two sides are as close in
/// level as the search allows. Less trimming wins a tie.
fn trim_for_seams(
    pieces: &[(String, Vec<Vec<f32>>)],
    overlap: usize,
    max_trim: usize,
    step: usize,
) -> Vec<Vec<Vec<f32>>> {
    // Running sums of the squared samples, all channels, per piece.
    let energy: Vec<Vec<f64>> = pieces
        .iter()
        .map(|(_, channels)| {
            let mut sums = vec![0.0; channels[0].len() + 1];
            for i in 0..channels[0].len() {
                let e: f64 = channels.iter().map(|c| f64::from(c[i]).powi(2)).sum();
                sums[i + 1] = sums[i] + e;
            }
            sums
        })
        .collect();
    let level = |p: usize, start: usize| {
        let e = (energy[p][start + overlap] - energy[p][start]) / overlap as f64;
        10.0 * e.max(1e-24).log10()
    };
    let n = pieces.len();
    let mut head = vec![0usize; n];
    let mut tail = vec![0usize; n];
    for i in 0..n {
        let next = (i + 1) % n;
        let (len_a, len_b) = (energy[i].len() - 1, energy[next].len() - 1);
        // Keep at least a crossfade's worth between a piece's two cuts.
        let room_a = max_trim.min(len_a.saturating_sub(head[i] + 3 * overlap));
        let room_b = max_trim.min(len_b.saturating_sub(3 * overlap));
        let mut best = (f64::MAX, 0, 0);
        for ta in (0..=room_a).step_by(step.max(1)) {
            let a = level(i, len_a - ta - overlap);
            for tb in (0..=room_b).step_by(step.max(1)) {
                let cost = (a - level(next, tb)).abs() + 0.01 * (ta + tb) as f64 / step as f64;
                if cost < best.0 {
                    best = (cost, ta, tb);
                }
            }
        }
        tail[i] = best.1;
        if next != 0 {
            head[next] = best.2;
        } else {
            // The closing seam: the first piece's head is cut last.
            head[0] = best.2;
        }
    }
    pieces
        .iter()
        .enumerate()
        .map(|(i, (_, channels))| {
            channels
                .iter()
                .map(|c| c[head[i]..c.len() - tail[i]].to_vec())
                .collect()
        })
        .collect()
}

/// Largest level step between neighbouring one-second windows around each
/// seam (the closing seam wraps from the end to the start).
fn print_seams(audio: &Audio, seams: &[usize], overlap: usize) {
    let second = audio.rate as usize;
    let n = audio.frames();
    let mut worst = 0.0f64;
    for &seam in seams {
        let centre = seam + overlap / 2;
        let windows: Vec<f64> = (-3i64..3)
            .map(|w| {
                let start = (centre as i64 + w * second as i64).rem_euclid(n as i64) as usize;
                if start + second <= n {
                    rms_db(audio, start, second)
                } else {
                    // A window across the wrap.
                    let first = n - start;
                    let a = rms_db(audio, start, first);
                    let b = rms_db(audio, 0, second - first);
                    let power = (10f64.powf(a / 10.0) * first as f64
                        + 10f64.powf(b / 10.0) * (second - first) as f64)
                        / second as f64;
                    10.0 * power.max(1e-24).log10()
                }
            })
            .collect();
        let step = windows
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f64::max);
        worst = worst.max(step);
    }
    // The same measure everywhere in the file, for scale: windowed sounds
    // such as buffeting or birdsong move by several dB on their own.
    let steps: Vec<f64> = (0..n / second)
        .map(|i| rms_db(audio, i * second, second))
        .collect::<Vec<_>>()
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .collect();
    let mut sorted = steps.clone();
    sorted.sort_by(f64::total_cmp);
    let typical = sorted.get(sorted.len() * 95 / 100).copied().unwrap_or(0.0);
    let largest = sorted.last().copied().unwrap_or(0.0);
    println!(
        "    {} seams, largest 1 s level step across a seam {worst:.1} dB \
         (anywhere: 95th percentile {typical:.1} dB, largest {largest:.1} dB){}",
        seams.len(),
        if worst > largest.max(3.0) {
            "  CHECK"
        } else {
            ""
        }
    );
}
