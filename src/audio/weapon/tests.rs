/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Nobody can listen to a test: these are on the figures the mix asks
//! for, with the takes and the seconds of the list standing for the
//! files.

use std::time::Instant;

use bevy::prelude::*;

use crate::{
    audio::{
        engine::{Ear, Sound, amp},
        vehicle::{
            cabin::{OPEN_HZ, Through},
            carried,
        },
    },
    inventory::{
        Definitions, Items,
        fitting::{Builds, assemble},
        instance::{Holder, ItemId, Location},
        world::WorldItem,
    },
    physics::Material,
    player::Footstep,
    weapon::{
        AimEnded, AimStarted, FireModeChanged, RoundLoaded, RoundUnloaded, WeaponPartMoved,
        WeaponRaised, WeaponSlung,
        action::Malfunction,
        ballistics::{
            Rules,
            flight::downrange,
            world::{BulletImpact, BulletPassed},
        },
        faults::{WeaponStopped, WeaponUnfit},
        fire::{BoltLockedBack, BoltReleased, CaseEjected, DryFire, ShotFired, WorkAction},
        reload::{MagazineDropped, MagazineIn, MagazineOut, PouchDrawn, PouchStowed},
    },
};

use super::{
    WeaponAudio,
    book::{Ask, Book, Group, Order, Play},
    bullets::{pass, strike_gain},
    data::{Cue, WeaponSounds},
    handling::{Change, moved_cue, round_in, stopped_sound, untold},
    heat::Ticking,
    shot::{self, Heard, Part, Run, bands, inverse, late, layers},
};

const RIFLE: &str = "WPN_AR_BRN180";
/// A frame, seconds.
const FRAME: f32 = 1.0 / 60.0;
const KINDS: [Malfunction; 6] = [
    Malfunction::Misfire,
    Malfunction::FailureToExtract,
    Malfunction::Stovepipe,
    Malfunction::FailureToFeed,
    Malfunction::DoubleFeed,
    Malfunction::NoLockBack,
];

fn tuning() -> WeaponAudio {
    WeaponAudio::load()
}

fn rifle(tuning: &WeaponAudio) -> &WeaponSounds {
    &tuning.weapons[RIFLE]
}

fn heard(distance: f32, suppressed: bool, wooded: f32) -> Heard {
    Heard {
        weapon: None,
        muzzle: Vec3::new(0.0, 0.0, -distance),
        ear: Vec3::ZERO,
        suppressed,
        first: false,
        wooded,
        through: Through::default(),
        held_back: 0.0,
        no_action: false,
    }
}

/// The parts of a shot at a distance, in order.
fn parts(tuning: &WeaponAudio, distance: f32, suppressed: bool, wooded: f32) -> Vec<Part> {
    layers(
        rifle(tuning),
        &tuning.mix,
        (suppressed, false),
        wooded,
        distance,
    )
    .into_iter()
    .map(|(part, ..)| part)
    .collect()
}

/// The list's own takes and seconds, as where nothing is built.
fn listed(tuning: &WeaponAudio) -> impl Fn(Sound) -> (usize, f32) + '_ {
    |sound| (tuning.takes(sound.id), tuning.seconds(sound.id))
}

fn plays(orders: &[Order]) -> Vec<Play> {
    orders
        .iter()
        .filter_map(|order| match order {
            Order::Play(play) => Some(*play),
            Order::Fade { .. } => None,
        })
        .collect()
}

/// Which samples a shot asks for at 0, 40, 150, 600 and 2000 m, in the
/// open and among trees, with a suppressor and without, and how loud:
/// printed (`cargo test --bin wormwood mix_by_distance -- --nocapture`).
#[test]
fn mix_by_distance() {
    let tuning = tuning();
    let mix = &tuning.mix;
    for suppressed in [false, true] {
        for wooded in [0.0, 1.0] {
            for distance in [0.0, 40.0, 150.0, 600.0, 2_000.0] {
                let asks = shot::asks(
                    &tuning,
                    rifle(&tuning),
                    &heard(distance, suppressed, wooded),
                );
                let line: Vec<String> = asks
                    .iter()
                    .map(|ask| {
                        let level = ask.gain * inverse(ask.reference, distance);
                        format!("{} {:.1} dB", ask.sound.id, 20.0 * level.max(1e-9).log10())
                    })
                    .collect();
                println!(
                    "{distance:>6.0} m  suppressed {suppressed:<5}  wooded {wooded:.0}  \
                     late {:.3} s  {}",
                    late(mix, distance),
                    line.join(", ")
                );
            }
        }
    }
    use Part::{Action, Close, Far, Mid, OpenTail, WoodedTail};
    // Not suppressed: the close set with the tail of the place, then
    // the far shot alone, then the very far one alone.
    for distance in [0.0, 40.0] {
        assert_eq!(
            parts(&tuning, distance, false, 0.0),
            [Close, Action, OpenTail]
        );
        assert_eq!(
            parts(&tuning, distance, false, 1.0),
            [Close, Action, WoodedTail]
        );
        assert_eq!(
            parts(&tuning, distance, false, 0.5),
            [Close, Action, OpenTail, WoodedTail]
        );
    }
    for wooded in [0.0, 1.0] {
        assert_eq!(parts(&tuning, 150.0, false, wooded), [Mid]);
        assert_eq!(parts(&tuning, 600.0, false, wooded), [Far]);
        assert_eq!(parts(&tuning, 2_000.0, false, wooded), [Far]);
        // Suppressed: its own close set, one tail whatever the place,
        // its far shot, and nothing beyond its reach.
        assert_eq!(parts(&tuning, 0.0, true, wooded), [Close, Action, OpenTail]);
        assert_eq!(parts(&tuning, 150.0, true, wooded), [Mid]);
        assert_eq!(parts(&tuning, 600.0, true, wooded), [Mid]);
        assert!(parts(&tuning, 2_000.0, true, wooded).is_empty());
    }
    let ids = |distance: f32, suppressed: bool, wooded: f32| -> Vec<&'static str> {
        shot::asks(
            &tuning,
            rifle(&tuning),
            &heard(distance, suppressed, wooded),
        )
        .iter()
        .map(|ask| ask.sound.id)
        .collect()
    };
    let (open, quiet) = (&rifle(&tuning).shot, &rifle(&tuning).suppressed);
    assert_eq!(
        ids(0.0, false, 0.0),
        [&open.close.sound, &open.action.sound, &open.open_tail.sound]
    );
    assert_eq!(ids(0.0, false, 1.0)[2], open.wooded_tail.sound);
    assert_eq!(ids(150.0, false, 0.0), [&open.mid.sound]);
    assert_eq!(ids(600.0, false, 0.0), [&open.far.sound]);
    assert_eq!(
        ids(0.0, true, 0.0),
        [&quiet.close.sound, &quiet.action.sound, &quiet.tail.sound]
    );
    assert_eq!(ids(600.0, true, 1.0), [&quiet.far.sound]);
    // The gains: each use's own, at full share where one layer stands
    // alone, and the distance takes the inverse off beyond 10 m.
    let alone = shot::asks(&tuning, rifle(&tuning), &heard(600.0, false, 0.0));
    assert!((alone[0].gain - amp(open.far.gain_db)).abs() < 1e-4);
    let close = shot::asks(&tuning, rifle(&tuning), &heard(0.0, false, 0.0));
    assert!((close[0].gain - amp(open.close.gain_db)).abs() < 1e-4);
    assert_eq!(inverse(mix.reference_m, 5.0), 1.0);
    assert!((inverse(mix.reference_m, 600.0) - mix.reference_m / 600.0).abs() < 1e-6);
    // The very far shot is on its way out by 2000 m, and gone by the
    // end of its reach.
    let far = shot::asks(&tuning, rifle(&tuning), &heard(2_000.0, false, 0.0));
    assert!((far[0].gain - amp(open.far.gain_db)).abs() < 1e-4);
    assert!(parts(&tuning, mix.far_m + 1.0, false, 0.0).is_empty());
    // The first round through a rested suppressor is its own sound.
    let mut first = heard(0.0, true, 0.0);
    first.first = true;
    assert_eq!(
        shot::asks(&tuning, rifle(&tuning), &first)[0].sound.id,
        quiet.first.sound
    );
    // A bolt that stopped short has no sound in its shot.
    let mut short = heard(0.0, false, 0.0);
    short.no_action = true;
    let short = shot::asks(&tuning, rifle(&tuning), &short);
    assert!(short.iter().all(|ask| ask.group != Group::Action));
    assert_eq!(short.len(), 2);
}

/// Everything of a shot is late by its distance over the speed of
/// sound; one's own shot is not late at all.
#[test]
fn a_shot_is_late_by_its_distance() {
    let tuning = tuning();
    let mix = &tuning.mix;
    assert_eq!(late(mix, 0.5), 0.0);
    for distance in [40.0, 150.0, 600.0, 2_000.0] {
        assert!((late(mix, distance) - distance / 343.0).abs() < 1e-4);
        for ask in shot::asks(&tuning, rifle(&tuning), &heard(distance, false, 0.3)) {
            assert!((ask.delay - distance / mix.sound_ms).abs() < 1e-4);
            assert!((ask.distance - distance).abs() < 1e-3);
        }
    }
    // The book keeps a far shot until its moment.
    let library = listed(&tuning);
    let mut book = Book::default();
    for ask in shot::asks(&tuning, rifle(&tuning), &heard(686.0, false, 0.0)) {
        book.ask(10.0, ask);
    }
    assert!(plays(&book.step(11.9, mix, &library)).is_empty());
    assert_eq!(book.waiting(), 1);
    let played = plays(&book.step(11.97, mix, &library));
    assert_eq!(played.len(), 1);
    assert!((played[0].lead - 0.03).abs() < 1e-3);
}

/// Through each crossfade the power stays what it was: the sum of the
/// squares of the shares is 1 (and what the reach leaves of it at the
/// end), with and without a suppressor, and the two tails share the
/// close set's power whatever the trees.
#[test]
fn crossfades_keep_the_power() {
    let tuning = tuning();
    let mix = &tuning.mix;
    for suppressed in [false, true] {
        let reach = if suppressed {
            mix.suppressed_far_m
        } else {
            mix.far_m
        };
        let mut distance = 0.0;
        while distance <= reach + 50.0 {
            let power: f32 = bands(mix, suppressed, distance)
                .iter()
                .map(|share| share * share)
                .sum();
            let whole = carried(reach, distance).powi(2);
            assert!(
                (power - whole).abs() < 1e-4,
                "{distance} m, suppressed {suppressed}: {power} of {whole}"
            );
            distance += 2.5;
        }
    }
    for step in 0..=20 {
        let wooded = step as f32 / 20.0;
        let all = layers(rifle(&tuning), mix, (false, false), wooded, 10.0);
        let tails: f32 = all
            .iter()
            .filter(|(part, ..)| matches!(part, Part::OpenTail | Part::WoodedTail))
            .map(|(.., share)| share * share)
            .sum();
        // A tail under a fiftieth is left out: that much may be gone.
        assert!((tails - 1.0).abs() < 1e-3, "wooded {wooded}: {tails}");
    }
    // In between two layers both are asked for.
    assert_eq!(
        parts(&tuning, 95.0, false, 0.0),
        [Part::Close, Part::Action, Part::OpenTail, Part::Mid]
    );
    assert_eq!(parts(&tuning, 300.0, false, 0.0), [Part::Mid, Part::Far]);
}

/// A burst of thirty rounds as the frames tell it, with a strike for
/// every round: what the book orders, frame by frame.
fn burst(tuning: &WeaponAudio, distance: f32) -> (Vec<Vec<Order>>, Book, usize) {
    let mix = &tuning.mix;
    let library = listed(tuning);
    let interval = 60.0 / 700.0;
    let muzzle = Vec3::new(0.0, 0.0, -distance);
    let impact = tuning.sound(&tuning.common.impacts[&Material::SoftWood].sound);
    let (mut book, mut run, mut most) = (Book::default(), None::<Run>, 0);
    let (mut frames, mut fired) = (Vec::new(), 0);
    let mut now = 5.0;
    // The burst, and long enough after it for the last far tail.
    while now < 5.0 + 30.0 * interval + 7.0 {
        // The shots the weapon fired since the last frame.
        while fired < 30 && 5.0 + fired as f32 * interval <= now {
            let counted = Run::shot(run, now, interval, mix, muzzle, false);
            run = Some(counted);
            let mut shot = heard(distance, false, 0.3);
            shot.weapon = Some(ItemId(1));
            shot.held_back = counted.last - now;
            for ask in shot::asks(tuning, rifle(tuning), &shot) {
                book.ask(now, ask);
            }
            if let Some(sound) = impact {
                let at = 20.0 + fired as f32;
                book.ask(
                    now,
                    Ask {
                        sound,
                        group: Group::Impact,
                        weapon: None,
                        at: Some(Vec3::new(at, 0.0, 0.0)),
                        reference: mix.impact.reference_m,
                        gain: 1.0,
                        cutoff_hz: OPEN_HZ,
                        delay: at / mix.sound_ms,
                        distance: at,
                        variation: mix.variation,
                    },
                );
            }
            fired += 1;
        }
        if let Some(run) = run.filter(|run| run.washes(now, late(mix, distance), mix)) {
            let used = &rifle(tuning).shot.overlay;
            book.hold(
                ItemId(1),
                Ask {
                    sound: tuning.sound(&used.sound).unwrap(),
                    group: Group::Overlay,
                    weapon: Some(ItemId(1)),
                    at: Some(run.muzzle),
                    reference: mix.reference_m,
                    gain: amp(used.gain_db),
                    cutoff_hz: OPEN_HZ,
                    delay: 0.0,
                    distance,
                    variation: mix.variation,
                },
            );
        }
        let orders = book.step(now, mix, &library);
        most = most.max(book.alive().len());
        frames.push(orders);
        now += FRAME;
    }
    (frames, book, most)
}

/// A thirty-round burst never has more voices than `max_voices`, no
/// sound plays the same take twice running, every shot is heard, the
/// shots are as far apart as the weapon fires them, and the wash comes
/// in under it once and goes.
#[test]
fn a_burst_keeps_its_voices_and_its_takes() {
    let tuning = tuning();
    let mix = &tuning.mix;
    assert_eq!(mix.max_voices, 24);
    for distance in [0.0, 30.0, 95.0, 300.0] {
        let (frames, book, most) = burst(&tuning, distance);
        assert!(most <= mix.max_voices, "{distance} m: {most} voices");
        let played: Vec<(f32, Play)> = frames
            .iter()
            .enumerate()
            .flat_map(|(frame, orders)| {
                plays(orders)
                    .into_iter()
                    .map(move |play| (5.0 + frame as f32 * FRAME + play.lead, play))
            })
            .collect();
        let mut last: std::collections::HashMap<&str, usize> = Default::default();
        for (_, play) in &played {
            if let Some(before) = last.insert(play.ask.sound.id, play.take) {
                assert_ne!(before, play.take, "{} twice running", play.ask.sound.id);
            }
        }
        // Every shot's body is heard: nothing that matters is dropped.
        let bodies: Vec<f32> = played
            .iter()
            .filter(|(_, play)| play.ask.group == Group::Shot)
            .map(|(at, _)| *at)
            .collect();
        let layers = parts(&tuning, distance, false, 0.3)
            .iter()
            .filter(|part| matches!(part, Part::Close | Part::Mid | Part::Far))
            .count();
        assert_eq!(bodies.len(), 30 * layers, "{distance} m");
        if layers == 1 {
            // Evenly, as the weapon fires and not as the frames fall.
            // The first shot is played the moment it is told, so the
            // second, told up to a frame late, may be that much late;
            // from there every shot is the weapon's interval on.
            let interval = 60.0 / 700.0;
            let first = bodies[1] - bodies[0];
            assert!(
                first > interval - 2e-3 && first < interval + FRAME + 2e-3,
                "{distance} m: {first} s"
            );
            for pair in bodies[1..].windows(2) {
                let apart = pair[1] - pair[0];
                assert!((apart - interval).abs() < 2e-3, "{distance} m: {apart} s");
            }
        }
        let washes = played
            .iter()
            .filter(|(_, play)| play.ask.group == Group::Overlay)
            .count();
        // Once, and where the voices run out it goes and stays away.
        assert!(washes <= 1, "{distance} m: {washes} washes");
        if distance == 0.0 {
            assert_eq!(washes, 1);
        }
        let faded = frames
            .iter()
            .flatten()
            .filter(|order| matches!(order, Order::Fade { seconds, .. } if *seconds == mix.overlay_fade_s.1))
            .count();
        assert!(faded <= washes, "{distance} m");
        if distance == 0.0 {
            assert_eq!(faded, 1, "the wash goes when the burst has");
        }
        assert!(book.alive().is_empty());
    }
    // With fewer voices than a burst wants, the least go first and the
    // shots are still all heard.
    let mut few = tuning.clone();
    few.mix.max_voices = 6;
    let (frames, _, most) = burst(&few, 0.0);
    assert!(most <= 6);
    let bodies = frames
        .iter()
        .flat_map(|orders| plays(orders))
        .filter(|play| play.ask.group == Group::Shot)
        .count();
    assert_eq!(bodies, 30);
}

/// What a burst of thirty rounds with a strike for each costs the book
/// a frame: printed (`cargo test --bin wormwood burst_cost -- --nocapture`).
#[test]
fn burst_cost() {
    let tuning = tuning();
    let begun = Instant::now();
    let mut frames = 0;
    for _ in 0..20 {
        frames += burst(&tuning, 0.0).0.len();
    }
    let each = begun.elapsed().as_secs_f64() * 1e6 / frames as f64;
    println!("weapon sound book, 30-round burst with strikes: {each:.2} us a frame");
    // A frame is 16 667 us; a debug build is well inside a hundredth.
    assert!(each < 150.0, "{each} us a frame");
}

/// At 300 m the bullet's crack is heard before the shot: the bullet is
/// there in under half a second, the shot's sound in most of one.
#[test]
fn the_crack_comes_before_the_shot() {
    let tuning = tuning();
    let mix = &tuning.mix;
    let rules = Rules::from_repository();
    let sky = rules.sky();
    // M855 from the short barrel, slower than it is listed.
    let there = downrange(&sky, 0.151, 880.0, 300.0, 10.0).unwrap();
    assert!(there.speed > mix.sound_ms, "still faster than sound");
    let near = 1.5;
    let crack = pass(&tuning, there.speed, near);
    assert_eq!(crack.sound, tuning.common.crack_close.sound);
    assert_eq!(
        pass(&tuning, there.speed, 4.0).sound,
        tuning.common.crack_far.sound
    );
    assert_eq!(
        pass(&tuning, 300.0, near).sound,
        tuning.common.subsonic.sound
    );
    let crack_at = there.seconds + near / mix.sound_ms;
    let shot_at = late(mix, 300.0);
    println!("300 m: crack at {crack_at:.3} s, shot at {shot_at:.3} s");
    assert!(crack_at < shot_at - 0.3);
    // And in the book: the crack plays, the shot still waits.
    let library = listed(&tuning);
    let mut book = Book::default();
    for ask in shot::asks(&tuning, rifle(&tuning), &heard(300.0, false, 0.0)) {
        book.ask(0.0, ask);
    }
    book.ask(
        there.seconds,
        Ask {
            sound: tuning.sound(&crack.sound).unwrap(),
            group: Group::Crack,
            weapon: None,
            at: Some(Vec3::X * near),
            reference: mix.crack.reference_m,
            gain: 1.0,
            cutoff_hz: OPEN_HZ,
            delay: near / mix.sound_ms,
            distance: near,
            variation: mix.variation,
        },
    );
    let first = plays(&book.step(crack_at, mix, &library));
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].ask.group, Group::Crack);
    let then = plays(&book.step(shot_at, mix, &library));
    assert!(then.iter().all(|play| play.ask.group == Group::Shot) && !then.is_empty());
    // A strike is louder with the energy it brings, within its range.
    assert!(strike_gain(mix, 1_700.0) > strike_gain(mix, 400.0));
    assert!((strike_gain(mix, 5_000.0) - amp(mix.impact.gain_db.1)).abs() < 1e-5);
    assert!((strike_gain(mix, 10.0) - amp(mix.impact.gain_db.0)).abs() < 1e-5);
}

/// What each stoppage is heard as, as a rule: the bolt stopping short
/// for the three that stop it, the hammer for the others; and told
/// again, nothing but the click of a trigger that still clicks.
#[test]
fn each_stoppage_has_its_sound() {
    let tuning = tuning();
    let mix = &tuning.mix;
    for kind in KINDS {
        let sound = stopped_sound(mix, kind, false, false, false).unwrap();
        let short = matches!(
            kind,
            Malfunction::Stovepipe | Malfunction::FailureToFeed | Malfunction::DoubleFeed
        );
        assert_eq!(sound.cue == Cue::Stoppage, short, "{kind:?}");
        assert_eq!(sound.cue == Cue::DryFire, !short, "{kind:?}");
        assert_eq!(shot::crunches(kind), short);
        // Not while it is stopped, unless a press clicks.
        assert_eq!(stopped_sound(mix, kind, true, false, false), None);
        let clicks = mix.stoppage.clicks_again.contains(&format!("{kind:?}"));
        let again = stopped_sound(mix, kind, true, true, false);
        assert_eq!(again.is_some(), clicks, "{kind:?}");
        if let Some(again) = again {
            assert_eq!(again.cue, Cue::DryFire);
            assert_eq!(again.gain_db, mix.stoppage.again_db);
        }
    }
    // A misfire is the hammer's own fall, at once; it is not played
    // over a dry fire told in the same frame.
    let misfire = stopped_sound(mix, Malfunction::Misfire, false, true, false).unwrap();
    assert_eq!((misfire.cue, misfire.after), (Cue::DryFire, 0.0));
    assert_eq!(
        stopped_sound(mix, Malfunction::Misfire, false, true, true),
        None
    );
    // Every cue the rifle is given has a sound.
    let cues = &rifle(&tuning).cues;
    for cue in [
        Cue::DryFire,
        Cue::Stoppage,
        Cue::FireModeChanged,
        Cue::PullBack,
        Cue::LetGo,
        Cue::BoltLockedBack,
        Cue::BoltReleased,
        Cue::Raised,
        Cue::Lowered,
        Cue::ToBack,
        Cue::FromBack,
        Cue::AimStarted,
        Cue::AimEnded,
        Cue::Rattle,
        Cue::HotMetal,
        Cue::StockFolded,
        Cue::StockUnfolded,
        Cue::StockLength,
    ] {
        assert!(cues.contains_key(&cue), "{cue:?}");
    }
    // The magazine in the hands (handoff W4b): B32 to B35.
    for (cue, sound) in [
        (Cue::MagazineOut, "B32"),
        (Cue::MagazineIn, "B33"),
        (Cue::MagazineDropped, "B34"),
        (Cue::PouchStowed, "B35"),
        (Cue::PouchDrawn, "B35"),
    ] {
        assert_eq!(cues.get(&cue).map(|used| used.sound.as_str()), Some(sound));
    }
    // A magazine the hands told of is not heard again as a part.
    let (out, other) = (ItemId(7), ItemId(9));
    let seen = [
        Change::Removed(out),
        Change::Fitted(other),
        Change::Opened(out),
    ];
    assert_eq!(
        untold(seen.to_vec(), &[out]),
        [Change::Fitted(other), Change::Opened(out)]
    );
    assert_eq!(untold(seen.to_vec(), &[]), seen);
    let sounds = rifle(&tuning);
    assert_eq!(
        moved_cue(sounds, "Stock hinge", "Folded"),
        Some(Cue::StockFolded)
    );
    assert_eq!(
        moved_cue(sounds, "Stock hinge", "Unfolded"),
        Some(Cue::StockUnfolded)
    );
    assert_eq!(
        moved_cue(sounds, "Stock length", "3"),
        Some(Cue::StockLength)
    );
    assert_eq!(moved_cue(sounds, "Bolt", "Cycled"), None);
    // Loose rounds click in one by one; clipped ones a clip at a time.
    assert_eq!(round_in(None, 7), Some(false));
    assert_eq!(round_in(Some(10), 1), Some(true));
    assert_eq!(round_in(Some(10), 2), None);
    assert_eq!(round_in(Some(10), 11), Some(true));
}

/// The rifle lying in the world a metre from the listener, in an app
/// with the systems that ask for its sounds and nothing that plays.
fn app() -> (App, ItemId) {
    let defs = Definitions::from_repository();
    let builds = Builds::from_repository(&defs);
    let build = builds
        .0
        .iter()
        .find(|build| build.root == RIFLE)
        .expect("a build of the rifle");
    let mut items = Items::default();
    let weapon = assemble(&mut items, &defs, build, Location::World);
    let mut app = App::new();
    app.add_plugins(MinimalPlugins)
        .insert_resource(defs)
        .insert_resource(items)
        .insert_resource(Ear(Some(Vec3::new(0.0, 1.6, 1.0))))
        .add_message::<ShotFired>()
        .add_message::<WeaponStopped>()
        .add_message::<WeaponUnfit>()
        .add_message::<DryFire>()
        .add_message::<FireModeChanged>()
        .add_message::<WorkAction>()
        .add_message::<BoltLockedBack>()
        .add_message::<BoltReleased>()
        .add_message::<WeaponPartMoved>()
        .add_message::<WeaponRaised>()
        .add_message::<WeaponSlung>()
        .add_message::<AimStarted>()
        .add_message::<AimEnded>()
        .add_message::<Footstep>()
        .add_message::<BulletPassed>()
        .add_message::<BulletImpact>()
        .add_message::<CaseEjected>()
        .add_message::<RoundLoaded>()
        .add_message::<RoundUnloaded>()
        .add_message::<MagazineOut>()
        .add_message::<MagazineIn>()
        .add_message::<MagazineDropped>()
        .add_message::<PouchStowed>()
        .add_message::<PouchDrawn>();
    super::build_asks(&mut app);
    app.world_mut().spawn((
        WorldItem(weapon),
        GlobalTransform::from_translation(Vec3::new(0.0, 1.0, 0.0)),
    ));
    // A frame for the parts to be seen as they are.
    app.update();
    heard_since(&mut app);
    (app, weapon)
}

/// The IDs asked for since the last call, whenever they are due.
fn heard_since(app: &mut App) -> Vec<&'static str> {
    let tuning = app.world().resource::<WeaponAudio>().clone();
    let library = listed(&tuning);
    let mut book = app.world_mut().resource_mut::<Book>();
    let mut wide = tuning.mix.clone();
    wide.max_voices = 1_000;
    let mut ids: Vec<&'static str> = plays(&book.step(1.0e6, &wide, &library))
        .iter()
        .map(|play| play.ask.sound.id)
        .collect();
    ids.sort_unstable();
    ids
}

/// Every stoppage asks for its sound once as it happens, and nothing
/// more for as long as the weapon stays stopped; a press on it clicks
/// only where that stoppage's trigger still clicks.
#[test]
fn a_stoppage_is_heard_once() {
    let tuning = tuning();
    let cue = |cue: Cue| rifle(&tuning).cues[&cue].sound.as_str();
    for kind in KINDS {
        let (mut app, weapon) = app();
        app.world_mut().write_message(WeaponStopped {
            weapon,
            kind,
            again: false,
        });
        app.update();
        let wanted = if shot::crunches(kind) {
            cue(Cue::Stoppage)
        } else {
            cue(Cue::DryFire)
        };
        assert_eq!(heard_since(&mut app), [wanted], "{kind:?}");
        // It stays stopped: frames go by, and the handle is pulled and
        // does not clear it.
        for _ in 0..5 {
            app.update();
        }
        app.world_mut().write_message(WeaponStopped {
            weapon,
            kind,
            again: true,
        });
        for _ in 0..5 {
            app.update();
        }
        assert!(heard_since(&mut app).is_empty(), "{kind:?}");
    }
}

/// Handoff W4b: a magazine the hands of a reload take off the rifle is
/// heard once, at the weapon, by its own sound, and not again as a part
/// that was removed; let fall, that is heard too. One taken off with
/// nothing told of it (the Gear screen) is still heard as a part.
#[test]
fn a_reload_s_magazine_is_heard_once() {
    use crate::inventory::fitting;
    let (mut app, weapon) = app();
    let magazine = {
        let world = app.world();
        let (items, defs) = (world.resource::<Items>(), world.resource::<Definitions>());
        crate::weapon::fire::magazine(items, defs, weapon).unwrap()
    };
    let holder = Holder(0);
    let slot = match app.world().resource::<Items>().get(magazine).unwrap().loc {
        Location::Fitted { slot, .. } => slot,
        other => panic!("{other:?}"),
    };
    fitting::remove(&mut app.world_mut().resource_mut::<Items>(), magazine).unwrap();
    app.world_mut().write_message(MagazineOut {
        holder,
        weapon,
        magazine,
    });
    app.world_mut().write_message(MagazineDropped {
        holder,
        weapon,
        magazine,
    });
    app.update();
    app.update();
    assert_eq!(heard_since(&mut app), ["B32", "B34"]);
    // In again by the hands: once.
    app.world_mut()
        .resource_scope(|world, mut items: Mut<Items>| {
            let defs = world.resource::<Definitions>();
            fitting::fit(&mut items, defs, weapon, slot, magazine).unwrap();
        });
    app.world_mut().write_message(MagazineIn {
        holder,
        weapon,
        magazine,
    });
    app.update();
    app.update();
    assert_eq!(heard_since(&mut app), ["B33"]);
    // Off with nothing told: the part's own sound.
    fitting::remove(&mut app.world_mut().resource_mut::<Items>(), magazine).unwrap();
    app.update();
    assert_eq!(heard_since(&mut app), ["B32"]);
}

/// A round that cooks off is a `ShotFired` like any other (`fire::run`
/// sends it for a weapon in the hands): with no trigger pressed and
/// nothing else told, it asks for the shot.
#[test]
fn a_cook_off_is_heard_as_a_shot() {
    let tuning = tuning();
    let (mut app, weapon) = app();
    let load = app
        .world()
        .resource::<Definitions>()
        .find(RIFLE)
        .expect("any definition stands for the round");
    app.world_mut().write_message(ShotFired {
        weapon,
        load,
        muzzle: Vec3::new(0.0, 1.0, -0.4),
        direction: Vec3::NEG_Z,
        suppressed: false,
        holder: Holder(0),
    });
    app.update();
    let open = &rifle(&tuning).shot;
    let mut wanted = [
        open.close.sound.as_str(),
        open.action.sound.as_str(),
        open.open_tail.sound.as_str(),
    ];
    wanted.sort_unstable();
    assert_eq!(heard_since(&mut app), wanted);
    // Nothing more of it in the frames after.
    for _ in 0..5 {
        app.update();
    }
    assert!(heard_since(&mut app).is_empty());
}

/// Hot metal starts ticking above 150 degrees, stops below 80, and is
/// never heard while the weapon fires.
#[test]
fn hot_metal_ticks_between_its_marks() {
    let tuning = tuning();
    let hot = &tuning.mix.hot;
    assert_eq!((hot.start_c, hot.stop_c), (150.0, 80.0));
    let seconds = 4.0;
    let long_ago = 60.0;
    let mut ticking = Ticking::default();
    // Warming: nothing until it is over the mark.
    for (now, barrel) in [(0.0, 20.0), (1.0, 100.0), (2.0, 149.0)] {
        assert_eq!(
            ticking.step(hot, (barrel, long_ago), now, seconds, 0.5),
            None
        );
    }
    // Over it, and firing: nothing.
    assert_eq!(ticking.step(hot, (200.0, 0.1), 3.0, seconds, 0.5), None);
    assert!(ticking.on);
    assert_eq!(
        ticking.step(hot, (200.0, hot.quiet_s - 0.1), 4.0, seconds, 0.5),
        None
    );
    // Quiet for long enough: it ticks, and not again until the take
    // and its gap are over.
    let loud = ticking
        .step(hot, (200.0, hot.quiet_s), 5.0, seconds, 0.5)
        .unwrap();
    let gap = (hot.gap_s.0 + hot.gap_s.1) / 2.0;
    assert_eq!(
        ticking.step(hot, (190.0, 10.0), 5.0 + seconds, seconds, 0.5),
        None
    );
    // Cooling between the marks it goes on, quieter.
    let quiet = ticking
        .step(hot, (100.0, 20.0), 5.0 + seconds + gap, seconds, 0.5)
        .unwrap();
    assert!(quiet < loud);
    // A shot stops it at once.
    assert_eq!(ticking.step(hot, (120.0, 0.0), 40.0, seconds, 0.5), None);
    // Under the lower mark it stops, and warming back to between the
    // marks does not start it.
    assert_eq!(
        ticking.step(hot, (79.0, long_ago), 60.0, seconds, 0.5),
        None
    );
    assert!(!ticking.on);
    assert_eq!(
        ticking.step(hot, (120.0, long_ago), 70.0, seconds, 0.5),
        None
    );
    assert!(
        ticking
            .step(hot, (151.0, long_ago), 80.0, seconds, 0.5)
            .is_some()
    );
    // One weapon ticks with one voice.
    let library = listed(&tuning);
    let mut book = Book::default();
    let tick = Ask {
        sound: tuning
            .sound(&rifle(&tuning).cues[&Cue::HotMetal].sound)
            .unwrap(),
        group: Group::Tick,
        weapon: Some(ItemId(1)),
        at: Some(Vec3::ZERO),
        reference: hot.reference_m,
        gain: 1.0,
        cutoff_hz: OPEN_HZ,
        delay: 0.0,
        distance: 1.0,
        variation: tuning.mix.hand_variation,
    };
    book.ask(0.0, tick);
    book.ask(0.0, tick);
    assert_eq!(plays(&book.step(0.0, &tuning.mix, &library)).len(), 1);
}

/// Strikes: the nearest are kept. With all the places taken, a nearer
/// one takes the furthest's and a further one is not played.
#[test]
fn the_nearest_strikes_are_kept() {
    let tuning = tuning();
    let mix = &tuning.mix;
    let library = listed(&tuning);
    let strike = |distance: f32| Ask {
        sound: tuning
            .sound(&tuning.common.impacts[&Material::Soil].sound)
            .unwrap(),
        group: Group::Impact,
        weapon: None,
        at: Some(Vec3::X * distance),
        reference: mix.impact.reference_m,
        gain: 1.0,
        cutoff_hz: OPEN_HZ,
        delay: 0.0,
        distance,
        variation: mix.variation,
    };
    let mut book = Book::default();
    for index in 0..mix.impact.most {
        book.ask(0.0, strike(20.0 + index as f32));
    }
    assert_eq!(plays(&book.step(0.0, mix, &library)).len(), mix.impact.most);
    book.ask(0.01, strike(300.0));
    assert!(book.step(0.01, mix, &library).is_empty());
    book.ask(0.02, strike(5.0));
    let orders = book.step(0.02, mix, &library);
    assert_eq!(plays(&orders).len(), 1);
    assert!(
        orders
            .iter()
            .any(|order| matches!(order, Order::Fade { .. }))
    );
    let alive = book.alive();
    assert!(alive.iter().any(|voice| voice.distance == 5.0));
}

/// The list and the data agree: every sound used is listed, in one of
/// the two folders, with takes to vary and a length.
#[test]
fn the_data_names_listed_sounds() {
    let tuning = tuning();
    assert!(tuning.weapons.contains_key(RIFLE));
    for used in tuning.uses() {
        let listed = &tuning.sounds[&used.sound];
        assert!(
            ["weapon/brn180", "weapon/common"].contains(&listed.folder.as_str()),
            "{}",
            used.sound
        );
        assert!(listed.takes >= 2 && listed.seconds > 0.0, "{}", used.sound);
    }
    // Loud things first in what gives way.
    assert!(Group::Shot > Group::Crack && Group::Crack > Group::Impact);
    assert!(Group::Tail > Group::Hand && Group::Hand > Group::Tick);
}
