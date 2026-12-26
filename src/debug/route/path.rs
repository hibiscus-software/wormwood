/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The benchmark route as data: its legs, and where the camera is and
//! which way it looks at any time on it.
//!
//! The route is a function of time alone, so two runs put the camera in
//! the same places at the same moments whatever their frame rates.

use bevy::prelude::*;
use serde::Deserialize;

use super::load::Load;

/// The route's file, under `assets/`.
pub const ROUTE_FILE: &str = "data/debug/benchmark_route.ron";

/// Legs that begin within this of where the one before ended follow it
/// without a cut, metres.
const JOINED: f32 = 0.01;

/// The file.
#[derive(Deserialize, Clone, Debug)]
pub struct Route {
    /// The map the points are on.
    pub map: String,
    /// The weather's seed for the run.
    pub seed: u64,
    /// Seconds stood still after a cut (a leg that begins somewhere other
    /// than where the last ended), for the new place to load. Not measured.
    pub settle: f32,
    /// How far ahead on the path the camera looks, metres.
    pub look_ahead: f32,
    /// The fastest the view turns towards where it should look, degrees
    /// per second.
    pub turn_rate: f32,
    pub legs: Vec<Leg>,
    /// What stands beside the route when the fixed load is asked for.
    #[serde(default)]
    pub load: Load,
    /// When each leg runs.
    #[serde(skip)]
    spans: Vec<Span>,
    /// The legs' names, one for each run of legs that share a name: the
    /// figures are given by these.
    #[serde(skip)]
    groups: Vec<String>,
}

/// A stretch of the route.
#[derive(Deserialize, Clone, Debug)]
pub enum Leg {
    /// Along `points` (world X, Z) at `speed`, `eye` metres over the
    /// ground. The ground is the terrain, or `floor` where that is higher
    /// (the river's surface by default, a bridge's deck).
    Path {
        name: String,
        speed: f32,
        eye: f32,
        #[serde(default)]
        look: Look,
        #[serde(default)]
        floor: f32,
        points: Vec<(f32, f32)>,
    },
    /// Standing at `at`, once round clockwise in `seconds`, beginning and
    /// ending at the azimuth `from` (degrees clockwise from north).
    Turn {
        name: String,
        at: (f32, f32),
        eye: f32,
        seconds: f32,
        from: f32,
    },
}

/// Where the camera looks on a path.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
pub enum Look {
    /// Along the path.
    #[default]
    Along,
    /// At a place, world X and Z.
    At(f32, f32),
}

/// When a leg runs, and how far along its path each point is.
#[derive(Clone, Debug)]
struct Span {
    group: usize,
    /// Seconds of standing still before it.
    settle: f32,
    /// The time it begins at, after the settling.
    start: f32,
    seconds: f32,
    /// Metres along the path at each point (empty for a turn).
    along: Vec<f32>,
}

/// The camera at a moment of the route.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// Which of [`Route::groups`] the moment belongs to: none while the
    /// camera stands after a cut.
    pub group: Option<usize>,
    pub xz: Vec2,
    /// Height over the ground, and the least the ground counts as.
    pub eye: f32,
    pub floor: f32,
    /// Degrees clockwise from north.
    pub azimuth: f32,
}

impl Leg {
    fn name(&self) -> &str {
        match self {
            Self::Path { name, .. } | Self::Turn { name, .. } => name,
        }
    }

    fn first(&self) -> Vec2 {
        match self {
            Self::Path { points, .. } => Vec2::from(points[0]),
            Self::Turn { at, .. } => Vec2::from(*at),
        }
    }

    fn last(&self) -> Vec2 {
        match self {
            Self::Path { points, .. } => Vec2::from(points[points.len() - 1]),
            Self::Turn { at, .. } => Vec2::from(*at),
        }
    }
}

/// The azimuth of a direction on the ground: north is -Z, east +X.
fn azimuth(direction: Vec2) -> f32 {
    direction.x.atan2(-direction.y).to_degrees()
}

/// The point `s` metres along a path; beyond its end, straight on.
fn point_at(points: &[(f32, f32)], along: &[f32], s: f32) -> Vec2 {
    let last = points.len() - 1;
    let segment = along[1..]
        .iter()
        .position(|end| s <= *end)
        .unwrap_or(last - 1);
    let (from, to) = (Vec2::from(points[segment]), Vec2::from(points[segment + 1]));
    let length = along[segment + 1] - along[segment];
    from + (to - from) * ((s - along[segment]) / length)
}

impl Route {
    /// Reads the route, and refuses one the camera could not follow.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut route: Self = ron::from_str(text).map_err(|error| error.to_string())?;
        if route.legs.is_empty() {
            return Err("the route has no legs".to_owned());
        }
        let mut clock = 0.0;
        let mut end: Option<Vec2> = None;
        for leg in &route.legs {
            let name = leg.name();
            let (seconds, along) = match leg {
                Leg::Path { speed, points, .. } => {
                    if points.len() < 2 {
                        return Err(format!("{name}: a path needs two points"));
                    }
                    if *speed <= 0.0 {
                        return Err(format!("{name}: the speed must be more than nothing"));
                    }
                    let mut along = vec![0.0];
                    for pair in points.windows(2) {
                        let step = Vec2::from(pair[0]).distance(Vec2::from(pair[1]));
                        if step < JOINED {
                            return Err(format!("{name}: two points at {:?}", pair[0]));
                        }
                        along.push(along[along.len() - 1] + step);
                    }
                    (along[along.len() - 1] / speed, along)
                }
                Leg::Turn { seconds, .. } => {
                    if *seconds <= 0.0 {
                        return Err(format!("{name}: a turn takes time"));
                    }
                    (*seconds, Vec::new())
                }
            };
            let cut = end.is_some_and(|end| end.distance(leg.first()) > JOINED);
            let settle = if cut { route.settle.max(0.0) } else { 0.0 };
            if route.groups.last().map(String::as_str) != Some(name) {
                if route.groups.iter().any(|group| group == name) {
                    return Err(format!("{name}: legs of one name must follow each other"));
                }
                route.groups.push(name.to_owned());
            }
            route.spans.push(Span {
                group: route.groups.len() - 1,
                settle,
                start: clock + settle,
                seconds,
                along,
            });
            clock += settle + seconds;
            end = Some(leg.last());
        }
        Ok(route)
    }

    /// Moves the whole route, and what stands beside it, by `offset`
    /// metres: its file gives the map's own coordinates, and the map may
    /// stand somewhere else (`WORMWOOD_WORLD_OFFSET`).
    pub fn displace(&mut self, offset: Vec2) {
        let moved = |at: &mut (f32, f32)| *at = (at.0 + offset.x, at.1 + offset.y);
        for leg in &mut self.legs {
            match leg {
                Leg::Path { points, look, .. } => {
                    points.iter_mut().for_each(moved);
                    if let Look::At(x, z) = look {
                        (*x, *z) = (*x + offset.x, *z + offset.y);
                    }
                }
                Leg::Turn { at, .. } => moved(at),
            }
        }
        self.load
            .vehicles
            .iter_mut()
            .for_each(|parked| moved(&mut parked.at));
        self.load
            .characters
            .iter_mut()
            .for_each(|walker| moved(&mut walker.at));
    }

    /// The names the figures are given by, in the order they are run.
    pub fn groups(&self) -> &[String] {
        &self.groups
    }

    /// When each of [`Self::groups`] ends, seconds into the route.
    pub fn group_ends(&self) -> Vec<f32> {
        let mut ends = vec![0.0; self.groups.len()];
        for span in &self.spans {
            ends[span.group] = span.start + span.seconds;
        }
        ends
    }

    /// Seconds from the first point to the last, the standing after cuts
    /// included.
    pub fn duration(&self) -> f32 {
        self.spans
            .last()
            .map_or(0.0, |span| span.start + span.seconds)
    }

    /// Metres travelled.
    pub fn length(&self) -> f32 {
        self.spans.iter().filter_map(|span| span.along.last()).sum()
    }

    /// Where the camera is and where it looks `t` seconds into the route.
    /// Before the route it is at the first point, after it at the last.
    pub fn sample(&self, t: f32) -> Sample {
        let last = self.spans.len() - 1;
        let index = self
            .spans
            .iter()
            .position(|span| t < span.start + span.seconds)
            .unwrap_or(last);
        let span = &self.spans[index];
        // Standing after a cut: already at the leg's beginning.
        let group = (t >= span.start || span.settle == 0.0).then_some(span.group);
        let gone = (t - span.start).clamp(0.0, span.seconds);
        match &self.legs[index] {
            Leg::Path {
                speed,
                eye,
                look,
                floor,
                points,
                ..
            } => {
                let s = gone * speed;
                let xz = point_at(points, &span.along, s);
                let towards = match look {
                    Look::Along => point_at(points, &span.along, s + self.look_ahead) - xz,
                    Look::At(x, z) => Vec2::new(*x, *z) - xz,
                };
                Sample {
                    group,
                    xz,
                    eye: *eye,
                    floor: *floor,
                    azimuth: azimuth(towards),
                }
            }
            Leg::Turn {
                at,
                eye,
                seconds,
                from,
                ..
            } => Sample {
                group,
                xz: Vec2::from(*at),
                eye: *eye,
                floor: 0.0,
                azimuth: from + 360.0 * gone / seconds,
            },
        }
    }
}

/// Turns `from` towards `to` by the shorter way, at most `most` degrees.
pub fn turn_towards(from: f32, to: f32, most: f32) -> f32 {
    let difference = (to - from + 180.0).rem_euclid(360.0) - 180.0;
    (from + difference.clamp(-most, most)).rem_euclid(360.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        core::tiered_textures::on_disk,
        world::map::{LandClass, tests::slice01},
    };

    /// The route the game ships.
    fn shipped() -> Route {
        let path = on_disk(ROUTE_FILE);
        let text = std::fs::read_to_string(&path).expect("the route file is there");
        Route::parse(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    }

    const SQUARE: &str = r#"(
        map: "nowhere", seed: 1, settle: 4.0, look_ahead: 5.0, turn_rate: 90.0,
        legs: [
            Turn(name: "spin", at: (0.0, 0.0), eye: 1.5, seconds: 10.0, from: 0.0),
            Path(name: "out", speed: 10.0, eye: 1.5,
                 points: [(0.0, 0.0), (0.0, -100.0), (50.0, -100.0)]),
            Path(name: "far", speed: 5.0, eye: 2.0, look: At(0.0, 0.0), floor: 3.0,
                 points: [(500.0, 0.0), (500.0, 50.0)]),
        ],
    )"#;

    #[test]
    fn a_route_is_a_function_of_time() {
        let route = Route::parse(SQUARE).unwrap();
        assert_eq!(route.groups(), ["spin", "out", "far"]);
        // 10 s of turning, 150 m at 10 m/s, 4 s after the cut, 50 m at 5.
        assert_eq!(route.duration(), 10.0 + 15.0 + 4.0 + 10.0);
        assert_eq!(route.group_ends(), [10.0, 25.0, 39.0]);
        assert_eq!(route.length(), 200.0);

        // Half way round, looking south.
        let turn = route.sample(5.0);
        assert_eq!((turn.group, turn.xz), (Some(0), Vec2::ZERO));
        assert!((turn.azimuth - 180.0).abs() < 1e-3);

        // 30 m out, heading north.
        let out = route.sample(13.0);
        assert_eq!(out.group, Some(1));
        assert!(out.xz.distance(Vec2::new(0.0, -30.0)) < 1e-3);
        assert!(out.azimuth.abs() < 1e-3);
        // Coming to the corner the view swings east before the camera
        // turns: 2 m short of it, 3 m of the 5 looked ahead are round it.
        let corner = route.sample(10.0 + 9.8);
        assert!(corner.azimuth > 50.0 && corner.azimuth < 60.0);
        // At the end of a path it looks straight on.
        let end = route.sample(24.999);
        assert!((end.azimuth - 90.0).abs() < 1e-2);

        // Standing after the cut: at the next leg's start, in no leg.
        let cut = route.sample(27.0);
        assert_eq!((cut.group, cut.xz), (None, Vec2::new(500.0, 0.0)));
        // On the last leg, looking back west at the origin.
        let far = route.sample(29.0);
        assert_eq!((far.group, far.floor, far.eye), (Some(2), 3.0, 2.0));
        assert!((far.azimuth + 90.0).abs() < 1e-3);
        // Past the end it stays at the last point.
        assert_eq!(route.sample(1e6).xz, Vec2::new(500.0, 50.0));
    }

    #[test]
    fn a_broken_route_is_refused() {
        let broken = |legs: &str| {
            Route::parse(&format!(
                r#"(map: "m", seed: 1, settle: 1.0, look_ahead: 5.0, turn_rate: 90.0,
                    legs: [{legs}])"#
            ))
            .unwrap_err()
        };
        assert!(broken("").contains("no legs"));
        assert!(
            broken(r#"Path(name: "a", speed: 1.0, eye: 1.0, points: [(0.0, 0.0)])"#)
                .contains("two points")
        );
        assert!(
            broken(r#"Path(name: "a", speed: 0.0, eye: 1.0, points: [(0.0, 0.0), (1.0, 0.0)])"#)
                .contains("speed")
        );
    }

    #[test]
    fn the_view_turns_the_shorter_way() {
        assert_eq!(turn_towards(10.0, 50.0, 90.0), 50.0);
        assert_eq!(turn_towards(10.0, 50.0, 15.0), 25.0);
        // Through north, not the long way round.
        assert_eq!(turn_towards(350.0, 20.0, 15.0), 5.0);
        assert_eq!(turn_towards(20.0, 350.0, 15.0), 5.0);
        // A whole turn more is no turn.
        assert!((turn_towards(90.0, 450.0, 15.0) - 90.0).abs() < 1e-3);
    }

    /// The shot follows `sample` frame by frame: stepped through at 60 Hz,
    /// the camera covers the length and takes the time the file gives.
    #[test]
    fn the_shipped_route_runs_as_long_and_as_far_as_its_file_says() {
        let route = shipped();
        assert_eq!(route.map, "slice01");
        assert_eq!(
            route.groups(),
            [
                "turn_spawn",
                "town",
                "river",
                "open",
                "forest",
                "turn_forest"
            ]
        );
        let duration = route.duration();
        assert!(
            (180.0..=240.0).contains(&duration),
            "three to four minutes, not {duration} s"
        );

        let step = 1.0 / 60.0;
        let (mut travelled, mut measured, mut standing) = (0.0, 0.0, 0.0);
        let mut before = route.sample(0.0);
        let mut t = 0.0;
        while t < duration {
            t += step;
            let now = route.sample(t);
            match (before.group, now.group) {
                (Some(_), Some(_)) => {
                    travelled += before.xz.distance(now.xz);
                    measured += step;
                }
                _ => standing += step,
            }
            before = now;
        }
        let length = route.length();
        assert!(
            (travelled - length).abs() < 0.01 * length,
            "{travelled} m run, {length} m in the file"
        );
        // One cut, between the river and the open ground.
        assert!((standing - route.settle).abs() < 0.1, "{standing} s stood");
        assert!((measured + standing - duration).abs() < 0.1);
    }

    /// The fixed load is in view of the `town` leg, on the map's ground
    /// and out of the camera's way, and is made of things the game has.
    #[test]
    fn the_shipped_load_stands_beside_the_town_leg() {
        let route = shipped();
        let (map, _) = slice01();
        assert_eq!(route.load.vehicles.len(), 3);
        assert_eq!(route.load.characters.len(), 4);
        let town = route.groups().iter().position(|g| g == "town").unwrap();
        let mut line = Vec::new();
        let mut t = 0.0;
        while t <= route.duration() {
            let at = route.sample(t);
            if at.group == Some(town) {
                line.push(at.xz);
            }
            t += 0.05;
        }
        let off_line = |at: (f32, f32)| {
            line.iter()
                .map(|p| p.distance(Vec2::from(at)))
                .fold(f32::MAX, f32::min)
        };
        for parked in &route.load.vehicles {
            let off = off_line(parked.at);
            assert!((2.0..12.0).contains(&off), "{} is {off} m off", parked.id);
            assert!(!map.land_use.class_at(Vec2::from(parked.at)).is_water());
            assert!(on_disk(&format!("data/vehicles/{}.ron", parked.id)).is_file());
        }
        let characters = std::fs::read_to_string(on_disk("data/characters.ron")).unwrap();
        for walker in &route.load.characters {
            let off = off_line(walker.at);
            assert!((1.5..12.0).contains(&off), "{} is {off} m off", walker.id);
            assert!(characters.contains(&format!("\"{}\": (", walker.id)));
            assert!(walker.speed > 0.0);
        }
    }

    #[test]
    fn the_shipped_route_stays_on_the_slice_and_above_the_ground() {
        let (map, heightmap) = slice01();
        let mut route = shipped();
        route.displace(map.offset);
        let (low, high) = (
            heightmap.origin() + Vec2::splat(16.0),
            heightmap.origin() + Vec2::splat(heightmap.size() - 16.0),
        );
        let mut t = 0.0;
        while t <= route.duration() {
            let at = route.sample(t);
            assert!(
                at.xz.cmpge(low).all() && at.xz.cmple(high).all(),
                "{} at {t:.1} s is off the slice",
                at.xz
            );
            let terrain = heightmap.height_at(at.xz.x, at.xz.y);
            let camera = terrain.max(at.floor) + at.eye;
            assert!(camera >= terrain + 1.0 && camera >= 1.0);
            // Over water only on the bridge, a jeep's eye height over
            // its deck.
            if map.land_use.class_at(at.xz).is_water() {
                assert_eq!(map.land_use.class_at(at.xz), LandClass::River);
                assert!(
                    (camera - 8.4).abs() < 0.01,
                    "{camera} m over the river at {}",
                    at.xz
                );
            }
            t += 0.05;
        }
    }
}
