/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The action of a self-loading weapon (handoff W4): what is in the
//! chamber, where the bolt and the hammer are, and what a press of the
//! trigger, a pull of the charging handle or a touch of the bolt catch
//! does to them. No input, no animation and no ECS in it: it is driven
//! by calls and says what it did. [`super::fire`] reads it from a weapon
//! instance and writes it back.
//!
//! Every step that can go wrong asks [`Faults`] first, which may refuse
//! it ([`Malfunction`], handoff W6). The action then stops as that kind
//! of stoppage leaves a rifle, does nothing for the trigger, and is
//! cleared by that kind's own steps and no others. Whether a step is
//! refused is not the action's to say: [`super::faults`] draws for it.

use crate::inventory::{
    defs::{DefId, FireMode},
    instance::Chamber,
};

/// Where the bolt is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Bolt {
    /// Closed on the chamber.
    #[default]
    Forward,
    /// Drawn back and held there by a hand, or stopped short of
    /// closing by a stoppage.
    Back,
    /// Held back by the bolt catch.
    Locked,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Hammer {
    #[default]
    Cocked,
    Down,
}

/// One thing the action does on its way round, which a fault may stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// The hammer has fallen on a live round: it goes off.
    Fire,
    /// The case, or the round, is drawn out of the chamber.
    Extract,
    /// And thrown out of the port.
    Eject,
    /// The top round of the magazine goes into the chamber.
    Feed,
    /// The catch holds the bolt back on an empty magazine.
    Lock,
}

/// A stoppage (handoff W6): the step that did not happen, what is then
/// found, and what clears it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Malfunction {
    /// `Fire`: the hammer fell and the round did not go off. The hammer
    /// is down on a round that is still in the chamber. Charging throws
    /// the dud out and takes the next round in.
    Misfire,
    /// `Extract`: the fired case stayed in the chamber and the bolt
    /// closed on it again. The trigger clicks. Charging draws it out,
    /// though it may take a second pull.
    FailureToExtract,
    /// `Eject`: the case was drawn out and caught in the port by the
    /// closing bolt, which it holds part open. Charging throws it clear.
    Stovepipe,
    /// `Feed`: the top round stopped on its way in and the bolt on it,
    /// part open. Charging throws that round out and takes the next in.
    FailureToFeed,
    /// `Feed`: two rounds left the magazine at once and are wedged
    /// under the bolt. Nothing moves until the magazine is out; then
    /// the handle is worked twice, a round falling clear each time, and
    /// the magazine goes back in and the rifle is charged.
    DoubleFeed,
    /// `Lock`: the catch did not hold the bolt on the last round, and
    /// it closed on an empty chamber. The trigger clicks. A magazine
    /// and the charging handle put it right.
    NoLockBack,
}

impl Malfunction {
    pub const ALL: [Self; 6] = [
        Self::Misfire,
        Self::FailureToExtract,
        Self::Stovepipe,
        Self::FailureToFeed,
        Self::DoubleFeed,
        Self::NoLockBack,
    ];
}

/// Asked before each step that can go wrong, with the action as it then
/// stands. Which kind a refused step makes is the step's; only at
/// `Feed` does the answer choose, between one round and two.
pub type Faults<'a> = &'a mut dyn FnMut(Step, &Action) -> Option<Malfunction>;

/// The faults of a weapon that never fails.
#[cfg(test)]
pub fn none(_: Step, _: &Action) -> Option<Malfunction> {
    None
}

/// The magazine in the well: its rounds, the top one last. Nothing with
/// the well empty.
pub type Feed<'a> = Option<&'a mut Vec<DefId>>;

/// One thing the action did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Did {
    /// A round of this load went off.
    Fired {
        load: DefId,
    },
    /// The hammer fell on nothing.
    DryFire,
    /// Something left the port: a fired case, or a round that was never
    /// fired (`live`).
    Ejected {
        load: DefId,
        live: bool,
    },
    Chambered {
        load: DefId,
    },
    LockedBack,
    /// The bolt went forward off the catch.
    Released,
    /// The action stopped at this step, in this way.
    Faulted(Step, Malfunction),
    /// A round that did not go off left the port: it is no round any
    /// more.
    Dud {
        load: DefId,
    },
    /// The handle was worked and the stoppage is still there.
    Stuck(Malfunction),
    /// The stoppage is cleared.
    Cleared(Malfunction),
}

/// The action as it stands.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Action {
    pub chamber: Chamber,
    pub bolt: Bolt,
    pub hammer: Hammer,
    pub mode: FireMode,
    /// The trigger is held.
    pub trigger: bool,
    /// Seconds since the last shot left.
    pub since: f32,
    /// What has stopped it, until it is cleared.
    pub stopped: Option<Malfunction>,
    /// The two rounds of a double feed, out of the magazine and not in
    /// the chamber.
    pub jam: [Option<DefId>; 2],
}

/// `since` is not counted past this: long enough for any rate.
pub const IDLE: f32 = 10.0;

impl Default for Action {
    fn default() -> Self {
        Self {
            chamber: Chamber::Empty,
            bolt: Bolt::Forward,
            hammer: Hammer::Cocked,
            mode: FireMode::Safe,
            trigger: false,
            since: IDLE,
            stopped: None,
            jam: [None; 2],
        }
    }
}

/// Seconds between shots at a rate in rounds a minute.
pub fn interval(rate_rpm: f32) -> f32 {
    60.0 / rate_rpm.max(1.0)
}

impl Action {
    /// The hammer would fall if the trigger were pressed.
    pub fn ready(&self) -> bool {
        self.mode != FireMode::Safe && self.bolt == Bolt::Forward && self.hammer == Hammer::Cocked
    }

    /// Whether the mode fires for as long as the trigger is held.
    fn repeats(&self) -> bool {
        matches!(self.mode, FireMode::Auto | FireMode::Burst)
    }

    /// The stoppage is over.
    fn clear(&mut self, out: &mut Vec<Did>) {
        if let Some(kind) = self.stopped.take() {
            out.push(Did::Cleared(kind));
        }
    }

    /// Whether a held trigger fires a shot within the next `seconds`.
    pub fn due(&self, seconds: f32, rate_rpm: f32) -> bool {
        self.trigger && self.repeats() && self.ready() && self.since + seconds >= interval(rate_rpm)
    }

    /// The bolt comes back: what is in the chamber is drawn out and
    /// thrown clear, and the hammer is cocked. Says whether it came all
    /// the way and may now go forward. Under a hand this is what clears
    /// a stoppage, or does not.
    fn open(&mut self, feed: &mut Feed, faults: Faults, out: &mut Vec<Did>) -> bool {
        match self.stopped {
            // Two rounds wedged: with the magazine in, nothing moves;
            // with it out, one falls clear at each pull.
            Some(kind @ Malfunction::DoubleFeed) => {
                if feed.is_some() {
                    out.push(Did::Stuck(kind));
                    return false;
                }
                self.bolt = Bolt::Back;
                if let Some(load) = self.jam[1].take().or_else(|| self.jam[0].take()) {
                    out.push(Did::Ejected { load, live: true });
                }
                if self.jam.iter().any(Option::is_some) {
                    out.push(Did::Stuck(kind));
                    return false;
                }
                self.clear(out);
                return true;
            }
            // The round that stopped the bolt is thrown out.
            Some(Malfunction::FailureToFeed) => {
                self.bolt = Bolt::Back;
                if let Some(load) = feed.as_deref_mut().and_then(Vec::pop) {
                    out.push(Did::Ejected { load, live: true });
                }
                self.clear(out);
                return true;
            }
            _ => {}
        }
        self.bolt = Bolt::Back;
        if let Chamber::Live(load) | Chamber::Spent(load) = self.chamber {
            // A case in the port is out of the chamber already.
            if self.stopped != Some(Malfunction::Stovepipe) {
                if faults(Step::Extract, self).is_some() {
                    // The bolt goes home over it, and the hammer with it.
                    self.bolt = Bolt::Forward;
                    self.hammer = Hammer::Cocked;
                    let kind = Malfunction::FailureToExtract;
                    if self.stopped == Some(kind) {
                        out.push(Did::Stuck(kind));
                    } else {
                        self.stopped = Some(kind);
                        out.push(Did::Faulted(Step::Extract, kind));
                    }
                    return false;
                }
                if self.stopped.is_none() && faults(Step::Eject, self).is_some() {
                    self.hammer = Hammer::Cocked;
                    self.stopped = Some(Malfunction::Stovepipe);
                    out.push(Did::Faulted(Step::Eject, Malfunction::Stovepipe));
                    return false;
                }
            }
            let live = matches!(self.chamber, Chamber::Live(_));
            self.chamber = Chamber::Empty;
            out.push(if live && self.stopped == Some(Malfunction::Misfire) {
                Did::Dud { load }
            } else {
                Did::Ejected { load, live }
            });
        }
        self.hammer = Hammer::Cocked;
        self.clear(out);
        true
    }

    /// The bolt goes forward: it takes the top round with it, or is
    /// caught on an empty magazine, or closes on what is there.
    fn shut(&mut self, feed: &mut Feed, faults: Faults, out: &mut Vec<Did>) {
        let empty = self.chamber == Chamber::Empty;
        let step = match feed.as_deref() {
            Some(rounds) if empty && !rounds.is_empty() => Some(Step::Feed),
            Some(_) if empty => Some(Step::Lock),
            _ => None,
        };
        if let Some(step) = step
            && let Some(asked) = faults(step, self)
        {
            let kind = match (step, feed.as_deref_mut()) {
                // A catch that fails lets the bolt close on nothing.
                (Step::Lock, _) => {
                    self.bolt = Bolt::Forward;
                    Malfunction::NoLockBack
                }
                // Two at once, if there are two.
                (_, Some(rounds)) if asked == Malfunction::DoubleFeed && rounds.len() >= 2 => {
                    self.jam = [rounds.pop(), rounds.pop()];
                    Malfunction::DoubleFeed
                }
                _ => Malfunction::FailureToFeed,
            };
            self.stopped = Some(kind);
            out.push(Did::Faulted(step, kind));
            return;
        }
        match step {
            Some(Step::Lock) => {
                self.bolt = Bolt::Locked;
                out.push(Did::LockedBack);
                return;
            }
            Some(_) => {
                if let Some(load) = feed.as_deref_mut().and_then(Vec::pop) {
                    self.chamber = Chamber::Live(load);
                    out.push(Did::Chambered { load });
                }
            }
            None => {}
        }
        self.bolt = Bolt::Forward;
    }

    /// The hammer falls. On a live round it goes off and the action
    /// cycles; on anything else it clicks. Says whether a shot left.
    fn drop_hammer(&mut self, feed: &mut Feed, faults: Faults, out: &mut Vec<Did>) -> bool {
        self.hammer = Hammer::Down;
        let Chamber::Live(load) = self.chamber else {
            out.push(Did::DryFire);
            return false;
        };
        if faults(Step::Fire, self).is_some() {
            self.stopped = Some(Malfunction::Misfire);
            out.push(Did::Faulted(Step::Fire, Malfunction::Misfire));
            return false;
        }
        self.go_off(load, feed, faults, out);
        true
    }

    /// The round in the chamber goes off and the action cycles.
    fn go_off(&mut self, load: DefId, feed: &mut Feed, faults: Faults, out: &mut Vec<Did>) {
        self.chamber = Chamber::Spent(load);
        self.since = 0.0;
        out.push(Did::Fired { load });
        if self.open(feed, faults, out) {
            self.shut(feed, faults, out);
        }
    }

    /// The round in the chamber of a closed bolt fires by itself, from
    /// the heat of the barrel (handoff W6): no hammer falls, and the
    /// action cycles as for any shot. A round that misfired is dead.
    pub fn cook_off(&mut self, mut feed: Feed, faults: Faults) -> Vec<Did> {
        let mut out = Vec::new();
        if self.stopped.is_none()
            && self.bolt == Bolt::Forward
            && let Chamber::Live(load) = self.chamber
        {
            self.go_off(load, &mut feed, faults, &mut out);
        }
        out
    }

    /// The trigger is pressed. One shot if the action is ready and the
    /// bolt has had time to close since the last; a click on an empty
    /// chamber; nothing on Safe, with the bolt back or the hammer down.
    pub fn press(&mut self, mut feed: Feed, rate_rpm: f32, faults: Faults) -> Vec<Did> {
        let mut out = Vec::new();
        if self.trigger {
            return out;
        }
        self.trigger = true;
        if self.ready() && self.since >= interval(rate_rpm) {
            self.drop_hammer(&mut feed, faults, &mut out);
        }
        out
    }

    /// The trigger is let go.
    pub fn release(&mut self) {
        self.trigger = false;
    }

    /// Time passes. With the trigger held on a mode that repeats, a shot
    /// leaves every interval for as long as there is a round to fire;
    /// each is told with the seconds into this step at which it left,
    /// so that the rate does not depend on how long a step is.
    pub fn tick(
        &mut self,
        seconds: f32,
        mut feed: Feed,
        rate_rpm: f32,
        faults: Faults,
    ) -> Vec<(f32, Did)> {
        let mut out = Vec::new();
        let every = interval(rate_rpm);
        self.since += seconds;
        while self.trigger && self.repeats() && self.ready() && self.since >= every {
            // What is left over is the time since this shot. An action
            // that only now became ready fires at the start of the step.
            let over = (self.since - every).min(seconds);
            let mut did = Vec::new();
            let fired = self.drop_hammer(&mut feed, faults, &mut did);
            out.extend(did.into_iter().map(|did| (seconds - over, did)));
            if !fired {
                break;
            }
            self.since = over;
        }
        self.since = self.since.min(IDLE);
        out
    }

    /// The charging handle is pulled all the way and held: whatever is
    /// in the chamber comes out, a live round included.
    pub fn pull_back(&mut self, mut feed: Feed, faults: Faults) -> Vec<Did> {
        let mut out = Vec::new();
        self.open(&mut feed, faults, &mut out);
        out
    }

    /// The handle is let go: the bolt takes the top round forward. A
    /// bolt that a stoppage holds stays where it is.
    pub fn let_go(&mut self, mut feed: Feed, faults: Faults) -> Vec<Did> {
        let mut out = Vec::new();
        if self.bolt == Bolt::Back && self.stopped.is_none() {
            self.shut(&mut feed, faults, &mut out);
        }
        out
    }

    /// The handle is pulled and let go in one move (the `Cycle` take).
    pub fn charge(&mut self, mut feed: Feed, faults: Faults) -> Vec<Did> {
        let was = self.bolt;
        let mut out = Vec::new();
        if self.open(&mut feed, faults, &mut out) {
            self.shut(&mut feed, faults, &mut out);
        }
        if was == Bolt::Locked && self.bolt == Bolt::Forward {
            out.push(Did::Released);
        }
        out
    }

    /// The bolt catch is pressed: a locked bolt goes forward and takes
    /// the top round with it. On an empty magazine the follower holds
    /// the catch up and nothing happens.
    pub fn bolt_release(&mut self, mut feed: Feed, faults: Faults) -> Vec<Did> {
        let mut out = Vec::new();
        let held = feed.as_deref().is_some_and(|rounds| rounds.is_empty());
        if self.bolt != Bolt::Locked || held {
            return out;
        }
        self.bolt = Bolt::Back;
        self.shut(&mut feed, faults, &mut out);
        if self.bolt == Bolt::Forward {
            out.push(Did::Released);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 700.0;
    const BALL: DefId = DefId(1);
    const TRACER: DefId = DefId(2);

    fn loaded(mode: FireMode) -> Action {
        Action {
            chamber: Chamber::Live(BALL),
            mode,
            ..Action::default()
        }
    }

    fn shots(did: &[Did]) -> Vec<DefId> {
        did.iter()
            .filter_map(|did| match did {
                Did::Fired { load } => Some(*load),
                _ => None,
            })
            .collect()
    }

    /// A press on a live round: it fires, the case leaves, the hammer is
    /// cocked again and the next round is in the chamber.
    #[test]
    fn a_shot_cycles_the_action() {
        let mut action = loaded(FireMode::Semi);
        let mut magazine = vec![BALL, TRACER];
        let did = action.press(Some(&mut magazine), RATE, &mut none);
        assert_eq!(
            did,
            [
                Did::Fired { load: BALL },
                Did::Ejected {
                    load: BALL,
                    live: false
                },
                Did::Chambered { load: TRACER },
            ]
        );
        assert_eq!(
            (action.chamber, action.bolt, action.hammer),
            (Chamber::Live(TRACER), Bolt::Forward, Hammer::Cocked)
        );
        assert_eq!(magazine, [BALL]);
    }

    /// Semi: one shot a press, however long it is held; and not sooner
    /// than the bolt can close.
    #[test]
    fn semi_fires_once_a_press() {
        let mut action = loaded(FireMode::Semi);
        let mut magazine = vec![BALL; 10];
        assert_eq!(
            shots(&action.press(Some(&mut magazine), RATE, &mut none)).len(),
            1
        );
        for _ in 0..120 {
            assert!(
                action
                    .tick(1.0 / 60.0, Some(&mut magazine), RATE, &mut none)
                    .is_empty()
            );
        }
        // Held: a second press is not one.
        assert!(
            action
                .press(Some(&mut magazine), RATE, &mut none)
                .is_empty()
        );
        action.release();
        assert_eq!(
            shots(&action.press(Some(&mut magazine), RATE, &mut none)).len(),
            1
        );
        // Let go and pressed again at once: the bolt is still on its way.
        action.release();
        assert!(
            action
                .press(Some(&mut magazine), RATE, &mut none)
                .is_empty()
        );
        action.release();
        action.tick(0.1, Some(&mut magazine), RATE, &mut none);
        assert_eq!(
            shots(&action.press(Some(&mut magazine), RATE, &mut none)).len(),
            1
        );
        assert_eq!(magazine.len(), 7);
    }

    /// Auto: the same number of shots in the same time whatever the
    /// length of a step, each told with when in its step it left.
    #[test]
    fn auto_keeps_its_rate_at_any_step() {
        let mut counts = Vec::new();
        for hertz in [30.0_f32, 60.0, 64.0, 144.0] {
            let mut action = loaded(FireMode::Auto);
            let mut magazine = vec![BALL; 200];
            let mut fired = shots(&action.press(Some(&mut magazine), RATE, &mut none)).len();
            let step = 1.0 / hertz;
            let steps = (2.0 * hertz).round() as usize;
            let mut times = Vec::new();
            for at in 0..steps {
                for (into, did) in action.tick(step, Some(&mut magazine), RATE, &mut none) {
                    assert!((0.0..=step + 1e-6).contains(&into), "{into}");
                    if matches!(did, Did::Fired { .. }) {
                        fired += 1;
                        times.push(at as f32 * step + into);
                    }
                }
            }
            // Evenly spaced, a 700th of a minute apart.
            for pair in times.windows(2) {
                assert!(
                    (pair[1] - pair[0] - 60.0 / RATE).abs() < 1e-3,
                    "{hertz}: {pair:?}"
                );
            }
            counts.push(fired);
        }
        // Two seconds at 700 a minute: the first and twenty-three more.
        assert_eq!(counts, [24, 24, 24, 24]);
        // Let go, it stops.
        let mut action = loaded(FireMode::Auto);
        let mut magazine = vec![BALL; 30];
        action.press(Some(&mut magazine), RATE, &mut none);
        action.tick(0.2, Some(&mut magazine), RATE, &mut none);
        action.release();
        let left = magazine.len();
        assert!(
            action
                .tick(1.0, Some(&mut magazine), RATE, &mut none)
                .is_empty()
        );
        assert_eq!(magazine.len(), left);
    }

    /// Mixed loads leave in the order they lie, the last in first.
    #[test]
    fn mixed_loads_fire_in_order() {
        let mut action = loaded(FireMode::Auto);
        let mut magazine = vec![BALL, BALL, TRACER, BALL, TRACER];
        let mut fired = shots(&action.press(Some(&mut magazine), RATE, &mut none));
        for _ in 0..200 {
            let did = action.tick(1.0 / 64.0, Some(&mut magazine), RATE, &mut none);
            fired.extend(shots(
                &did.into_iter().map(|(_, did)| did).collect::<Vec<_>>(),
            ));
        }
        assert_eq!(fired, [BALL, TRACER, BALL, TRACER, BALL, BALL]);
    }

    /// The last round out of a fitted magazine leaves the bolt on the
    /// catch; with no magazine the bolt closes on nothing; and then the
    /// trigger does nothing, or clicks once.
    #[test]
    fn empty_locks_back_and_clicks() {
        let mut action = loaded(FireMode::Semi);
        let mut magazine: Vec<DefId> = Vec::new();
        let did = action.press(Some(&mut magazine), RATE, &mut none);
        assert_eq!(did.last(), Some(&Did::LockedBack));
        assert_eq!(
            (action.chamber, action.bolt),
            (Chamber::Empty, Bolt::Locked)
        );
        action.release();
        action.tick(1.0, Some(&mut magazine), RATE, &mut none);
        // Bolt back: nothing at all, and the hammer stays cocked.
        assert!(
            action
                .press(Some(&mut magazine), RATE, &mut none)
                .is_empty()
        );
        assert_eq!(action.hammer, Hammer::Cocked);
        // The catch will not let go on an empty magazine.
        assert!(
            action
                .bolt_release(Some(&mut magazine), &mut none)
                .is_empty()
        );

        // No magazine: the bolt closes on an empty chamber.
        let mut action = loaded(FireMode::Semi);
        let did = action.press(None, RATE, &mut none);
        assert_eq!(did.len(), 2);
        assert_eq!(
            (action.chamber, action.bolt),
            (Chamber::Empty, Bolt::Forward)
        );
        action.release();
        action.tick(1.0, None, RATE, &mut none);
        // One click, and then the hammer is down: nothing more.
        assert_eq!(action.press(None, RATE, &mut none), [Did::DryFire]);
        action.release();
        assert!(action.press(None, RATE, &mut none).is_empty());
        assert_eq!(action.hammer, Hammer::Down);
    }

    /// Safe: nothing, whatever is in the chamber.
    #[test]
    fn safe_does_nothing() {
        let mut action = loaded(FireMode::Safe);
        let mut magazine = vec![BALL; 3];
        assert!(
            action
                .press(Some(&mut magazine), RATE, &mut none)
                .is_empty()
        );
        assert!(
            action
                .tick(1.0, Some(&mut magazine), RATE, &mut none)
                .is_empty()
        );
        assert_eq!(
            action,
            Action {
                trigger: true,
                ..loaded(FireMode::Safe)
            }
        );
        assert!(!action.ready());
    }

    /// Charging throws out what is in the chamber, a live round as a
    /// live round, and takes the top round forward; it cocks a fallen
    /// hammer; on an empty magazine it leaves the bolt on the catch.
    #[test]
    fn charging_clears_and_chambers() {
        let mut action = loaded(FireMode::Semi);
        let mut magazine = vec![BALL, TRACER];
        let did = action.charge(Some(&mut magazine), &mut none);
        assert_eq!(
            did,
            [
                Did::Ejected {
                    load: BALL,
                    live: true
                },
                Did::Chambered { load: TRACER },
            ]
        );
        // After a click: cocked again, and it fires.
        let mut action = Action {
            mode: FireMode::Semi,
            ..Action::default()
        };
        assert_eq!(action.press(None, RATE, &mut none), [Did::DryFire]);
        action.release();
        let did = action.charge(Some(&mut magazine), &mut none);
        assert_eq!(did, [Did::Chambered { load: BALL }]);
        assert_eq!(action.hammer, Hammer::Cocked);
        assert_eq!(
            shots(&action.press(Some(&mut magazine), RATE, &mut none)),
            [BALL]
        );
        assert_eq!(action.bolt, Bolt::Locked);
        // A fresh magazine and the catch: forward with the top round.
        let mut fresh = vec![TRACER; 30];
        let did = action.bolt_release(Some(&mut fresh), &mut none);
        assert_eq!(did, [Did::Chambered { load: TRACER }, Did::Released]);
        assert_eq!((action.bolt, fresh.len()), (Bolt::Forward, 29));
        // No magazine and the catch: it closes on nothing.
        action.bolt = Bolt::Locked;
        action.chamber = Chamber::Empty;
        assert_eq!(action.bolt_release(None, &mut none), [Did::Released]);
        // In two halves, as the take has it.
        let mut action = loaded(FireMode::Semi);
        let did = action.pull_back(None, &mut none);
        assert_eq!(did.len(), 1);
        assert_eq!((action.bolt, action.chamber), (Bolt::Back, Chamber::Empty));
        assert!(action.press(None, RATE, &mut none).is_empty(), "bolt back");
        assert_eq!(action.let_go(Some(&mut fresh), &mut none).len(), 1);
        assert_eq!(action.bolt, Bolt::Forward);
        // Charged on an empty magazine: caught.
        let mut empty: Vec<DefId> = Vec::new();
        let did = Action::default().charge(Some(&mut empty), &mut none);
        assert_eq!(did, [Did::LockedBack]);
    }

    /// A round that cooks off fires with no press, on Safe too, and the
    /// action cycles; nothing cooks off in an open bolt or an empty
    /// chamber.
    #[test]
    fn a_cook_off_cycles_the_action() {
        let mut action = loaded(FireMode::Safe);
        let mut magazine = vec![BALL, TRACER];
        let did = action.cook_off(Some(&mut magazine), &mut none);
        assert_eq!(shots(&did), [BALL]);
        assert_eq!(
            (action.chamber, action.bolt, action.hammer, action.since),
            (Chamber::Live(TRACER), Bolt::Forward, Hammer::Cocked, 0.0)
        );
        assert_eq!(magazine, [BALL]);
        action.bolt = Bolt::Back;
        assert!(action.cook_off(Some(&mut magazine), &mut none).is_empty());
        let mut empty = Action::default();
        assert!(empty.cook_off(Some(&mut magazine), &mut none).is_empty());
    }

    /// Each step that can go wrong is asked for, in order, and a step
    /// that is refused stops the action as its kind leaves a rifle.
    /// (`faults` has each kind found and cleared.)
    #[test]
    fn a_fault_stops_the_action_where_it_is() {
        let refuse = |wanted: Step, kind: Malfunction| {
            move |step: Step, _: &Action| (step == wanted).then_some(kind)
        };
        let run = |wanted: Step, kind: Malfunction| {
            let mut action = loaded(FireMode::Semi);
            let mut magazine = vec![BALL, TRACER];
            let did = action.press(Some(&mut magazine), RATE, &mut refuse(wanted, kind));
            assert_eq!(did.last(), Some(&Did::Faulted(wanted, kind)));
            assert_eq!(action.stopped, Some(kind));
            (action, magazine.len(), did)
        };
        // A misfire: the hammer is down on a round that is still there.
        let (action, left, did) = run(Step::Fire, Malfunction::Misfire);
        assert_eq!(did.len(), 1);
        assert_eq!(
            (action.chamber, action.bolt, action.hammer, left),
            (Chamber::Live(BALL), Bolt::Forward, Hammer::Down, 2)
        );
        // The case stays in, and the bolt closes on it.
        let (action, left, _) = run(Step::Extract, Malfunction::FailureToExtract);
        assert_eq!(
            (action.chamber, action.bolt, left),
            (Chamber::Spent(BALL), Bolt::Forward, 2)
        );
        // It is caught in the port: nothing fed.
        let (action, left, _) = run(Step::Eject, Malfunction::Stovepipe);
        assert_eq!(
            (action.chamber, action.bolt, left),
            (Chamber::Spent(BALL), Bolt::Back, 2)
        );
        let (action, left, _) = run(Step::Feed, Malfunction::FailureToFeed);
        assert_eq!(
            (action.chamber, action.bolt, left, action.jam),
            (Chamber::Empty, Bolt::Back, 2, [None; 2])
        );
        let (action, left, _) = run(Step::Feed, Malfunction::DoubleFeed);
        assert_eq!(
            (action.chamber, action.bolt, left, action.jam),
            (Chamber::Empty, Bolt::Back, 0, [Some(TRACER), Some(BALL)])
        );
        // Two at once with one round left is one round that stops.
        let mut action = loaded(FireMode::Semi);
        let mut one = vec![TRACER];
        let two = refuse(Step::Feed, Malfunction::DoubleFeed);
        action.press(Some(&mut one), RATE, &mut { two });
        assert_eq!(
            (action.stopped, one.len()),
            (Some(Malfunction::FailureToFeed), 1)
        );
        // A catch that fails: the bolt closes on an empty chamber.
        let mut action = loaded(FireMode::Semi);
        let mut empty: Vec<DefId> = Vec::new();
        let lock = refuse(Step::Lock, Malfunction::NoLockBack);
        action.press(Some(&mut empty), RATE, &mut { lock });
        assert_eq!(
            (action.chamber, action.bolt, action.stopped),
            (Chamber::Empty, Bolt::Forward, Some(Malfunction::NoLockBack))
        );
        // Stopped, nothing cooks off, and a bolt that is held stays.
        let (mut action, ..) = run(Step::Fire, Malfunction::Misfire);
        assert!(action.cook_off(None, &mut none).is_empty());
        let (mut action, ..) = run(Step::Feed, Malfunction::FailureToFeed);
        assert!(action.let_go(None, &mut none).is_empty());
        assert_eq!(action.bolt, Bolt::Back);
        // Asked for every step of a shot, in order.
        let mut asked = Vec::new();
        let mut magazine = vec![TRACER];
        loaded(FireMode::Semi).press(Some(&mut magazine), RATE, &mut |step, _| {
            asked.push(step);
            None
        });
        use Step::{Eject, Extract, Feed, Fire, Lock};
        assert_eq!(asked, [Fire, Extract, Eject, Feed]);
        loaded(FireMode::Semi).press(Some(&mut magazine), RATE, &mut |step, _| {
            asked.push(step);
            None
        });
        assert_eq!(asked[4..], [Fire, Extract, Eject, Lock]);
    }
}
