/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What Discord is told: two short lines made from what the game knows
//! about itself. Nothing about the person or the machine goes in.

/// The two lines under the game's name. Discord wants each between 2 and
/// 128 characters; a line that would be shorter is left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    pub details: String,
    pub state: Option<String>,
}

/// What the lines are made from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moment<'a> {
    /// Behind a loading screen.
    Loading,
    /// In the world.
    Playing {
        /// The world's clock, as the HUD shows it (`14:30`).
        clock: &'a str,
        /// The weather, as the HUD names it (`OVERCAST`).
        weather: &'a str,
        /// Health over the most it can be; none if there is no player.
        health: Option<(f32, f32)>,
        /// What the player carries, kilograms.
        carried_kg: Option<f32>,
        paused: bool,
    },
}

impl Status {
    pub fn of(moment: Moment) -> Self {
        match moment {
            Moment::Loading => Self {
                details: "Loading".to_owned(),
                state: None,
            },
            Moment::Playing {
                clock,
                weather,
                health,
                carried_kg,
                paused,
            } => {
                let state = if paused {
                    Some("Paused".to_owned())
                } else {
                    let parts: Vec<String> = [
                        health.map(|(now, most)| format!("Health {}%", percent(now, most))),
                        carried_kg.map(|kg| format!("Carrying {kg:.1} kg")),
                    ]
                    .into_iter()
                    .flatten()
                    .collect();
                    (!parts.is_empty()).then(|| parts.join(" \u{b7} "))
                };
                Self {
                    details: format!("{clock} \u{b7} {}", sentence_case(weather)),
                    state,
                }
            }
        }
    }
}

/// A share as a whole percentage: never 0 while anything is left, never
/// 100 while anything is missing.
fn percent(now: f32, most: f32) -> u32 {
    if most <= 0.0 || now <= 0.0 {
        return 0;
    }
    let share = (now / most).min(1.0) * 100.0;
    if now < most {
        (share.round() as u32).clamp(1, 99)
    } else {
        100
    }
}

/// `OVERCAST` as `Overcast`.
fn sentence_case(word: &str) -> String {
    let mut letters = word.chars();
    letters.next().map_or(String::new(), |first| {
        first
            .to_uppercase()
            .chain(letters.flat_map(char::to_lowercase))
            .collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn playing<'a>() -> Moment<'a> {
        Moment::Playing {
            clock: "14:30",
            weather: "OVERCAST",
            health: Some((404.8, 440.0)),
            carried_kg: Some(12.44),
            paused: false,
        }
    }

    #[test]
    fn loading_is_one_line() {
        assert_eq!(
            Status::of(Moment::Loading),
            Status {
                details: "Loading".into(),
                state: None,
            }
        );
    }

    #[test]
    fn play_shows_the_world_and_the_player() {
        assert_eq!(
            Status::of(playing()),
            Status {
                details: "14:30 \u{b7} Overcast".into(),
                state: Some("Health 92% \u{b7} Carrying 12.4 kg".into()),
            }
        );
    }

    #[test]
    fn paused_says_so_and_keeps_the_world() {
        let Moment::Playing {
            clock,
            weather,
            health,
            carried_kg,
            ..
        } = playing()
        else {
            unreachable!()
        };
        let status = Status::of(Moment::Playing {
            clock,
            weather,
            health,
            carried_kg,
            paused: true,
        });
        assert_eq!(status.details, "14:30 \u{b7} Overcast");
        assert_eq!(status.state.as_deref(), Some("Paused"));
    }

    #[test]
    fn without_a_player_there_is_no_second_line() {
        let status = Status::of(Moment::Playing {
            clock: "06:05",
            weather: "FOG",
            health: None,
            carried_kg: None,
            paused: false,
        });
        assert_eq!(status.details, "06:05 \u{b7} Fog");
        assert_eq!(status.state, None);
    }

    #[test]
    fn health_is_never_rounded_to_dead_or_whole() {
        assert_eq!(percent(440.0, 440.0), 100);
        assert_eq!(percent(439.9, 440.0), 99);
        assert_eq!(percent(0.4, 440.0), 1);
        assert_eq!(percent(0.0, 440.0), 0);
        assert_eq!(percent(10.0, 0.0), 0);
        assert_eq!(percent(220.0, 440.0), 50);
    }

    /// Discord refuses lines outside 2 to 128 characters.
    #[test]
    fn lines_are_of_a_length_discord_takes() {
        for status in [Status::of(Moment::Loading), Status::of(playing())] {
            for line in std::iter::once(&status.details).chain(status.state.as_ref()) {
                assert!((2..=128).contains(&line.chars().count()), "{line:?}");
            }
        }
    }
}
