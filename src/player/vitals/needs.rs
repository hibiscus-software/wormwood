/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Hydration, energy and stamina.
//!
//! Hydration and energy run down slowly, faster under effort, and nothing
//! in this stage brings them back. Low, each weakens stamina; empty, each
//! eats at a zone of the body. Stamina is spent by sprinting and jumping
//! and comes back at a rate that depends on what the body is doing. Spent
//! to nothing, it must come part of the way back before the body sprints
//! or jumps again.

use bevy::prelude::*;
use serde::Deserialize;

use crate::character::health::{Health, HealthRules, Zone};

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hydration {
    pub most: f32,
    pub empties_in: f32,
    pub sprinting: f32,
    pub low: f32,
    pub low_recovery: f32,
    pub empty_drain: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Energy {
    pub most: f32,
    pub empties_in: f32,
    pub working: f32,
    pub heavy: f32,
    pub low: f32,
    pub low_pool: f32,
    pub empty_drain: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stamina {
    pub most: f32,
    pub sprint_empties_in: f32,
    pub jump: f32,
    pub refill_still: f32,
    pub refill_walking: f32,
    pub refill_low: f32,
    pub back_above: f32,
}

/// The three of them together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Needs<'a> {
    pub hydration: &'a Hydration,
    pub energy: &'a Energy,
    pub stamina: &'a Stamina,
}

/// What something taken has changed for a while (`effects`): the speed
/// stamina comes back at, the size of its pool and the weight limits.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Boosts {
    pub recovery: f32,
    /// Added to the stamina pool.
    pub pool: f32,
    /// Added to both weight limits, kg.
    pub limits: f32,
}

impl Default for Boosts {
    fn default() -> Self {
        Self {
            recovery: 1.0,
            pool: 0.0,
            limits: 0.0,
        }
    }
}

/// What the body is doing, for a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Doing {
    pub sprinting: bool,
    pub moving: bool,
    /// Crouched or prone.
    pub low: bool,
    /// Jumps made since the last step.
    pub jumps: u32,
    /// What is carried, kg.
    pub load: f32,
    /// What the load does to stamina: its recovery, the sprint's drain,
    /// and what plain walking drains each second.
    pub load_recovery: f32,
    pub load_sprint_drain: f32,
    pub load_walk_drain: f32,
}

impl Doing {
    /// Standing still with nothing on.
    #[cfg(test)]
    pub fn resting() -> Self {
        Self {
            load_recovery: 1.0,
            load_sprint_drain: 1.0,
            ..default()
        }
    }
}

/// The player's hydration, energy and stamina.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Vitals {
    pub hydration: f32,
    pub energy: f32,
    pub stamina: f32,
    /// Stamina ran out and has not come back far enough yet.
    pub spent: bool,
}

impl Vitals {
    pub fn full(needs: Needs) -> Self {
        Self {
            hydration: needs.hydration.most,
            energy: needs.energy.most,
            stamina: needs.stamina.most,
            spent: false,
        }
    }

    /// The most stamina there can be now.
    pub fn pool(&self, needs: Needs, boosts: &Boosts) -> f32 {
        let share = if self.energy < needs.energy.low {
            needs.energy.low_pool
        } else {
            1.0
        };
        (needs.stamina.most * share + boosts.pool).max(0.0)
    }

    /// One step of `seconds`.
    pub fn step(
        &mut self,
        needs: Needs,
        health_rules: &HealthRules,
        health: &mut Health,
        boosts: &Boosts,
        doing: Doing,
        seconds: f32,
    ) {
        let Needs {
            hydration,
            energy,
            stamina,
        } = needs;

        let thirst = if doing.sprinting {
            hydration.sprinting
        } else {
            1.0
        };
        self.hydration =
            (self.hydration - hydration.most / hydration.empties_in * thirst * seconds).max(0.0);
        let hunger = if doing.sprinting || doing.load > energy.heavy {
            energy.working
        } else {
            1.0
        };
        self.energy = (self.energy - energy.most / energy.empties_in * hunger * seconds).max(0.0);
        if self.hydration <= 0.0 {
            health.damage(health_rules, Zone::Thorax, hydration.empty_drain * seconds);
        }
        if self.energy <= 0.0 {
            health.damage(health_rules, Zone::Stomach, energy.empty_drain * seconds);
        }

        let pool = self.pool(needs, boosts);
        let mut change = -stamina.jump * doing.jumps as f32;
        if doing.sprinting {
            change -= stamina.most / stamina.sprint_empties_in * doing.load_sprint_drain * seconds;
        } else {
            let refill = if doing.low {
                stamina.refill_low
            } else if doing.moving {
                stamina.refill_walking
            } else {
                stamina.refill_still
            };
            let thirsty = if self.hydration < hydration.low {
                hydration.low_recovery
            } else {
                1.0
            };
            if doing.moving && doing.load_walk_drain > 0.0 {
                // Overloaded, walking spends it and gives none back.
                change -= doing.load_walk_drain * seconds;
            } else {
                change += stamina.most / refill
                    * thirsty
                    * boosts.recovery
                    * doing.load_recovery
                    * seconds;
            }
        }
        self.stamina = (self.stamina + change).clamp(0.0, pool);
        if self.stamina <= 0.0 {
            self.spent = true;
        } else if self.stamina > stamina.back_above.min(pool * 0.99) {
            self.spent = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::VitalsRules;
    use super::*;

    struct Body {
        rules: VitalsRules,
        health_rules: HealthRules,
        health: Health,
        vitals: Vitals,
    }

    impl Body {
        fn new() -> Self {
            let rules = VitalsRules::from_repository();
            let health_rules = HealthRules::from_repository();
            Self {
                health: Health::full(&health_rules),
                vitals: Vitals::full(rules.needs()),
                rules,
                health_rules,
            }
        }

        fn run(&mut self, doing: Doing, seconds: f32) {
            let steps = (seconds * 10.0).round() as u32;
            for _ in 0..steps {
                self.vitals.step(
                    self.rules.needs(),
                    &self.health_rules,
                    &mut self.health,
                    &Boosts::default(),
                    doing,
                    0.1,
                );
            }
        }
    }

    #[test]
    fn a_load_tires_the_sprint_and_the_walk() {
        use super::super::load::Burden;
        let mut body = Body::new();
        let under = |burden: Burden, sprinting: bool| Doing {
            sprinting,
            moving: true,
            load: burden.weight,
            load_recovery: burden.recovery,
            load_sprint_drain: burden.sprint_drain,
            load_walk_drain: burden.walk_drain,
            ..Doing::resting()
        };
        // At the soft limit a sprint lasts half as long.
        let load = body.rules.load;
        let heavy = Burden::of(&load, load.soft, 0.0);
        let half = body.rules.stamina.sprint_empties_in / load.sprint_drain;
        body.run(under(heavy, true), half - 1.0);
        assert!(body.vitals.stamina > 0.0);
        body.run(under(heavy, true), 1.5);
        assert_eq!(body.vitals.stamina, 0.0);
        // Past it, walking spends stamina.
        let mut body = Body::new();
        let over = Burden::of(&load, load.soft + 5.0, 0.0);
        body.run(under(over, false), 10.0);
        let spent = body.rules.stamina.most - body.vitals.stamina;
        assert!((spent - 10.0 * load.walk_drain).abs() < 0.1, "{spent}");
    }

    #[test]
    fn a_sprint_empties_stamina_in_25_seconds() {
        let mut body = Body::new();
        let sprint = Doing {
            sprinting: true,
            moving: true,
            ..Doing::resting()
        };
        body.run(sprint, 24.0);
        assert!(body.vitals.stamina > 0.0 && !body.vitals.spent);
        body.run(sprint, 1.5);
        assert!(body.vitals.stamina == 0.0 && body.vitals.spent);
    }

    #[test]
    fn spent_stamina_must_come_back_above_twenty() {
        let mut body = Body::new();
        body.vitals.stamina = 0.0;
        body.vitals.spent = true;
        // Standing still: 5 a second.
        body.run(Doing::resting(), 3.5);
        assert!(body.vitals.spent, "{}", body.vitals.stamina);
        body.run(Doing::resting(), 1.0);
        assert!(!body.vitals.spent);
        body.run(Doing::resting(), 16.0);
        assert!((body.vitals.stamina - 100.0).abs() < 1e-3, "full in 20 s");
    }

    #[test]
    fn stamina_comes_back_by_what_the_body_does() {
        let after = |doing: Doing| {
            let mut body = Body::new();
            body.vitals.stamina = 10.0;
            body.run(doing, 6.0);
            body.vitals.stamina
        };
        let still = after(Doing::resting());
        let walking = after(Doing {
            moving: true,
            ..Doing::resting()
        });
        let low = after(Doing {
            low: true,
            ..Doing::resting()
        });
        assert!((still - 40.0).abs() < 0.1, "{still}");
        assert!((walking - 30.0).abs() < 0.1, "{walking}");
        assert!((low - 50.0).abs() < 0.1, "{low}");
    }

    #[test]
    fn a_jump_costs_twelve() {
        let mut body = Body::new();
        body.vitals.step(
            body.rules.needs(),
            &body.health_rules,
            &mut body.health,
            &Boosts::default(),
            Doing {
                jumps: 1,
                sprinting: true,
                ..Doing::resting()
            },
            0.0,
        );
        assert!((body.vitals.stamina - 88.0).abs() < 1e-4);
    }

    #[test]
    fn thirst_and_hunger_wear_the_body_down() {
        let mut body = Body::new();
        // 150 minutes at rest empties hydration; energy is at 3/8 left.
        body.vitals.hydration = 0.05;
        body.vitals.energy = 0.05;
        body.run(Doing::resting(), 100.0);
        assert_eq!(body.vitals.hydration, 0.0);
        assert_eq!(body.vitals.energy, 0.0);
        assert!(body.health.zone(Zone::Thorax).health < 85.0);
        assert!(body.health.zone(Zone::Stomach).health < 70.0);
        // Thirsty: stamina comes back at half speed; hungry: the pool is
        // three quarters.
        let pool = body.vitals.pool(body.rules.needs(), &Boosts::default());
        assert_eq!(pool, 75.0);
        body.vitals.stamina = 10.0;
        body.run(Doing::resting(), 6.0);
        assert!((body.vitals.stamina - 25.0).abs() < 0.1);
    }

    #[test]
    fn the_needs_run_down_at_their_rates() {
        let mut body = Body::new();
        body.run(Doing::resting(), 900.0);
        assert!((body.vitals.hydration - 90.0).abs() < 0.05);
        assert!((body.vitals.energy - 93.75).abs() < 0.05);
        let mut body = Body::new();
        body.vitals.stamina = 0.0;
        let hauling = Doing {
            load: 25.0,
            ..Doing::resting()
        };
        body.run(hauling, 960.0);
        assert!(
            (body.vitals.energy - 90.0).abs() < 0.05,
            "1.5 times as fast"
        );
    }
}
