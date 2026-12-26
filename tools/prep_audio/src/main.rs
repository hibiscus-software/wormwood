/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Prepares the ElevenLabs takes (`docs/handoffs/05-weather-wind-audio.md`,
//! "Preparing ElevenLabs takes"). Run after `fetch_audio`, before
//! `make_loop`. The untouched deliveries under
//! `assets/source/audio/elevenlabs/` are only read.
//!
//! For every ID in the manifest:
//!
//! 1. Takes are numbered in file-name order per delivery and picked as the
//!    manifest says; kept takes are renamed `<ID>_<NN>`.
//! 2. Each take is measured: integrated loudness (BS.1770), true peak,
//!    samples at full scale, stereo correlation, share of energy below
//!    80 Hz, levels of the first and last two seconds and of the last
//!    100 ms, and (one-shots) the number of events.
//! 3. A take with correlation above 0.97 becomes mono. More than a third of
//!    the energy below 80 Hz gets a 70 Hz, 12 dB per octave high-pass unless
//!    the manifest keeps the low end. One-shots get a 5 ms fade-in, and a
//!    fade-out when their last 100 ms is above -60 dBFS. Loop takes whose
//!    start and end levels differ by more than 6 dB are skipped; one-shots
//!    of a `single_onset` ID with more than one event are set aside.
//!    A sound with a `cut` makes a take of each window of each take (one
//!    tick out of a take of a relay ticking); a loop that keeps its `own_length`
//!    is never skipped for its edges, which are only reported.
//! 4. Loop takes are normalised one by one to -28 LUFS, one-shots as a group
//!    so the loudest take peaks at -1 dBTP; a gain never pushes a true peak
//!    above -1 dBTP. Nothing is limited or clipped.
//!
//! Loop takes go to `assets/source/audio/prepared/<ID>_<NN>.wav` (32-bit
//! float) for `make_loop`; one-shots go straight to
//! `assets/audio/<category>/<ID>/<ID>_<NN>.wav` (24-bit). The report is
//! printed and written to `assets/source/audio/prepared/report.csv`.
//!
//! Usage (from the repo root):
//!
//! ```text
//! cargo run -p prep_audio --release               # every ID
//! cargo run -p prep_audio --release -- W01 W02    # some IDs
//! cargo run -p prep_audio --release -- --stage 5  # IDs a stage uses
//! cargo run -p prep_audio --release -- --dry-run  # report only
//! cargo run -p prep_audio --release -- --onsets   # and where events begin
//! ```

use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::Mutex,
};

use audio_common::{
    AUDIO_DIR, ELEVENLABS_DIR, MANIFEST, PREPARED_DIR, SAMPLE_RATE,
    analysis::{
        count_onsets, edge_levels, loudness, low_share, onset_times, rms_db, stereo_correlation,
    },
    dsp::{fade_in, fade_out, highpass_12db},
    manifest::{Delivery, Kind, Manifest, Sound},
    wav::{self, Audio},
};

/// Loop takes are normalised to this integrated loudness...
const LOOP_TARGET_LUFS: f64 = -28.0;
/// ...and no gain may push a true peak above this.
const CEILING_DBTP: f64 = -1.0;
/// Correlation above which a take is mono.
const MONO_CORRELATION: f64 = 0.97;
/// Rumble: more than this share of the energy below `RUMBLE_SPLIT_HZ`...
const RUMBLE_SHARE: f64 = 1.0 / 3.0;
const RUMBLE_SPLIT_HZ: f64 = 80.0;
/// ...gets a high-pass here.
const HIGHPASS_HZ: f64 = 70.0;
/// Loop edges: window and largest allowed start-end difference.
const EDGE_SECONDS: f64 = 2.0;
const EDGE_TOLERANCE_DB: f64 = 6.0;
/// One-shot fades.
const FADE_IN_SECONDS: f64 = 0.005;
const TAIL_SECONDS: f64 = 0.1;
const TAIL_THRESHOLD_DB: f64 = -60.0;
const FADE_OUT_SECONDS: (f64, f64) = (0.3, 1.0);
/// Two events are separate when the level between them is this far below.
const ONSET_SEPARATION_DB: f64 = 12.0;
/// A cut begins this long before the first sample of its window that is
/// within [`CUT_SOUND_DB`] of the window's loudest, seconds.
const CUT_LEAD_SECONDS: f64 = 0.003;
const CUT_SOUND_DB: f64 = -20.0;

struct Args {
    ids: Vec<String>,
    stage: Option<u32>,
    dry_run: bool,
    /// Print where each take's events begin, for choosing a `cut`.
    onsets: bool,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        ids: Vec::new(),
        stage: None,
        dry_run: false,
        onsets: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--stage" => {
                let value = it.next().ok_or("--stage needs a number")?;
                args.stage = Some(value.parse().map_err(|_| format!("bad stage {value}"))?);
            }
            "--dry-run" => args.dry_run = true,
            "--onsets" => args.onsets = true,
            id if !id.starts_with('-') => args.ids.push(id.to_owned()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    Ok(args)
}

/// One delivered take.
#[derive(Clone)]
struct Take {
    /// `First` or `Second` delivery, 1-based number in file-name order.
    delivery: Delivery,
    number: u32,
    path: PathBuf,
}

/// Measurements of one take as delivered.
struct Measured {
    lufs: f64,
    true_peak: f64,
    full_scale: usize,
    correlation: f64,
    low_share: f64,
    start_db: f64,
    end_db: f64,
    tail_db: f64,
    onsets: usize,
    seconds: f64,
    channels: usize,
}

/// What happens to a take.
struct Plan {
    take: Take,
    measured: Measured,
    audio: Audio,
    mono: bool,
    highpass: bool,
    fade_out: Option<f64>,
    /// Where its events begin as delivered, seconds.
    onsets: Vec<f64>,
    /// Why the take is not used.
    dropped: Option<String>,
    /// New name, once numbered.
    name: String,
    gain_db: f64,
    final_lufs: f64,
    final_peak: f64,
}

fn main() -> ExitCode {
    match parse_args().and_then(run) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("prep_audio: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Args) -> Result<(), String> {
    let manifest = Manifest::load(Path::new(MANIFEST))?;
    let sounds: Vec<&Sound> = manifest
        .elevenlabs
        .iter()
        .filter(|s| args.ids.is_empty() || args.ids.contains(&s.id))
        .filter(|s| args.stage.is_none_or(|stage| s.stage == stage))
        .collect();
    if sounds.is_empty() {
        return Err("no sounds selected".into());
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let queue = Mutex::new(sounds.into_iter());
    let results = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let Some(sound) = queue.lock().expect("queue").next() else {
                        break;
                    };
                    let result = prepare(sound, args.dry_run);
                    results
                        .lock()
                        .expect("results")
                        .push((sound.id.clone(), result));
                }
            });
        }
    });
    let mut results = results.into_inner().expect("results");
    results.sort_by(|a, b| a.0.cmp(&b.0));

    let mut csv = String::from(
        "file,source,kind,seconds,channels_in,lufs_in,true_peak_in,full_scale_samples,\
         correlation,share_below_80hz,start_db,end_db,tail_db,onsets,mono,highpass,\
         fade_out_s,gain_db,lufs_out,true_peak_out,status\n",
    );
    let mut failed = false;
    for (id, result) in &results {
        match result {
            Ok((sound, plans)) => {
                print_sound(sound, plans, &mut csv);
                if args.onsets {
                    for plan in plans {
                        let times: Vec<String> = plan
                            .onsets
                            .iter()
                            .map(|seconds| format!("{seconds:.2}"))
                            .collect();
                        println!("    events of {} at {} s", plan.name, times.join(", "));
                    }
                }
            }
            Err(e) => {
                failed = true;
                eprintln!("{id}: {e}");
            }
        }
    }
    if !args.dry_run {
        fs::create_dir_all(PREPARED_DIR).map_err(|e| e.to_string())?;
        let path = Path::new(PREPARED_DIR).join("report.csv");
        fs::write(&path, csv).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("report written to {}", path.display());
    }
    if failed {
        Err("some sounds failed".into())
    } else {
        Ok(())
    }
}

fn takes(sound: &Sound) -> Result<Vec<Take>, String> {
    let mut out = Vec::new();
    for delivery in [Delivery::First, Delivery::Second] {
        let dir = Path::new(ELEVENLABS_DIR)
            .join(delivery.folder())
            .join(&sound.id);
        if !dir.is_dir() {
            continue;
        }
        let mut files: Vec<PathBuf> = fs::read_dir(&dir)
            .map_err(|e| format!("{}: {e}", dir.display()))?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav")))
            .collect();
        files.sort();
        for (i, path) in files.into_iter().enumerate() {
            let number = i as u32 + 1;
            if sound.takes.uses(delivery, number) {
                out.push(Take {
                    delivery,
                    number,
                    path,
                });
            }
        }
    }
    if out.is_empty() {
        return Err(format!(
            "no takes under {ELEVENLABS_DIR}/*/{} (run fetch_audio)",
            sound.id
        ));
    }
    Ok(out)
}

fn measure(audio: &Audio) -> Result<Measured, String> {
    let (lufs, true_peak) = loudness(audio)?;
    let (start_db, end_db) = edge_levels(audio, EDGE_SECONDS);
    let tail = (TAIL_SECONDS * f64::from(audio.rate)) as usize;
    Ok(Measured {
        lufs,
        true_peak,
        full_scale: audio.full_scale_samples,
        correlation: stereo_correlation(audio),
        low_share: low_share(audio, RUMBLE_SPLIT_HZ),
        start_db,
        end_db,
        tail_db: rms_db(audio, audio.frames().saturating_sub(tail), tail),
        onsets: count_onsets(audio, ONSET_SEPARATION_DB),
        seconds: audio.seconds(),
        channels: audio.channels.len(),
    })
}

fn prepare(sound: &Sound, dry_run: bool) -> Result<(Sound, Vec<Plan>), String> {
    let mut plans = Vec::new();
    let mut delivered = Vec::new();
    for take in takes(sound)? {
        let audio = wav::read(&take.path)?;
        if sound.cut.is_empty() {
            delivered.push((take, audio));
        } else {
            for &window in &sound.cut {
                delivered.push((take.clone(), cut_out(&audio, window)));
            }
        }
    }
    for (take, audio) in delivered {
        if audio.rate != SAMPLE_RATE {
            return Err(format!(
                "{}: {} Hz, expected {SAMPLE_RATE}",
                take.path.display(),
                audio.rate
            ));
        }
        let measured = measure(&audio)?;
        let mono = measured.correlation > MONO_CORRELATION;
        let highpass = !sound.keep_low && measured.low_share > RUMBLE_SHARE;
        let one_shot = sound.kind == Kind::OneShot;
        let fade_out = (one_shot && measured.tail_db > TAIL_THRESHOLD_DB)
            .then(|| (0.1 * measured.seconds).clamp(FADE_OUT_SECONDS.0, FADE_OUT_SECONDS.1));
        let dropped = if !one_shot
            && !sound.own_length
            && (measured.start_db - measured.end_db).abs() > EDGE_TOLERANCE_DB
        {
            Some(format!(
                "skipped: start and end differ by {:.1} dB",
                (measured.start_db - measured.end_db).abs()
            ))
        } else if one_shot
            && sound.single_onset
            && measured.onsets > 1
            && !sound.approved.contains(&(take.delivery, take.number))
        {
            Some(format!("set aside: {} events", measured.onsets))
        } else {
            None
        };
        let onsets = onset_times(&audio, ONSET_SEPARATION_DB);
        plans.push(Plan {
            take,
            measured,
            audio,
            mono,
            highpass,
            fade_out,
            onsets,
            dropped,
            name: String::new(),
            gain_db: 0.0,
            final_lufs: f64::NAN,
            final_peak: f64::NAN,
        });
    }

    // Number the kept takes and process them.
    let mut number = 0;
    for plan in plans.iter_mut().filter(|p| p.dropped.is_none()) {
        number += 1;
        plan.name = format!("{}_{number:02}", sound.id);
        let audio = &mut plan.audio;
        if plan.mono {
            audio.to_mono();
        }
        if plan.highpass {
            for channel in &mut audio.channels {
                highpass_12db(channel, audio.rate, HIGHPASS_HZ);
            }
        }
        if sound.kind == Kind::OneShot {
            let rate = f64::from(audio.rate);
            for channel in &mut audio.channels {
                fade_in(channel, (FADE_IN_SECONDS * rate) as usize);
                if let Some(seconds) = plan.fade_out {
                    fade_out(channel, (seconds * rate) as usize);
                }
            }
        }
        let (lufs, peak) = loudness(audio)?;
        plan.final_lufs = lufs;
        plan.final_peak = peak;
    }

    // Gains: loops one by one, one-shots as a group.
    let kept = || plans.iter().filter(|p| p.dropped.is_none());
    let group_gain = CEILING_DBTP - kept().map(|p| p.final_peak).fold(f64::MIN, f64::max);
    for plan in plans.iter_mut().filter(|p| p.dropped.is_none()) {
        plan.gain_db = match sound.kind {
            Kind::Loop => (LOOP_TARGET_LUFS - plan.final_lufs).min(CEILING_DBTP - plan.final_peak),
            Kind::OneShot => group_gain,
        };
        plan.audio.apply_gain_db(plan.gain_db);
        plan.final_lufs += plan.gain_db;
        plan.final_peak += plan.gain_db;
    }

    if !dry_run {
        write(sound, &plans)?;
    }
    Ok((sound.clone(), plans))
}

/// The part of a take between two of its seconds, from where the sound
/// in it begins.
fn cut_out(audio: &Audio, (from, to): (f64, f64)) -> Audio {
    let frame = |seconds: f64| ((seconds * f64::from(audio.rate)) as usize).min(audio.frames());
    let (from, to) = (frame(from), frame(to));
    let level = |at: usize| {
        audio
            .channels
            .iter()
            .fold(0.0f32, |most, channel| most.max(channel[at].abs()))
    };
    let loudest = (from..to).map(level).fold(0.0, f32::max);
    let sounds = loudest * 10f32.powf(CUT_SOUND_DB as f32 / 20.0);
    let begins = (from..to).find(|&at| level(at) >= sounds).unwrap_or(from);
    let lead = (CUT_LEAD_SECONDS * f64::from(audio.rate)) as usize;
    let from = begins.saturating_sub(lead).max(from);
    Audio::new(
        audio.rate,
        audio
            .channels
            .iter()
            .map(|channel| channel[from..to].to_vec())
            .collect(),
    )
}

fn one_shot_dir(sound: &Sound) -> PathBuf {
    Path::new(AUDIO_DIR).join(&sound.category).join(&sound.id)
}

fn write(sound: &Sound, plans: &[Plan]) -> Result<(), String> {
    // Clear what an earlier run wrote for this ID.
    let prefix = format!("{}_", sound.id);
    if let Ok(entries) = fs::read_dir(PREPARED_DIR) {
        for entry in entries.filter_map(Result::ok) {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with(&prefix) {
                fs::remove_file(entry.path()).map_err(|e| e.to_string())?;
            }
        }
    }
    let one_shots = one_shot_dir(sound);
    if one_shots.is_dir() {
        fs::remove_dir_all(&one_shots).map_err(|e| e.to_string())?;
    }
    for plan in plans.iter().filter(|p| p.dropped.is_none()) {
        match sound.kind {
            Kind::Loop => wav::write_f32(
                &Path::new(PREPARED_DIR).join(format!("{}.wav", plan.name)),
                &plan.audio,
            )?,
            Kind::OneShot => {
                wav::write_i24(&one_shots.join(format!("{}.wav", plan.name)), &plan.audio)?
            }
        }
    }
    Ok(())
}

fn print_sound(sound: &Sound, plans: &[Plan], csv: &mut String) {
    let kind = match sound.kind {
        Kind::Loop => "loop",
        Kind::OneShot => "one-shot",
    };
    println!("{} {} ({kind})", sound.id, sound.name);
    for p in plans {
        let m = &p.measured;
        let source = format!(
            "{}#{} {}",
            p.take.delivery.folder(),
            p.take.number,
            p.take
                .path
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned())
        );
        let mut notes = Vec::new();
        if m.full_scale > 0 {
            notes.push(format!("CLIPPED ({} samples at full scale)", m.full_scale));
        }
        if p.mono {
            notes.push("mono".into());
        }
        if p.highpass {
            notes.push("high-pass 70 Hz".into());
        }
        if let Some(s) = p.fade_out {
            notes.push(format!("fade-out {s:.2} s"));
        }
        if sound.single_onset && sound.approved.contains(&(p.take.delivery, p.take.number)) {
            notes.push(format!("kept by ear ({} events counted)", m.onsets));
        }
        if let Some(why) = &p.dropped {
            notes.push(why.clone());
        }
        let label = if p.name.is_empty() { "-" } else { &p.name };
        println!(
            "  {label:<7} {:>5.1} LUFS {:>5.1} dBTP  corr {:>5.2}  <80Hz {:>3.0}%  edges {:>5.1}/{:>5.1} dB  tail {:>5.1}  ev {}  {:>5.1}s  gain {:>+5.1} -> {:>5.1} LUFS {:>5.1} dBTP  {}  [{source}]",
            m.lufs,
            m.true_peak,
            m.correlation,
            m.low_share * 100.0,
            m.start_db,
            m.end_db,
            m.tail_db,
            m.onsets,
            m.seconds,
            p.gain_db,
            p.final_lufs,
            p.final_peak,
            notes.join(", "),
        );
        let _ = writeln!(
            csv,
            "{label},\"{source}\",{kind},{:.2},{},{:.2},{:.2},{},{:.4},{:.4},{:.2},{:.2},{:.2},{},{},{},{},{:.2},{:.2},{:.2},\"{}\"",
            m.seconds,
            m.channels,
            m.lufs,
            m.true_peak,
            m.full_scale,
            m.correlation,
            m.low_share,
            m.start_db,
            m.end_db,
            m.tail_db,
            m.onsets,
            p.mono,
            p.highpass,
            p.fade_out.map_or(String::new(), |s| format!("{s:.2}")),
            p.gain_db,
            p.final_lufs,
            p.final_peak,
            p.dropped.as_deref().unwrap_or("ok"),
        );
    }
}
