/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Health: seven zones of the body, each with its own points, and what
//! is wrong with each (a light or heavy bleed, a fracture).
//!
//! A zone at zero is destroyed. A destroyed head or thorax kills. Damage
//! to a limb or a stomach that is already destroyed goes to the other
//! zones instead, a share of it. Nothing heals by itself. A zone that is
//! broken or nearly spent hurts; pain is felt unless the body is numbed.
//!
//! The numbers are the `health` part of `assets/data/vitals.ron`. Whoever
//! owns a body gives it a [`Health`]; bleeding runs here.

use bevy::prelude::*;
use serde::Deserialize;

use crate::{app::AppState, core::tiered_textures::on_disk};

/// The data file, under `assets/`.
pub const VITALS_FILE: &str = "data/vitals.ron";

/// A zone of the body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Zone {
    Head,
    Thorax,
    Stomach,
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
}

impl Zone {
    pub const ALL: [Self; 7] = [
        Self::Head,
        Self::Thorax,
        Self::Stomach,
        Self::LeftArm,
        Self::RightArm,
        Self::LeftLeg,
        Self::RightLeg,
    ];

    #[expect(dead_code, reason = "item use and the vitals panel come next")]
    pub fn label(self) -> &'static str {
        match self {
            Self::Head => "Head",
            Self::Thorax => "Thorax",
            Self::Stomach => "Stomach",
            Self::LeftArm => "Left arm",
            Self::RightArm => "Right arm",
            Self::LeftLeg => "Left leg",
            Self::RightLeg => "Right leg",
        }
    }

    /// A zone the body does not live without.
    pub fn vital(self) -> bool {
        matches!(self, Self::Head | Self::Thorax)
    }

    pub fn leg(self) -> bool {
        matches!(self, Self::LeftLeg | Self::RightLeg)
    }

    fn index(self) -> usize {
        self as usize
    }
}

/// The most each zone holds.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZoneSizes {
    pub head: f32,
    pub thorax: f32,
    pub stomach: f32,
    pub arm: f32,
    pub leg: f32,
}

/// The numbers of health (`vitals.ron`, `health`).
#[derive(Resource, Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HealthRules {
    pub zones: ZoneSizes,
    pub light_bleed: f32,
    pub heavy_bleed: f32,
    pub spread: f32,
    pub pain_below: f32,
    pub fracture_walk: f32,
}

/// The part of the file this module reads; the rest is others'.
#[derive(Deserialize)]
struct File {
    health: HealthRules,
}

impl HealthRules {
    pub fn load() -> Self {
        let path = on_disk(VITALS_FILE);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        Self::parse(&text, &path.display().to_string())
    }

    fn parse(text: &str, from: &str) -> Self {
        let file: File = ron::from_str(text).unwrap_or_else(|error| panic!("{from}: {error}"));
        let rules = file.health;
        let sizes = Zone::ALL.map(|zone| rules.most(zone));
        assert!(
            sizes.iter().all(|size| *size > 0.0),
            "{VITALS_FILE}: every zone must hold something"
        );
        rules
    }

    /// The data file as it is in the repository, for tests.
    #[cfg(test)]
    pub fn from_repository() -> Self {
        Self::parse(include_str!("../../../assets/data/vitals.ron"), VITALS_FILE)
    }

    /// The most a zone holds.
    pub fn most(&self, zone: Zone) -> f32 {
        match zone {
            Zone::Head => self.zones.head,
            Zone::Thorax => self.zones.thorax,
            Zone::Stomach => self.zones.stomach,
            Zone::LeftArm | Zone::RightArm => self.zones.arm,
            Zone::LeftLeg | Zone::RightLeg => self.zones.leg,
        }
    }

    /// The most the whole body holds.
    pub fn most_in_all(&self) -> f32 {
        Zone::ALL.into_iter().map(|zone| self.most(zone)).sum()
    }
}

/// A zone as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ZoneState {
    pub health: f32,
    pub light_bleed: bool,
    pub heavy_bleed: bool,
    pub fracture: bool,
}

/// Something wrong with a zone.
#[expect(dead_code, reason = "item use and the vitals panel come next")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Condition {
    LightBleed,
    HeavyBleed,
    Fracture,
}

/// A body's health.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct Health {
    zones: [ZoneState; 7],
    /// Pain is not felt (a painkiller is at work).
    pub numbed: bool,
}

impl Health {
    /// Whole and well.
    pub fn full(rules: &HealthRules) -> Self {
        Self {
            zones: Zone::ALL.map(|zone| ZoneState {
                health: rules.most(zone),
                ..default()
            }),
            numbed: false,
        }
    }

    pub fn zone(&self, zone: Zone) -> &ZoneState {
        &self.zones[zone.index()]
    }

    pub fn total(&self) -> f32 {
        self.zones.iter().map(|zone| zone.health).sum()
    }

    pub fn destroyed(&self, zone: Zone) -> bool {
        self.zone(zone).health <= 0.0
    }

    pub fn dead(&self) -> bool {
        Zone::ALL
            .into_iter()
            .any(|zone| zone.vital() && self.destroyed(zone))
    }

    #[expect(dead_code, reason = "item use and the vitals panel come next")]
    pub fn has(&self, zone: Zone, condition: Condition) -> bool {
        let state = self.zone(zone);
        match condition {
            Condition::LightBleed => state.light_bleed,
            Condition::HeavyBleed => state.heavy_bleed,
            Condition::Fracture => state.fracture,
        }
    }

    /// Gives a zone a condition or takes it away.
    pub fn set(&mut self, zone: Zone, condition: Condition, on: bool) {
        let state = &mut self.zones[zone.index()];
        match condition {
            Condition::LightBleed => state.light_bleed = on,
            Condition::HeavyBleed => state.heavy_bleed = on,
            Condition::Fracture => state.fracture = on,
        }
    }

    /// Takes health from a zone. What a destroyed limb or stomach cannot
    /// take goes to the zones that are left, a share of it, in equal
    /// parts.
    pub fn damage(&mut self, rules: &HealthRules, zone: Zone, amount: f32) {
        if amount.is_nan() || amount <= 0.0 {
            return;
        }
        if !self.destroyed(zone) {
            let state = &mut self.zones[zone.index()];
            state.health = (state.health - amount).max(0.0);
            return;
        }
        if zone.vital() {
            return;
        }
        let left: Vec<Zone> = Zone::ALL
            .into_iter()
            .filter(|other| !self.destroyed(*other))
            .collect();
        let each = amount * rules.spread / left.len().max(1) as f32;
        for other in left {
            let state = &mut self.zones[other.index()];
            state.health = (state.health - each).max(0.0);
        }
    }

    /// Gives health back to a zone that is not destroyed, as far as it
    /// goes. Returns how much it took.
    #[expect(dead_code, reason = "item use and the vitals panel come next")]
    pub fn heal(&mut self, rules: &HealthRules, zone: Zone, amount: f32) -> f32 {
        if self.destroyed(zone) || amount.is_nan() || amount <= 0.0 {
            return 0.0;
        }
        let state = &mut self.zones[zone.index()];
        let taken = amount.min(rules.most(zone) - state.health).max(0.0);
        state.health += taken;
        taken
    }

    /// Whether anything hurts: a fracture, or a zone that is nearly
    /// spent.
    pub fn hurts(&self, rules: &HealthRules) -> bool {
        Zone::ALL.into_iter().any(|zone| {
            let state = self.zone(zone);
            state.fracture || state.health < rules.pain_below * rules.most(zone)
        })
    }

    /// Whether pain is felt.
    pub fn in_pain(&self, rules: &HealthRules) -> bool {
        self.hurts(rules) && !self.numbed
    }

    pub fn leg_broken(&self) -> bool {
        Zone::ALL
            .into_iter()
            .any(|zone| zone.leg() && self.zone(zone).fracture)
    }

    /// One step of bleeding.
    pub fn bleed(&mut self, rules: &HealthRules, seconds: f32) {
        for zone in Zone::ALL {
            let state = self.zone(zone);
            let rate = if state.light_bleed {
                rules.light_bleed
            } else {
                0.0
            } + if state.heavy_bleed {
                rules.heavy_bleed
            } else {
                0.0
            };
            self.damage(rules, zone, rate * seconds);
        }
    }
}

pub(super) fn build(app: &mut App) {
    app.insert_resource(HealthRules::load())
        .add_systems(Update, bleed.run_if(in_state(AppState::InGame)));
}

fn bleed(time: Res<Time>, rules: Res<HealthRules>, mut bodies: Query<&mut Health>) {
    for mut health in &mut bodies {
        let bleeding = Zone::ALL
            .into_iter()
            .any(|zone| health.zone(zone).light_bleed || health.zone(zone).heavy_bleed);
        if bleeding {
            health.bleed(&rules, time.delta_secs());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zones_hold_440() {
        let rules = HealthRules::from_repository();
        assert_eq!(rules.most_in_all(), 440.0);
        assert_eq!(Health::full(&rules).total(), 440.0);
    }

    #[test]
    fn a_destroyed_limb_passes_damage_on() {
        let rules = HealthRules::from_repository();
        let mut health = Health::full(&rules);
        health.damage(&rules, Zone::LeftLeg, 500.0);
        assert!(health.destroyed(Zone::LeftLeg) && !health.dead());
        let before = health.total();
        health.damage(&rules, Zone::LeftLeg, 60.0);
        // 0.7 of it, over the six zones left.
        assert!((before - health.total() - 42.0).abs() < 1e-3);
        assert!((health.zone(Zone::Head).health - 28.0).abs() < 1e-3);
    }

    #[test]
    fn a_destroyed_head_or_thorax_kills() {
        let rules = HealthRules::from_repository();
        for zone in [Zone::Head, Zone::Thorax] {
            let mut health = Health::full(&rules);
            health.damage(&rules, zone, 1000.0);
            assert!(health.dead());
        }
        let mut health = Health::full(&rules);
        health.damage(&rules, Zone::Stomach, 1000.0);
        assert!(!health.dead());
    }

    #[test]
    fn a_bleed_drains_its_zone_until_stopped() {
        let rules = HealthRules::from_repository();
        let mut health = Health::full(&rules);
        health.set(Zone::LeftArm, Condition::HeavyBleed, true);
        health.bleed(&rules, 10.0);
        assert!((health.zone(Zone::LeftArm).health - 54.0).abs() < 1e-3);
        health.set(Zone::LeftArm, Condition::HeavyBleed, false);
        health.bleed(&rules, 10.0);
        assert!((health.zone(Zone::LeftArm).health - 54.0).abs() < 1e-3);
    }

    #[test]
    fn pain_comes_from_a_fracture_or_a_spent_zone() {
        let rules = HealthRules::from_repository();
        let mut health = Health::full(&rules);
        assert!(!health.in_pain(&rules));
        health.damage(&rules, Zone::RightArm, 50.0);
        assert!(health.in_pain(&rules), "10 of 60 is under a fifth");
        health.numbed = true;
        assert!(!health.in_pain(&rules));
        let mut health = Health::full(&rules);
        health.set(Zone::LeftLeg, Condition::Fracture, true);
        assert!(health.in_pain(&rules) && health.leg_broken());
        assert_eq!(health.heal(&rules, Zone::LeftLeg, 10.0), 0.0, "it is full");
    }
}
