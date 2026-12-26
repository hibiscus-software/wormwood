/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! `assets/data/weapon_audio.ron`: which sound each thing a weapon does
//! plays, and the numbers of the mix. Keyed by the weapon's and the
//! part's item id; a weapon without an entry is silent.

use std::collections::HashMap;

use bevy::prelude::*;
use serde::Deserialize;

use crate::{
    audio::engine::{Sound, Variation},
    physics::Material,
};

/// One use of a sound.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Use {
    pub sound: String,
    /// Added to the sound's own playback gain for this use.
    #[serde(default)]
    pub gain_db: f32,
}

/// A sound as the list asked for it: where its files are, and the takes
/// and the seconds that stand for them where they are not built.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Listed {
    pub folder: String,
    pub takes: usize,
    pub seconds: f32,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CrackTuning {
    pub close_m: f32,
    pub reference_m: f32,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ImpactTuning {
    pub reference_m: f32,
    pub reach_m: f32,
    pub most: usize,
    pub energy_j: (f32, f32),
    pub gain_db: (f32, f32),
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CaseTuning {
    pub reference_m: f32,
    pub reach_m: f32,
    pub most: usize,
    pub fall_s: f32,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HandTuning {
    pub reference_m: f32,
    pub reach_m: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StoppageTuning {
    pub after_s: f32,
    pub again_db: f32,
    pub unfit_db: f32,
    /// The kinds (`action::Malfunction`, by name) whose trigger still
    /// clicks.
    pub clicks_again: Vec<String>,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HotTuning {
    pub start_c: f32,
    pub stop_c: f32,
    pub full_c: f32,
    pub quiet_s: f32,
    pub gap_s: (f32, f32),
    pub gain_db: (f32, f32),
    pub most: usize,
    pub reference_m: f32,
    pub reach_m: f32,
    pub ahead_m: f32,
}

/// The numbers of the mix; each is explained in the data file.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MixTuning {
    pub close_m: f32,
    pub mid_m: f32,
    pub far_layer_m: f32,
    pub far_m: f32,
    pub suppressed_far_m: f32,
    pub reference_m: f32,
    pub sound_ms: f32,
    pub own_m: f32,
    pub max_voices: usize,
    pub trunks_m: f32,
    pub trunks: (f32, f32),
    pub tail_takeover_s: f32,
    pub overlay_after: u32,
    pub overlay_hold_s: f32,
    pub overlay_fade_s: (f32, f32),
    pub run_gap_s: f32,
    pub variation: Variation,
    pub hand_variation: Variation,
    pub in_cab_hz: f32,
    pub crack: CrackTuning,
    pub impact: ImpactTuning,
    pub cases: CaseTuning,
    pub hand: HandTuning,
    pub charge_gap_s: f32,
    pub rattle_above_ms: f32,
    pub stoppage: StoppageTuning,
    pub hot: HotTuning,
}

/// The layers of an open shot.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ShotSounds {
    pub close: Use,
    pub action: Use,
    pub open_tail: Use,
    pub wooded_tail: Use,
    pub mid: Use,
    pub far: Use,
    pub overlay: Use,
}

/// The layers of a suppressed one.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SuppressedSounds {
    pub close: Use,
    pub first: Use,
    pub action: Use,
    pub tail: Use,
    pub far: Use,
}

/// What a one-shot of a weapon is played for. Where a message asks for
/// it, it has the message's name.
#[derive(Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    DryFire,
    FireModeChanged,
    /// `Ask::PullBack` and `Ask::LetGo`, as the action receives them.
    PullBack,
    LetGo,
    BoltLockedBack,
    BoltReleased,
    /// Handoff W4b: nothing sends these yet.
    MagazineOut,
    MagazineIn,
    MagazineDropped,
    PouchStowed,
    PouchDrawn,
    /// `WeaponPartMoved`, by the weapon's `moved` list.
    StockFolded,
    StockUnfolded,
    StockLength,
    /// `WeaponRaised` and `WeaponSlung`, by the slot.
    Raised,
    Lowered,
    ToBack,
    FromBack,
    AimStarted,
    AimEnded,
    /// A step at a run with the weapon in the hands.
    Rattle,
    /// `WeaponStopped` for the kinds that stop the bolt short.
    Stoppage,
    /// A hot barrel cooling.
    HotMetal,
}

impl Cue {
    /// The messages handoff W4b is to send, by name, and the cue each
    /// one plays: wired here, silent until something sends them.
    pub const WAITING: [(&'static str, Cue); 5] = [
        ("MagazineOut", Cue::MagazineOut),
        ("MagazineIn", Cue::MagazineIn),
        ("MagazineDropped", Cue::MagazineDropped),
        ("PouchStowed", Cue::PouchStowed),
        ("PouchDrawn", Cue::PouchDrawn),
    ];
}

/// A `WeaponPartMoved` that has a sound.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Moved {
    pub what: String,
    /// Where it went; any place with none.
    #[serde(default)]
    pub to: Option<String>,
    pub cue: Cue,
}

/// One weapon's sounds.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WeaponSounds {
    pub shot: ShotSounds,
    pub suppressed: SuppressedSounds,
    pub cues: HashMap<Cue, Use>,
    #[serde(default)]
    pub moved: Vec<Moved>,
}

/// A part going onto a weapon and coming off.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PartSounds {
    pub fitted: Use,
    pub removed: Use,
}

/// What has no weapon: bullets on their way, where they end, cases,
/// rounds and cartons.
#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Common {
    pub crack_close: Use,
    pub crack_far: Use,
    pub subsonic: Use,
    pub ricochet: Use,
    pub impacts: HashMap<Material, Use>,
    pub water: Use,
    pub case_hard: Use,
    pub case_soft: Use,
    pub round_in: Use,
    pub round_out: Use,
    pub clip: Use,
    pub loose_rounds: Use,
    pub carton: Use,
}

/// Everything in the data file.
#[derive(Resource, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WeaponAudio {
    pub mix: MixTuning,
    pub sounds: HashMap<String, Listed>,
    pub weapons: HashMap<String, WeaponSounds>,
    pub parts: HashMap<String, PartSounds>,
    pub part: PartSounds,
    pub common: Common,
}

impl WeaponAudio {
    pub fn load() -> Self {
        let tuning: Self = ron::from_str(include_str!("../../../assets/data/weapon_audio.ron"))
            .expect("assets/data/weapon_audio.ron parses");
        tuning.check();
        tuning
    }

    /// Every sound that is used anywhere.
    pub fn uses(&self) -> Vec<&Use> {
        let mut uses: Vec<&Use> = Vec::new();
        for weapon in self.weapons.values() {
            let (shot, quiet) = (&weapon.shot, &weapon.suppressed);
            uses.extend([
                &shot.close,
                &shot.action,
                &shot.open_tail,
                &shot.wooded_tail,
                &shot.mid,
                &shot.far,
                &shot.overlay,
                &quiet.close,
                &quiet.first,
                &quiet.action,
                &quiet.tail,
                &quiet.far,
            ]);
            uses.extend(weapon.cues.values());
        }
        for part in self.parts.values().chain([&self.part]) {
            uses.extend([&part.fitted, &part.removed]);
        }
        let common = &self.common;
        uses.extend([
            &common.crack_close,
            &common.crack_far,
            &common.subsonic,
            &common.ricochet,
            &common.water,
            &common.case_hard,
            &common.case_soft,
            &common.round_in,
            &common.round_out,
            &common.clip,
            &common.loose_rounds,
            &common.carton,
        ]);
        uses.extend(common.impacts.values());
        uses
    }

    /// Every use names a listed sound: a slip in the data stops the
    /// game at startup and not at the first shot.
    fn check(&self) {
        for used in self.uses() {
            assert!(
                self.sounds.contains_key(&used.sound),
                "weapon_audio.ron: {} is used and not in `sounds`",
                used.sound
            );
        }
    }

    /// The sound of an ID in the list.
    pub fn sound(&self, id: &str) -> Option<Sound> {
        let listed = self.sounds.get(id)?;
        Some(Sound::named(&listed.folder, id))
    }

    /// The seconds the list gives a sound.
    pub fn seconds(&self, id: &str) -> f32 {
        self.sounds.get(id).map_or(0.5, |listed| listed.seconds)
    }

    /// The takes the list asked for.
    pub fn takes(&self, id: &str) -> usize {
        self.sounds.get(id).map_or(1, |listed| listed.takes)
    }
}
