/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Stoppages (handoff W6): how likely each is, and the one draw a step
//! of the action gets.
//!
//! The action ([`super::action`]) asks before every step whether it
//! happens. [`Draw::ask`] answers for a real weapon: one number from the
//! weapon's own sequence for each step of a shot, against a chance that
//! comes from the upper's condition, the fouling, the barrel's heat, the
//! magazine's condition and the load ([`FaultTuning::odds`], the tables
//! of `assets/data/weapon_wear.ron`). What a stoppage then is, and what
//! clears it, is the action's.
//!
//! Only a shot's own cycle is drawn for. A hand that works the handle
//! brings on nothing new; the one thing that can go wrong under it is a
//! case that stayed in the chamber staying in once more.

use bevy::prelude::*;
use serde::Deserialize;

use super::{
    action::{Action, Malfunction, Step},
    effects::pool::Dice,
    wear::{Kept, Role},
};
use crate::inventory::{
    defs::DefId,
    instance::{Chamber, ItemId},
};

/// A value and what a chance is multiplied by at it.
pub type Point = (f32, f32);

/// What a table has at `x`: a line from each row to the next, and what
/// the first and the last row have beyond them. One for an empty table.
pub fn curve(table: &[Point], x: f32) -> f32 {
    let (Some(first), Some(last)) = (table.first(), table.last()) else {
        return 1.0;
    };
    if x <= first.0 {
        return first.1;
    }
    for pair in table.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        if x <= to.0 {
            let share = (x - from.0) / (to.0 - from.0).max(1e-6);
            return from.1 + (to.1 - from.1) * share;
        }
    }
    last.1
}

/// How the chance of a stoppage is shared out among the steps of a
/// shot.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shares {
    /// The case stays in the chamber.
    pub extract: f32,
    /// It is caught in the port.
    pub eject: f32,
    /// The next round does not go in; of these, `double_feed` are two
    /// rounds at once.
    pub feed: f32,
    pub double_feed: f32,
    /// The catch does not hold the bolt on the last round.
    pub lock: f32,
}

/// How far back the bolt is shown, as a share of its travel.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoltShown {
    pub stovepipe: f32,
    pub feed: f32,
    pub double_feed: f32,
}

/// The stoppage part of `weapon_wear.ron`.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FaultTuning {
    /// The chance of a stoppage on a round from a clean rifle in
    /// perfect condition.
    pub base: f32,
    /// What multiplies it: by the upper's condition, by the fouling, by
    /// the barrel's heat, and (the feed only) by the magazine's
    /// condition. Each in rising order of its first figure.
    pub condition: Vec<Point>,
    pub fouling: Vec<Point>,
    pub heat: Vec<Point>,
    pub magazine: Vec<Point>,
    pub shares: Shares,
    /// The chance that a case that stayed in stays in once more when
    /// the handle is pulled.
    pub extract_again: f32,
    /// The chance that a round does not go off, unless its load says.
    pub dud: f32,
    pub bolt: BoltShown,
}

impl FaultTuning {
    /// Whether the tables can be read at all.
    pub fn sound(&self) -> bool {
        let rising = |table: &[Point]| table.windows(2).all(|pair| pair[0].0 < pair[1].0);
        (0.0..1.0).contains(&self.base)
            && [&self.condition, &self.fouling, &self.heat, &self.magazine]
                .into_iter()
                .all(|table| !table.is_empty() && rising(table))
            && (0.0..=1.0).contains(&self.shares.double_feed)
            && (0.0..=1.0).contains(&self.extract_again)
    }

    /// The chances of a weapon in this state.
    pub fn odds(&self, state: &State) -> Odds {
        let all = self.base
            * state.load
            * curve(&self.condition, state.upper)
            * curve(&self.fouling, state.fouling)
            * curve(&self.heat, state.barrel_c);
        let feeds = all
            * self.shares.feed
            * state
                .magazine
                .map_or(1.0, |magazine| curve(&self.magazine, magazine));
        let chance = |of: f32| of.clamp(0.0, 1.0);
        Odds {
            extract: chance(all * self.shares.extract),
            eject: chance(all * self.shares.eject),
            feed: chance(feeds * (1.0 - self.shares.double_feed)),
            double_feed: chance(feeds * self.shares.double_feed),
            lock: chance(all * self.shares.lock),
            again: self.extract_again,
        }
    }

    /// How far back a stoppage holds the bolt, as a share of its
    /// travel; nothing for one that leaves it where the action has it.
    pub fn bolt_share(&self, kind: Malfunction) -> Option<f32> {
        match kind {
            Malfunction::Stovepipe => Some(self.bolt.stovepipe),
            Malfunction::FailureToFeed => Some(self.bolt.feed),
            Malfunction::DoubleFeed => Some(self.bolt.double_feed),
            _ => None,
        }
    }
}

/// What of a weapon its chances come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct State {
    /// The upper's condition, 0 to 100.
    pub upper: f32,
    /// 0 to 1.
    pub fouling: f32,
    pub barrel_c: f32,
    /// The condition of the magazine in the well.
    pub magazine: Option<f32>,
    /// What the load in the chamber multiplies the chance by.
    pub load: f32,
}

impl State {
    /// Clean, cold and new.
    #[cfg(test)]
    pub const NEW: Self = Self {
        upper: 100.0,
        fouling: 0.0,
        barrel_c: 0.0,
        magazine: Some(100.0),
        load: 1.0,
    };
}

/// The chance of each stoppage at its step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Odds {
    pub extract: f32,
    pub eject: f32,
    /// One round stops half way; two go at once.
    pub feed: f32,
    pub double_feed: f32,
    pub lock: f32,
    /// A case that stayed in stays in once more.
    pub again: f32,
}

impl Odds {
    /// The chance of a kind at its step; a misfire's is the load's.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the Weapon tab's readout is the next commit")
    )]
    pub fn of(&self, kind: Malfunction, dud: f32) -> f32 {
        match kind {
            Malfunction::Misfire => dud,
            Malfunction::FailureToExtract => self.extract,
            Malfunction::Stovepipe => self.eject,
            Malfunction::FailureToFeed => self.feed,
            Malfunction::DoubleFeed => self.double_feed,
            Malfunction::NoLockBack => self.lock,
        }
    }
}

/// The step at which a kind happens.
pub fn step_of(kind: Malfunction) -> Step {
    match kind {
        Malfunction::Misfire => Step::Fire,
        Malfunction::FailureToExtract => Step::Extract,
        Malfunction::Stovepipe => Step::Eject,
        Malfunction::FailureToFeed | Malfunction::DoubleFeed => Step::Feed,
        Malfunction::NoLockBack => Step::Lock,
    }
}

/// What a kind is called.
pub fn label(kind: Malfunction) -> &'static str {
    match kind {
        Malfunction::Misfire => "Misfire",
        Malfunction::FailureToExtract => "Failure to extract",
        Malfunction::Stovepipe => "Stovepipe",
        Malfunction::FailureToFeed => "Failure to feed",
        Malfunction::DoubleFeed => "Double feed",
        Malfunction::NoLockBack => "Bolt did not lock back",
    }
}

/// What a stoppage shows on the weapon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// How far back the bolt is held, as a share of its travel; nothing
    /// where the action has it (closed, on a misfire, a case that
    /// stayed in and a catch that failed).
    pub bolt: Option<f32>,
    /// The fired case that stands in the port.
    pub case: Option<DefId>,
}

/// What an action that is stopped shows.
pub fn shown(tuning: &FaultTuning, action: &Action) -> Shown {
    Shown {
        bolt: action.stopped.and_then(|kind| tuning.bolt_share(kind)),
        case: match (action.stopped, action.chamber) {
            (Some(Malfunction::Stovepipe), Chamber::Spent(load)) => Some(load),
            _ => None,
        },
    }
}

/// The one who answers the action for a real weapon.
pub struct Draw<'a> {
    pub odds: &'a Odds,
    /// The weapon's own sequence.
    pub dice: &'a mut Dice,
    /// The kind that is to happen at its next step, whatever the
    /// chances (the Weapon tab's).
    pub force: &'a mut Option<Malfunction>,
    /// The case that stayed in has stayed in once more already.
    pub retried: &'a mut bool,
    /// A shot is cycling the action, not a hand.
    pub firing: bool,
    /// Nothing is drawn: the weapon never stops but when it is made to.
    pub dependable: bool,
    /// The chance that a round of a load does not go off.
    pub dud: &'a dyn Fn(DefId) -> f32,
}

impl Draw<'_> {
    /// Whether a step fails, and how. One number is drawn for a step.
    pub fn ask(&mut self, step: Step, action: &Action) -> Option<Malfunction> {
        // Clearing a case that stayed in: it may stay in once more.
        if action.stopped == Some(Malfunction::FailureToExtract) {
            if step != Step::Extract || *self.retried || self.dependable {
                return None;
            }
            let fails = self.dice.roll() < self.odds.again;
            *self.retried = fails;
            return fails.then_some(Malfunction::FailureToExtract);
        }
        if !self.firing || action.stopped.is_some() {
            return None;
        }
        if let Some(kind) = *self.force
            && step_of(kind) == step
        {
            *self.force = None;
            return Some(kind);
        }
        if self.dependable {
            return None;
        }
        let chance = match step {
            Step::Fire => match action.chamber {
                Chamber::Live(load) => (self.dud)(load),
                _ => 0.0,
            },
            Step::Extract => self.odds.extract,
            Step::Eject => self.odds.eject,
            Step::Feed => self.odds.feed + self.odds.double_feed,
            Step::Lock => self.odds.lock,
        };
        let roll = self.dice.roll();
        if roll >= chance {
            return None;
        }
        Some(match step {
            Step::Fire => Malfunction::Misfire,
            Step::Extract => Malfunction::FailureToExtract,
            Step::Eject => Malfunction::Stovepipe,
            Step::Feed if roll < self.odds.double_feed => Malfunction::DoubleFeed,
            Step::Feed => Malfunction::FailureToFeed,
            _ => Malfunction::NoLockBack,
        })
    }
}

/// A weapon stopped (W7 and the HUD hang on it). `again` when it is
/// only found still stopped: the trigger was pressed on it, or the
/// handle pulled and it did not clear.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponStopped {
    pub weapon: ItemId,
    pub kind: Malfunction,
    pub again: bool,
}

/// The stoppage of a weapon was cleared.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoppageCleared {
    pub weapon: ItemId,
    pub kind: Malfunction,
}

/// The trigger of a weapon was pressed whose barrel or upper is too
/// worn to fire.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponUnfit {
    pub weapon: ItemId,
    pub part: Role,
}

/// Somebody looked into a weapon's chamber (the Weapon tab's check now,
/// the `ChamberCheck` take after handoff 12c): they know what stopped
/// it.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChamberLooked {
    pub weapon: ItemId,
}

/// Whoever has looked into a weapon's chamber knows what stopped it,
/// until it is cleared or stops again.
fn look(mut looks: MessageReader<ChamberLooked>, mut kept: ResMut<Kept>) {
    for look in looks.read() {
        if let Some(worn) = kept.get_mut(look.weapon) {
            worn.looked = true;
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.add_message::<WeaponStopped>()
        .add_message::<StoppageCleared>()
        .add_message::<WeaponUnfit>()
        .add_message::<ChamberLooked>()
        .add_systems(Update, look);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        inventory::defs::FireMode,
        weapon::{
            action::{Bolt, Did, Hammer},
            wear::WearTuning,
        },
    };

    const RATE: f32 = 700.0;
    const BALL: DefId = DefId(1);
    const HOLDS: usize = 30;

    /// A rifle on the bench: its action, the magazine in its well (or
    /// out of it), and what answers for its steps.
    struct Bench {
        action: Action,
        magazine: Vec<DefId>,
        fitted: bool,
        odds: Odds,
        dice: Dice,
        force: Option<Malfunction>,
        retried: bool,
        dependable: bool,
        dud: f32,
        /// Rounds put in, and what became of them.
        loaded: usize,
        fired: usize,
        thrown_live: usize,
        duds: usize,
        cases: usize,
    }

    impl Bench {
        fn new(odds: Odds, seed: u64) -> Self {
            Self {
                action: Action {
                    mode: FireMode::Semi,
                    ..Action::default()
                },
                magazine: Vec::new(),
                fitted: true,
                odds,
                dice: Dice::new(seed),
                force: None,
                retried: false,
                dependable: false,
                dud: 0.0,
                loaded: 0,
                fired: 0,
                thrown_live: 0,
                duds: 0,
                cases: 0,
            }
        }

        fn fill(&mut self) {
            self.loaded += HOLDS - self.magazine.len();
            self.magazine.resize(HOLDS, BALL);
        }

        fn work(&mut self, what: &str) -> Vec<Did> {
            let dud = self.dud;
            let dud = move |_: DefId| dud;
            let mut draw = Draw {
                odds: &self.odds,
                dice: &mut self.dice,
                force: &mut self.force,
                retried: &mut self.retried,
                firing: what == "press",
                dependable: self.dependable,
                dud: &dud,
            };
            let mut hook = |step: Step, action: &Action| draw.ask(step, action);
            let feed = self.fitted.then_some(&mut self.magazine);
            let did = match what {
                "press" => {
                    let did = self.action.press(feed, RATE, &mut hook);
                    self.action.release();
                    did
                }
                "charge" => self.action.charge(feed, &mut hook),
                _ => unreachable!(),
            };
            // The bolt has all the time it needs before the next.
            self.action.since = 10.0;
            for did in &did {
                match did {
                    Did::Fired { .. } => self.fired += 1,
                    Did::Ejected { live: true, .. } => self.thrown_live += 1,
                    Did::Ejected { live: false, .. } => self.cases += 1,
                    Did::Dud { .. } => self.duds += 1,
                    Did::Cleared(_) => self.retried = false,
                    _ => {}
                }
            }
            did
        }

        fn press(&mut self) -> Vec<Did> {
            self.work("press")
        }

        fn charge(&mut self) -> Vec<Did> {
            self.work("charge")
        }

        /// Clears whatever has stopped it by that kind's own steps, and
        /// says how many pulls of the handle it took.
        fn clear(&mut self) -> usize {
            let Some(kind) = self.action.stopped else {
                return 0;
            };
            let mut pulls = 0;
            if kind == Malfunction::DoubleFeed {
                self.fitted = false;
            }
            if kind == Malfunction::NoLockBack {
                self.fill();
            }
            while self.action.stopped.is_some() {
                self.charge();
                pulls += 1;
                assert!(pulls <= 3, "{kind:?} does not clear");
            }
            if kind == Malfunction::DoubleFeed {
                self.fitted = true;
                self.charge();
            }
            pulls
        }

        /// Every round that went in is somewhere.
        fn all_there(&self) {
            let chambered = usize::from(matches!(self.action.chamber, Chamber::Live(_)));
            let jammed = self.action.jam.iter().flatten().count();
            assert_eq!(
                self.loaded,
                self.fired
                    + self.thrown_live
                    + self.duds
                    + self.magazine.len()
                    + chambered
                    + jammed,
                "rounds in are not rounds out"
            );
            let in_chamber = usize::from(matches!(self.action.chamber, Chamber::Spent(_)));
            assert_eq!(self.fired, self.cases + in_chamber, "cases");
        }

        /// Fires `shots` rounds, clearing every stoppage and filling the
        /// magazine as it empties, and says how many stoppages of each
        /// kind there were.
        fn shoot(&mut self, shots: usize) -> Vec<(Malfunction, usize)> {
            let mut counts: Vec<(Malfunction, usize)> =
                Malfunction::ALL.iter().map(|kind| (*kind, 0)).collect();
            self.fill();
            self.charge();
            let target = self.fired + shots;
            while self.fired < target {
                let did = self.press();
                for did in &did {
                    if let Did::Faulted(_, kind) = did {
                        counts.iter_mut().find(|(of, _)| of == kind).unwrap().1 += 1;
                    }
                }
                if self.action.stopped.is_some() {
                    self.clear();
                } else if self.action.bolt == Bolt::Locked {
                    self.fill();
                    self.action
                        .bolt_release(Some(&mut self.magazine), &mut |_, _| None);
                } else if !self.action.ready() || self.action.chamber == Chamber::Empty {
                    // A click on nothing: charge it.
                    if self.magazine.is_empty() {
                        self.fill();
                    }
                    self.charge();
                }
            }
            counts
        }
    }

    fn tuning() -> FaultTuning {
        WearTuning::from_repository().faults
    }

    /// The tables: a line between the rows, and the ends beyond them.
    #[test]
    fn a_table_is_read_between_its_rows() {
        let table = [(0.0, 1.0), (0.5, 2.5), (0.9, 5.0)];
        assert_eq!(curve(&table, -1.0), 1.0);
        assert_eq!(curve(&table, 0.0), 1.0);
        assert!((curve(&table, 0.25) - 1.75).abs() < 1e-6);
        assert_eq!(curve(&table, 0.5), 2.5);
        assert!((curve(&table, 0.7) - 3.75).abs() < 1e-5);
        assert_eq!(curve(&table, 2.0), 5.0);
        assert_eq!(curve(&[], 3.0), 1.0);
        assert!(tuning().sound());
    }

    /// The handoff's three points, each over 200,000 shots: a clean new
    /// rifle stops once in 5,000 rounds, one at condition 60 with
    /// fouling 0.5 once in 400, one at condition 25 with fouling 0.9
    /// once in 40. Within a fifth. Heat and a worn magazine make it
    /// worse.
    #[test]
    fn the_three_points_of_reliability() {
        let tuning = tuning();
        let points = [(100.0, 0.0, 5000.0), (60.0, 0.5, 400.0), (25.0, 0.9, 40.0)];
        const SHOTS: usize = 200_000;
        for (upper, fouling, rounds) in points {
            let state = State {
                upper,
                fouling,
                ..State::NEW
            };
            let mut bench = Bench::new(tuning.odds(&state), 180);
            let counts = bench.shoot(SHOTS);
            bench.all_there();
            let stopped: usize = counts.iter().map(|(_, count)| count).sum();
            let measured = SHOTS as f32 / stopped as f32;
            println!(
                "condition {upper:.0}, fouling {fouling}: {stopped} stoppages in {SHOTS} shots, \
                 one in {measured:.0} (asked: one in {rounds:.0}); {counts:?}"
            );
            assert!(
                (measured / rounds - 1.0).abs() < 0.2,
                "one in {measured}, not one in {rounds}"
            );
            // Every mechanical kind turns up at the worst point.
            if rounds == 40.0 {
                for (kind, count) in &counts {
                    assert_eq!(*count == 0, *kind == Malfunction::Misfire, "{kind:?}");
                }
            }
        }
        let new = tuning.odds(&State::NEW);
        let hot = tuning.odds(&State {
            barrel_c: 500.0,
            ..State::NEW
        });
        assert!(hot.eject > new.eject * 1.5 && hot.feed > new.feed * 1.5);
        let worn = tuning.odds(&State {
            magazine: Some(25.0),
            ..State::NEW
        });
        assert!(worn.feed > new.feed * 5.0 && worn.double_feed > new.double_feed * 5.0);
        assert_eq!(worn.extract, new.extract, "a magazine extracts nothing");
        // One round in 3,000 does not go off, whatever the rifle.
        let mut bench = Bench::new(new, 4);
        bench.dud = tuning.dud;
        let counts = bench.shoot(SHOTS);
        bench.all_there();
        let duds = counts
            .iter()
            .find(|(kind, _)| *kind == Malfunction::Misfire)
            .unwrap()
            .1;
        println!(
            "duds: {duds} in {SHOTS} shots, one in {:.0}",
            SHOTS as f32 / duds as f32
        );
        assert!((SHOTS as f32 / duds as f32 / 3000.0 - 1.0).abs() < 0.25);
        assert_eq!(duds, bench.duds);
    }

    /// The same weapon stops at the same shots, and another at others.
    #[test]
    fn the_same_seed_gives_the_same_sequence() {
        let odds = tuning().odds(&State {
            upper: 25.0,
            fouling: 0.9,
            ..State::NEW
        });
        let run = |seed: u64| {
            let mut bench = Bench::new(odds, seed);
            bench.fill();
            bench.charge();
            let mut stopped = Vec::new();
            for shot in 0..2000 {
                if bench.magazine.is_empty() {
                    bench.fill();
                }
                for did in bench.press() {
                    if let Did::Faulted(_, kind) = did {
                        stopped.push((shot, kind));
                    }
                }
                bench.clear();
                if !bench.action.ready() || bench.action.chamber == Chamber::Empty {
                    bench.fill();
                    bench.charge();
                }
            }
            stopped
        };
        let first = run(7);
        assert!(first.len() > 20, "{}", first.len());
        assert_eq!(run(7), first);
        assert_ne!(run(8), first);
    }

    /// Every kind is reached by forcing it, leaves the action as the
    /// table has it, is cleared by its own steps and by nothing less,
    /// and the rifle then fires again.
    #[test]
    fn every_kind_is_forced_found_and_cleared() {
        let none = tuning().odds(&State::NEW);
        for kind in Malfunction::ALL {
            let mut bench = Bench::new(none, 1);
            bench.dependable = true;
            bench.fill();
            bench.charge();
            if kind == Malfunction::NoLockBack {
                // It is the last round's.
                bench.loaded -= bench.magazine.len();
                bench.magazine.clear();
            }
            bench.force = Some(kind);
            let did = bench.press();
            assert_eq!(bench.action.stopped, Some(kind), "{did:?}");
            assert_eq!(bench.force, None, "{kind:?} is forced once");
            assert_eq!(
                did.last(),
                Some(&Did::Faulted(step_of(kind), kind)),
                "{kind:?}"
            );
            let action = bench.action;
            let found = (action.chamber, action.bolt, action.hammer);
            let expected = match kind {
                Malfunction::Misfire => (Chamber::Live(BALL), Bolt::Forward, Hammer::Down),
                Malfunction::FailureToExtract => {
                    (Chamber::Spent(BALL), Bolt::Forward, Hammer::Cocked)
                }
                Malfunction::Stovepipe => (Chamber::Spent(BALL), Bolt::Back, Hammer::Cocked),
                Malfunction::FailureToFeed | Malfunction::DoubleFeed => {
                    (Chamber::Empty, Bolt::Back, Hammer::Cocked)
                }
                Malfunction::NoLockBack => (Chamber::Empty, Bolt::Forward, Hammer::Cocked),
            };
            assert_eq!(found, expected, "{kind:?}");
            // What the model shows of it: the bolt part open, and the
            // case of a stovepipe in the port.
            let tuning = tuning();
            let bolt = match kind {
                Malfunction::Stovepipe => Some(tuning.bolt.stovepipe),
                Malfunction::FailureToFeed => Some(tuning.bolt.feed),
                Malfunction::DoubleFeed => Some(tuning.bolt.double_feed),
                _ => None,
            };
            let case = (kind == Malfunction::Stovepipe).then_some(BALL);
            assert_eq!(shown(&tuning, &action), Shown { bolt, case }, "{kind:?}");
            assert!(bolt.is_none_or(|share| share > 0.0 && share < 1.0));
            let jammed = action.jam.iter().flatten().count();
            assert_eq!(
                jammed,
                if kind == Malfunction::DoubleFeed {
                    2
                } else {
                    0
                }
            );
            // The trigger does nothing for it: at most a click.
            let fired = bench.fired;
            for _ in 0..3 {
                let did = bench.press();
                assert!(did.is_empty() || did == [Did::DryFire], "{kind:?}: {did:?}");
            }
            assert_eq!((bench.fired, bench.action.stopped), (fired, Some(kind)));
            bench.all_there();
            match kind {
                Malfunction::Misfire => {
                    // The dud comes out, and is not a round any more.
                    let did = bench.charge();
                    assert_eq!(did[0], Did::Dud { load: BALL });
                    assert!(did.contains(&Did::Cleared(kind)));
                    assert_eq!(bench.duds, 1);
                }
                Malfunction::FailureToExtract => {
                    // It may stay in once more, and then never again.
                    bench.dependable = false;
                    bench.odds.again = 1.0;
                    assert_eq!(bench.charge(), [Did::Stuck(kind)]);
                    assert_eq!(bench.action.bolt, Bolt::Forward);
                    let did = bench.charge();
                    assert!(did.contains(&Did::Ejected {
                        load: BALL,
                        live: false
                    }));
                    assert!(did.contains(&Did::Cleared(kind)));
                    bench.dependable = true;
                }
                Malfunction::Stovepipe => {
                    let did = bench.charge();
                    assert_eq!(
                        did[0],
                        Did::Ejected {
                            load: BALL,
                            live: false
                        }
                    );
                }
                Malfunction::FailureToFeed => {
                    // The round that stopped the bolt is thrown out live.
                    let left = bench.magazine.len();
                    let did = bench.charge();
                    assert_eq!(
                        did[0],
                        Did::Ejected {
                            load: BALL,
                            live: true
                        }
                    );
                    assert_eq!(bench.magazine.len(), left - 2, "one out, one chambered");
                }
                Malfunction::DoubleFeed => {
                    // With the magazine in, the handle clears nothing.
                    for _ in 0..3 {
                        assert_eq!(bench.charge(), [Did::Stuck(kind)]);
                    }
                    // Out, and twice: a round each, and it is clear.
                    bench.fitted = false;
                    let once = bench.charge();
                    assert_eq!(once.len(), 2, "{once:?}");
                    assert_eq!(once[1], Did::Stuck(kind));
                    assert_eq!(bench.action.bolt, Bolt::Back);
                    let twice = bench.charge();
                    assert!(twice.contains(&Did::Cleared(kind)), "{twice:?}");
                    assert_eq!(bench.thrown_live, 2);
                    assert_eq!(bench.action.bolt, Bolt::Forward);
                    // Magazine in, and charged.
                    bench.fitted = true;
                    bench.charge();
                }
                Malfunction::NoLockBack => {
                    // Reload and charge.
                    bench.fill();
                    let did = bench.charge();
                    assert!(did.contains(&Did::Cleared(kind)));
                }
            }
            assert_eq!(bench.action.stopped, None, "{kind:?}");
            bench.all_there();
            assert!(matches!(bench.action.chamber, Chamber::Live(_)), "{kind:?}");
            assert_eq!(
                bench.press().first(),
                Some(&Did::Fired { load: BALL }),
                "{kind:?}"
            );
        }
    }

    /// Five thousand forced stoppages, every kind in turn: every round
    /// that went in came out, as a shot, a dud or a live round thrown
    /// clear, and every shot left its case.
    #[test]
    fn nothing_is_lost_over_five_thousand_stoppages() {
        let mut odds = tuning().odds(&State::NEW);
        odds.again = 0.5;
        let mut bench = Bench::new(odds, 11);
        bench.dependable = true;
        bench.fill();
        bench.charge();
        let mut forced = 0;
        let mut pulls = 0;
        while forced < 5000 {
            let kind = Malfunction::ALL[forced % Malfunction::ALL.len()];
            // Each needs its place in the magazine: the catch the last
            // round, a double feed two rounds to go.
            match kind {
                Malfunction::NoLockBack => {
                    bench.loaded -= bench.magazine.len();
                    bench.magazine.clear();
                }
                _ if bench.magazine.len() < 3 => bench.fill(),
                _ => {}
            }
            if !matches!(bench.action.chamber, Chamber::Live(_)) || !bench.action.ready() {
                bench.fill();
                bench.charge();
                continue;
            }
            bench.force = Some(kind);
            bench.press();
            assert_eq!(bench.action.stopped, Some(kind));
            // A case may stay in once more: the chance is the bench's.
            bench.dependable = false;
            pulls += bench.clear();
            bench.dependable = true;
            bench.all_there();
            forced += 1;
        }
        // Some cases did stay in a second time.
        assert!(pulls > 5000 + 5000 / 6 + 200, "{pulls}");
        assert!(bench.thrown_live > 0 && bench.duds > 0 && bench.fired > 0);
    }
}
