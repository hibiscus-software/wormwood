/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What a run of the route is boiled down to once it is over: the frame
//! times of each leg and of the whole, the stalls and where they came, and
//! the file two runs are compared by.
//!
//! Nothing here runs while the route is measured: the run only fills a
//! buffer of [`Frame`]s.

use std::{collections::BTreeMap, fmt::Write as _};

use bevy::prelude::*;

use super::path::Route;

/// A frame longer than this is a stall, milliseconds.
pub const STALL_MS: f32 = 25.0;

/// What a stall is laid beside: the entities and pipelines that came in
/// this many frames up to it. (A frame's time is known a frame late, and
/// what it drew was spawned a frame before that.)
const STALL_WINDOW: usize = 3;

/// One measured frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// Seconds into the route when the frame began.
    pub at: f32,
    pub ms: f32,
    /// Entities in the world and pipelines compiled, as the frame ended.
    pub entities: u32,
    pub pipelines: u32,
}

/// The frame times of a leg, or of the route.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Figures {
    pub frames: usize,
    pub seconds: f32,
    pub p50: f32,
    pub p95: f32,
    pub p99: f32,
    pub worst: f32,
    /// Frames over [`STALL_MS`].
    pub stalls: usize,
}

impl Figures {
    /// The figures of some frame times, milliseconds; none of none.
    pub fn of(times: &[f32]) -> Option<Self> {
        let mut sorted = times.to_vec();
        sorted.sort_by(f32::total_cmp);
        let worst = *sorted.last()?;
        // The same rank as the capture's own summary takes.
        let percentile = |p: f64| sorted[((sorted.len() - 1) as f64 * p) as usize];
        Some(Self {
            frames: sorted.len(),
            seconds: sorted.iter().map(|ms| f64::from(*ms)).sum::<f64>() as f32 / 1000.0,
            p50: percentile(0.5),
            p95: percentile(0.95),
            p99: percentile(0.99),
            worst,
            stalls: sorted.iter().filter(|ms| **ms > STALL_MS).count(),
        })
    }
}

impl std::fmt::Display for Figures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} frames in {:.1} s, p50 {:.2} ms ({:.0} FPS), p95 {:.2} ms, p99 {:.2} ms, \
             worst {:.1} ms, {} over {STALL_MS} ms",
            self.frames,
            self.seconds,
            self.p50,
            1000.0 / self.p50,
            self.p95,
            self.p99,
            self.worst,
            self.stalls
        )
    }
}

/// A frame over [`STALL_MS`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stall {
    pub at: f32,
    pub ms: f32,
    /// Which of the route's groups it came in, and where.
    pub group: usize,
    pub xz: Vec2,
    /// Entities and pipelines more than a few frames before.
    pub entities: i64,
    pub pipelines: i64,
}

/// A run of the route, boiled down.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// By the route's groups, in their order: none for a leg that got no
    /// frame.
    pub legs: Vec<(String, Option<Figures>)>,
    pub whole: Option<Figures>,
    /// In the order they came.
    pub stalls: Vec<Stall>,
}

impl Report {
    /// Sorts the frames to their legs. Those of the standing after a cut
    /// belong to none and are left out, of the whole too.
    pub fn of(route: &Route, frames: &[Frame]) -> Self {
        let groups = route.groups();
        let mut times: Vec<Vec<f32>> = vec![Vec::new(); groups.len()];
        let mut all = Vec::with_capacity(frames.len());
        let mut stalls = Vec::new();
        for (index, frame) in frames.iter().enumerate() {
            let at = route.sample(frame.at);
            let Some(group) = at.group else {
                continue;
            };
            times[group].push(frame.ms);
            all.push(frame.ms);
            if frame.ms > STALL_MS {
                let before = frames[index.saturating_sub(STALL_WINDOW)];
                stalls.push(Stall {
                    at: frame.at,
                    ms: frame.ms,
                    group,
                    xz: at.xz,
                    entities: i64::from(frame.entities) - i64::from(before.entities),
                    pipelines: i64::from(frame.pipelines) - i64::from(before.pipelines),
                });
            }
        }
        Self {
            legs: groups
                .iter()
                .zip(&times)
                .map(|(name, times)| (name.clone(), Figures::of(times)))
                .collect(),
            whole: Figures::of(&all),
            stalls,
        }
    }
}

/// What the second run of the route adds, by the route's groups: the GPU's
/// time by pass, and what each view held as the leg ended.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail {
    pub gpu: Vec<GpuTimes>,
    pub counts: Vec<Option<Counts>>,
}

/// The GPU's time over a leg's timed frames.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GpuTimes {
    pub frames: usize,
    /// Summed milliseconds of each top-level pass.
    pub passes: BTreeMap<String, f64>,
}

/// What the world and each view held at a moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counts {
    pub entities: u32,
    pub mesh_entities: usize,
    /// A view's name, its mesh entities after culling on the CPU, and
    /// their triangles.
    pub views: Vec<(String, usize, u64)>,
}

/// The run as a file: `#` lines for what it was run on and under, then
/// rows that begin with what they are (`leg`, `stall`, `gpu`, `view`), so
/// that two runs can be laid side by side.
pub fn csv(
    conditions: &[(&str, String)],
    route: &Route,
    report: &Report,
    detail: Option<&Detail>,
) -> String {
    let mut csv = String::from("# wormwood benchmark route\n");
    for (name, value) in conditions {
        let _ = writeln!(csv, "# {name}: {value}");
    }
    let _ = writeln!(
        csv,
        "# route: {:.0} m, {:.1} s",
        route.length(),
        route.duration()
    );
    csv.push_str("row,leg,frames,seconds,p50_ms,p95_ms,p99_ms,worst_ms,over_25_ms\n");
    let whole = ("route".to_owned(), report.whole);
    for (name, figures) in report.legs.iter().chain([&whole]) {
        match figures {
            Some(f) => {
                let _ = writeln!(
                    csv,
                    "leg,{name},{},{:.2},{:.3},{:.3},{:.3},{:.3},{}",
                    f.frames, f.seconds, f.p50, f.p95, f.p99, f.worst, f.stalls
                );
            }
            None => {
                let _ = writeln!(csv, "leg,{name},0,,,,,,");
            }
        }
    }
    csv.push_str("row,leg,at_s,ms,x,z,entities_added,pipelines_added\n");
    for stall in &report.stalls {
        let _ = writeln!(
            csv,
            "stall,{},{:.2},{:.1},{:.0},{:.0},{},{}",
            report.legs[stall.group].0,
            stall.at,
            stall.ms,
            stall.xz.x,
            stall.xz.y,
            stall.entities,
            stall.pipelines
        );
    }
    let Some(detail) = detail else {
        return csv;
    };
    csv.push_str("row,leg,pass,mean_ms\n");
    for ((name, _), gpu) in report.legs.iter().zip(&detail.gpu) {
        let frames = gpu.frames.max(1) as f64;
        let _ = writeln!(
            csv,
            "gpu,{name},all,{:.3}",
            gpu.passes.values().sum::<f64>() / frames
        );
        let mut passes: Vec<_> = gpu.passes.iter().collect();
        passes.sort_by(|a, b| b.1.total_cmp(a.1));
        for (pass, ms) in passes {
            let _ = writeln!(csv, "gpu,{name},{pass},{:.3}", ms / frames);
        }
    }
    csv.push_str("row,leg,view,mesh_entities,triangles\n");
    for ((name, _), counts) in report.legs.iter().zip(&detail.counts) {
        let Some(counts) = counts else {
            continue;
        };
        let _ = writeln!(csv, "view,{name},world entities,{},", counts.entities);
        let _ = writeln!(csv, "view,{name},world,{},", counts.mesh_entities);
        for (view, meshes, triangles) in &counts.views {
            let _ = writeln!(csv, "view,{name},{view},{meshes},{triangles}");
        }
    }
    csv
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Twenty seconds of one leg, a cut that stands five, ten of another.
    fn route() -> Route {
        Route::parse(
            r#"(map: "nowhere", seed: 1, settle: 5.0, look_ahead: 5.0, turn_rate: 90.0,
                legs: [
                    Path(name: "near", speed: 10.0, eye: 1.5,
                         points: [(0.0, 0.0), (200.0, 0.0)]),
                    Path(name: "far", speed: 10.0, eye: 1.5,
                         points: [(0.0, 500.0), (100.0, 500.0)]),
                ])"#,
        )
        .unwrap()
    }

    fn frame(at: f32, ms: f32) -> Frame {
        Frame {
            at,
            ms,
            entities: 1000,
            pipelines: 90,
        }
    }

    #[test]
    fn made_up_frame_times_give_the_expected_figures() {
        // 1 to 100 ms, out of order.
        let times: Vec<f32> = (0..100).map(|i| ((i * 37) % 100 + 1) as f32).collect();
        let figures = Figures::of(&times).unwrap();
        assert_eq!(
            figures,
            Figures {
                frames: 100,
                seconds: 5.05,
                p50: 50.0,
                p95: 95.0,
                p99: 99.0,
                worst: 100.0,
                stalls: 75,
            }
        );
        // A steady run with one stall: the percentiles do not see it,
        // the worst frame and the count do.
        let mut steady = vec![10.0; 999];
        steady.push(400.0);
        let figures = Figures::of(&steady).unwrap();
        assert_eq!((figures.p50, figures.p95, figures.p99), (10.0, 10.0, 10.0));
        assert_eq!((figures.worst, figures.stalls), (400.0, 1));
        // Exactly the limit is no stall.
        assert_eq!(Figures::of(&[STALL_MS]).unwrap().stalls, 0);
        assert_eq!(Figures::of(&[]), None);
    }

    #[test]
    fn frames_go_to_their_legs_and_stalls_are_listed_where_they_came() {
        let route = route();
        let mut frames: Vec<Frame> = Vec::new();
        // 10 ms frames on the first leg, with a stall 5 s in as 800
        // entities and two pipelines arrive.
        for i in 0..2000 {
            frames.push(frame(i as f32 * 0.01, 10.0));
        }
        frames[499].entities = 1800;
        frames[499].pipelines = 92;
        frames[500] = Frame {
            ms: 60.0,
            entities: 1800,
            pipelines: 92,
            ..frames[500]
        };
        // Standing after the cut, a frame of 300 ms: nobody's.
        frames.push(frame(22.0, 300.0));
        // 20 ms frames on the second leg, the last one long.
        for i in 0..500 {
            frames.push(frame(25.0 + i as f32 * 0.02, 20.0));
        }
        frames.last_mut().unwrap().ms = 26.0;

        let report = Report::of(&route, &frames);
        let near = report.legs[0].1.unwrap();
        let far = report.legs[1].1.unwrap();
        assert_eq!(report.legs[0].0, "near");
        assert_eq!(
            (near.frames, near.p50, near.worst, near.stalls),
            (2000, 10.0, 60.0, 1)
        );
        assert_eq!(
            (far.frames, far.p50, far.worst, far.stalls),
            (500, 20.0, 26.0, 1)
        );
        let whole = report.whole.unwrap();
        assert_eq!((whole.frames, whole.worst, whole.stalls), (2500, 60.0, 2));

        assert_eq!(report.stalls.len(), 2);
        let first = report.stalls[0];
        assert_eq!((first.group, first.ms), (0, 60.0));
        assert_eq!((first.entities, first.pipelines), (800, 2));
        // 5 s at 10 m/s.
        assert!(first.xz.distance(Vec2::new(50.0, 0.0)) < 0.01);
        let second = report.stalls[1];
        assert_eq!((second.group, second.entities), (1, 0));
        assert!(second.xz.distance(Vec2::new(99.8, 500.0)) < 0.01);
    }

    #[test]
    fn the_file_carries_what_it_was_run_on() {
        let route = route();
        let frames: Vec<Frame> = (0..100)
            .map(|i| frame(i as f32 * 0.01, if i == 50 { 40.0 } else { 10.0 }))
            .collect();
        let report = Report::of(&route, &frames);
        let conditions = [
            ("commit", "abc1234".to_owned()),
            ("quality", "High".to_owned()),
            ("date", "2026-12-25 12:00:00".to_owned()),
        ];
        let plain = csv(&conditions, &route, &report, None);
        let lines: Vec<&str> = plain.lines().collect();
        assert_eq!(
            lines[..5],
            [
                "# wormwood benchmark route",
                "# commit: abc1234",
                "# quality: High",
                "# date: 2026-12-25 12:00:00",
                "# route: 300 m, 35.0 s",
            ]
        );
        assert!(lines.contains(&"leg,near,100,1.03,10.000,10.000,10.000,40.000,1"));
        // A leg the run never reached still has its row.
        assert!(lines.contains(&"leg,far,0,,,,,,"));
        assert!(lines.contains(&"leg,route,100,1.03,10.000,10.000,10.000,40.000,1"));
        assert!(lines.contains(&"stall,near,0.50,40.0,5,0,0,0"));
        assert!(!plain.contains("\ngpu,"));

        let detail = Detail {
            gpu: vec![
                GpuTimes {
                    frames: 10,
                    passes: BTreeMap::from([
                        ("prepass".to_owned(), 20.0),
                        ("main_pass".to_owned(), 70.0),
                    ]),
                },
                GpuTimes::default(),
            ],
            counts: vec![
                Some(Counts {
                    entities: 50_000,
                    mesh_entities: 30_000,
                    views: vec![("main view".to_owned(), 900, 14_000_000)],
                }),
                None,
            ],
        };
        let detailed = csv(&conditions, &route, &report, Some(&detail));
        assert!(detailed.starts_with(&plain));
        let lines: Vec<&str> = detailed.lines().collect();
        // The dearest pass first, after the leg's sum.
        let gpu = lines
            .iter()
            .position(|l| *l == "gpu,near,all,9.000")
            .unwrap();
        assert_eq!(lines[gpu + 1], "gpu,near,main_pass,7.000");
        assert_eq!(lines[gpu + 2], "gpu,near,prepass,2.000");
        assert!(lines.contains(&"view,near,main view,900,14000000"));
        assert!(lines.contains(&"view,near,world entities,50000,"));
    }
}
