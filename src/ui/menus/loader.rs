/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The loading gate: what a load waits for, what it says while it waits
//! and when it lets go (`docs/ui/menus/WORMWOOD_MENUS.md`, "Loading").
//! Knows nothing of the renderer or of what is loaded.
//!
//! One [`Loader`] lasts the whole run. Whoever starts a load keeps the
//! [`Ticket`] it was given; only the main thread gathers what is ready
//! and calls [`Loader::update`], once a frame.

/// What is being loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    /// The start of the program: what the first screen needs.
    Boot,
    /// A saved world.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "nothing is saved yet: every launch is a new game")
    )]
    Continue,
    /// A new world.
    NewGame,
}

/// What is ready. A flag is set only when the thing can be used by what
/// the load leads to. For a new game, `world_data` means the world has
/// been generated.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ready {
    pub menu_assets: bool,
    pub save_index: bool,
    pub world_data: bool,
    pub terrain_and_collision: bool,
    pub required_objects: bool,
    pub player_and_camera: bool,
    pub first_world_frame: bool,
}

impl Ready {
    /// What the load still waits for: the first check, in order, that has
    /// not passed.
    fn pending(self, request: Request) -> Option<&'static str> {
        if request == Request::Boot {
            return if self.menu_assets && self.save_index {
                None
            } else {
                Some("STARTING WORMWOOD")
            };
        }
        [
            (self.world_data, "READING WORLD DATA"),
            (self.terrain_and_collision, "LOADING TERRAIN"),
            (self.required_objects, "LOADING OBJECTS"),
            (self.player_and_camera, "PREPARING PLAYER"),
            (self.first_world_frame, "PREPARING WORLD"),
        ]
        .into_iter()
        .find_map(|(ready, label)| (!ready).then_some(label))
    }
}

/// How much of the counted work is done. The two numbers must describe
/// one unchanging set of work for the whole request; pass `None` until
/// the total is known. A total of zero is no count.
#[derive(Debug, Clone, Copy)]
pub struct Count {
    pub done: u64,
    pub total: u64,
}

/// Names one load. A later load's ticket retires every earlier one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket(u64);

/// What [`Loader::update`] asks of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Not this ticket's load, or it is over: leave the screen alone.
    Ignore,
    /// Show the stage, and the percentage if there is one.
    Draw {
        stage: &'static str,
        percent: Option<u8>,
    },
    /// Everything is ready: show 100% and hand over, once.
    Complete(Request),
    /// Something required failed: keep the screen up and offer a way out.
    Failed(Request),
}

/// The gate itself.
#[derive(Debug, Default)]
pub struct Loader {
    serial: u64,
    active: Option<(Ticket, Request)>,
    high_water: u8,
}

impl Loader {
    /// Starts a load. The load before it, if any, is retired.
    #[must_use]
    pub fn begin(&mut self, request: Request) -> Ticket {
        self.serial = self.serial.checked_add(1).expect("load ID exhaustion");
        let ticket = Ticket(self.serial);
        self.active = Some((ticket, request));
        self.high_water = 0;
        ticket
    }

    /// Gives a load up. The caller cancels its jobs and removes what they
    /// made.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "a load cannot be backed out of until there is a main menu to go back to"
        )
    )]
    pub fn cancel(&mut self, ticket: Ticket) -> bool {
        if self.active.is_some_and(|(current, _)| current == ticket) {
            self.active = None;
            true
        } else {
            false
        }
    }

    /// Call once a frame with what is ready now. A failure wins even over
    /// the last check passing in the same frame. The percentage never
    /// goes back, and never reaches 100 before every check has passed.
    #[must_use]
    pub fn update(
        &mut self,
        ticket: Ticket,
        ready: Ready,
        count: Option<Count>,
        failed: bool,
    ) -> Event {
        let Some((current, request)) = self.active else {
            return Event::Ignore;
        };
        if ticket != current {
            return Event::Ignore;
        }
        if failed {
            self.active = None;
            return Event::Failed(request);
        }
        let Some(stage) = ready.pending(request) else {
            self.active = None;
            return Event::Complete(request);
        };
        let percent = count
            .filter(|c| c.total != 0 && request != Request::Boot)
            .map(|c| {
                let pct = (100 * c.done as u128 / c.total as u128).min(99) as u8;
                self.high_water = self.high_water.max(pct);
                self.high_water
            });
        Event::Draw { stage, percent }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORLD: Ready = Ready {
        menu_assets: false,
        save_index: false,
        world_data: true,
        terrain_and_collision: true,
        required_objects: true,
        player_and_camera: true,
        first_world_frame: true,
    };

    #[test]
    fn boot_waits_for_menu_and_save_index_only() {
        let mut loader = Loader::default();
        let t = loader.begin(Request::Boot);
        let mut ready = Ready {
            menu_assets: true,
            ..Ready::default()
        };
        assert!(matches!(
            loader.update(t, ready, None, false),
            Event::Draw { percent: None, .. }
        ));
        ready.save_index = true;
        assert_eq!(
            loader.update(t, ready, None, false),
            Event::Complete(Request::Boot)
        );
        assert_eq!(loader.update(t, ready, None, false), Event::Ignore);
    }

    #[test]
    fn job_count_cannot_release_world() {
        let mut loader = Loader::default();
        for r in [Request::Continue, Request::NewGame] {
            let t = loader.begin(r);
            for flag in 0..5 {
                let mut state = WORLD;
                match flag {
                    0 => state.world_data = false,
                    1 => state.terrain_and_collision = false,
                    2 => state.required_objects = false,
                    3 => state.player_and_camera = false,
                    _ => state.first_world_frame = false,
                }
                let count = Some(Count {
                    done: u64::MAX,
                    total: u64::MAX,
                });
                assert!(matches!(
                    loader.update(t, state, count, false),
                    Event::Draw {
                        percent: Some(99),
                        ..
                    }
                ));
            }
            assert_eq!(loader.update(t, WORLD, None, false), Event::Complete(r));
            assert_eq!(loader.update(t, WORLD, None, false), Event::Ignore);
        }
    }

    #[test]
    fn count_is_optional_and_never_moves_backwards() {
        let mut l = Loader::default();
        let t = l.begin(Request::Continue);
        let r = Ready {
            terrain_and_collision: false,
            ..WORLD
        };
        for (done, total, percent) in [
            (0, 0, None),
            (63, 100, Some(63)),
            (1, 2, Some(63)),
            (5, 4, Some(99)),
        ] {
            assert_eq!(
                l.update(t, r, Some(Count { done, total }), false),
                Event::Draw {
                    stage: "LOADING TERRAIN",
                    percent
                }
            );
        }
    }

    #[test]
    fn failed_or_cancelled_attempts_cannot_complete_a_retry() {
        let mut l = Loader::default();
        let first = l.begin(Request::NewGame);
        assert_eq!(
            l.update(first, WORLD, None, true),
            Event::Failed(Request::NewGame)
        );
        assert_eq!(l.update(first, WORLD, None, false), Event::Ignore);
        let retry = l.begin(Request::NewGame);
        assert_eq!(l.update(first, WORLD, None, false), Event::Ignore);
        assert!(!l.cancel(first));
        assert!(l.cancel(retry));
        assert_eq!(l.update(retry, WORLD, None, false), Event::Ignore);
        let next = l.begin(Request::Continue);
        assert_eq!(l.update(retry, WORLD, None, true), Event::Ignore);
        assert_eq!(
            l.update(next, WORLD, None, false),
            Event::Complete(Request::Continue)
        );
    }

    #[test]
    fn later_request_resets_progress() {
        let mut l = Loader::default();
        let first = l.begin(Request::Continue);
        let _ = l.update(
            first,
            Ready::default(),
            Some(Count { done: 8, total: 10 }),
            false,
        );
        let next = l.begin(Request::NewGame);
        assert_eq!(l.update(first, WORLD, None, false), Event::Ignore);
        assert!(matches!(
            l.update(
                next,
                Ready::default(),
                Some(Count { done: 0, total: 4 }),
                false
            ),
            Event::Draw {
                percent: Some(0),
                ..
            }
        ));
    }

    /// The labels are the guide's, in its order.
    #[test]
    fn the_next_unresolved_check_names_the_stage() {
        let mut l = Loader::default();
        let t = l.begin(Request::NewGame);
        let mut ready = Ready::default();
        let mut stages = Vec::new();
        loop {
            match l.update(t, ready, None, false) {
                Event::Draw { stage, .. } => stages.push(stage),
                Event::Complete(_) => break,
                other => panic!("unexpected {other:?}"),
            }
            match stages.len() {
                1 => ready.world_data = true,
                2 => ready.terrain_and_collision = true,
                3 => ready.required_objects = true,
                4 => ready.player_and_camera = true,
                _ => ready.first_world_frame = true,
            }
        }
        assert_eq!(
            stages,
            [
                "READING WORLD DATA",
                "LOADING TERRAIN",
                "LOADING OBJECTS",
                "PREPARING PLAYER",
                "PREPARING WORLD",
            ]
        );
    }
}
