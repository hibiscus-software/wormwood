/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the data says of ammunition (handoff W4): a round of some load,
//! the carton it comes in and the magazine it goes into. A round is an
//! item that stacks; a carton and a magazine hold rounds without being
//! grids.

use serde::Deserialize;

use super::Models;

/// What a cartridge case is made of: which spent case is thrown out.
#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Case {
    #[default]
    Brass,
    Nickel,
}

/// A bullet that burns on its way.
#[derive(Deserialize, Clone, Copy, PartialEq, Debug)]
pub struct Tracer {
    /// Linear red, green and blue of the streak.
    pub colour: (f32, f32, f32),
    /// Metres from the muzzle at which it lights and at which it has
    /// burnt out.
    pub from_m: f32,
    pub to_m: f32,
}

/// Nodes of a scene that stand for so many rounds each and go as the
/// rounds do: `<prefix><number>`, numbered from one with `digits`
/// digits, the highest number first.
#[derive(Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct Hides {
    pub prefix: String,
    pub digits: u8,
    /// Rounds a node stands for.
    pub each: u16,
    /// How many such nodes the scene has.
    pub nodes: u16,
}

impl Hides {
    /// The nodes that are hidden with `count` rounds left.
    pub fn hidden(&self, count: u16) -> impl Iterator<Item = String> + '_ {
        let shown = count.div_ceil(self.each.max(1)).min(self.nodes);
        (shown + 1..=self.nodes).map(|at| {
            format!(
                "{}{at:0width$}",
                self.prefix,
                width = usize::from(self.digits)
            )
        })
    }
}

/// The nodes of a scene that are hidden with `count` rounds in it.
pub fn hidden(hides: &[Hides], count: u16) -> Vec<String> {
    hides.iter().flat_map(|rule| rule.hidden(count)).collect()
}

/// The count a picture is drawn for: pictures are made a step of the
/// first rule at a time (a clip, a tray), not for every round.
pub fn pictured(hides: &[Hides], count: u16) -> u16 {
    match hides.first() {
        Some(rule) => {
            let each = rule.each.max(1);
            (count.div_ceil(each) * each).min(rule.each * rule.nodes)
        }
        None => count,
    }
}

/// A cartridge of one load. Its item's `weight_kg` is one round's and its
/// `models` the single round.
#[derive(Deserialize, Clone, Debug)]
pub struct AmmoDef {
    pub calibre: String,
    /// What the load is called: "M855".
    pub load: String,
    /// The most that lie in one cell.
    pub stack: u16,
    /// What more than one looks like: a heap of ten.
    pub pile: Models,
    /// The rounds of the heap, which go as the stack gets small.
    #[serde(default)]
    pub pile_hides: Vec<Hides>,
    /// The bullet's mass, grams.
    pub mass_g: f32,
    /// Speed at the muzzle of a 508 mm barrel, metres a second.
    pub velocity_ms: f32,
    /// Ballistic coefficient against the G7 standard bullet, lb/in².
    pub bc_g7: f32,
    pub damage: f32,
    pub penetration: f32,
    /// The chance that it breaks up in flesh, 0 to 1.
    #[serde(default)]
    #[expect(dead_code, reason = "read by the ballistics (handoff W4, step 5)")]
    pub fragment_chance: f32,
    /// What the load adds to the barrel's spread, minutes of angle.
    #[serde(default)]
    #[expect(dead_code, reason = "read by the ballistics (handoff W4, step 5)")]
    pub accuracy_moa: f32,
    #[serde(default)]
    pub tracer: Option<Tracer>,
    #[serde(default)]
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "read when a case is thrown out (step 5)")
    )]
    pub case: Case,
}

/// A carton of rounds of one load.
#[derive(Deserialize, Clone, Debug)]
pub struct CartonDef {
    /// The item id of the round it holds.
    pub round: String,
    pub holds: u16,
    /// What it looks like once opened.
    pub open: Models,
    /// What goes from the open carton as it empties.
    #[serde(default)]
    pub hides: Vec<Hides>,
    /// Its rounds are on clips of this many, which load faster.
    #[serde(default)]
    pub clip: Option<u16>,
}

/// What a magazine takes.
#[derive(Deserialize, Clone, PartialEq, Eq, Debug)]
pub struct MagazineDef {
    pub calibre: String,
    pub capacity: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(prefix: &str, digits: u8, each: u16, nodes: u16) -> Hides {
        Hides {
            prefix: prefix.to_owned(),
            digits,
            each,
            nodes,
        }
    }

    /// The highest numbers go first, a node stays while one round of
    /// its share is left, and a picture is made a step at a time.
    #[test]
    fn nodes_go_from_the_highest_down() {
        let pile = [rule("round_", 2, 1, 10)];
        assert!(hidden(&pile, 10).is_empty() && hidden(&pile, 60).is_empty());
        assert_eq!(hidden(&pile, 8), ["round_09", "round_10"]);
        let clips = [rule("clip_", 2, 10, 3)];
        assert_eq!(hidden(&clips, 30), Vec::<String>::new());
        assert_eq!(hidden(&clips, 20), ["clip_03"]);
        assert_eq!(hidden(&clips, 11), ["clip_03"]);
        assert_eq!(hidden(&clips, 0), ["clip_01", "clip_02", "clip_03"]);
        let trays = [rule("tray_", 2, 50, 2), rule("round_", 3, 1, 100)];
        let gone = hidden(&trays, 50);
        assert_eq!(gone[0], "tray_02");
        assert_eq!((gone[1].as_str(), gone.len()), ("round_051", 51));
        assert_eq!(pictured(&trays, 37), 50);
        assert_eq!(pictured(&trays, 51), 100);
        assert_eq!(pictured(&clips, 0), 0);
        assert_eq!(pictured(&pile, 60), 10);
        assert_eq!(pictured(&[], 7), 7);
    }
}
