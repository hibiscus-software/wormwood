/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Discord Rich Presence: the game's name and logo on the player's Discord
//! profile, with two lines about the session and the time played
//! (`docs/decisions/0025-menus-loading-presence.md`).
//!
//! - The application ID is in `assets/data/discord.ron`. While it is
//!   empty, nothing here runs.
//! - All talking to Discord is on a thread of its own ([`client`]); the
//!   game only leaves word of what to show. If Discord is not running
//!   nothing happens, and it is tried again later.
//! - The lines ([`status`]) are made from the game's own state: the
//!   world's clock, the weather, health, the weight carried. Nothing about
//!   the person or the machine is read or sent.
//! - Off in the settings (Interface, "Discord status") clears it. A run
//!   with nobody at it (`input::Unattended`) never shows it.

mod client;
mod status;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bevy::{prelude::*, time::common_conditions::on_real_timer};
use serde::Deserialize;

use self::{
    client::Client,
    status::{Moment, Status},
};
use super::{PauseState, Play};
use crate::{
    character::health::{Health, HealthRules},
    core::{Settings, tiered_textures::on_disk},
    input::Unattended,
    inventory::{Definitions, Items, instance::Holder},
    player::Player,
    ui::hud::status::HudStatus,
};

const DATA_FILE: &str = "data/discord.ron";
/// How often the game looks at what it would show. The thread paces what
/// reaches Discord by itself.
const LOOK: Duration = Duration::from_secs(1);
/// How long closing the game waits for the activity to be cleared.
const PATIENCE: Duration = Duration::from_millis(200);

/// `assets/data/discord.ron`.
#[derive(Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Data {
    application_id: String,
}

/// The application ID in `text`, if there is one: Discord's are whole
/// numbers.
fn application_id(text: &str) -> Result<Option<String>, String> {
    let data: Data = ron::from_str(text).map_err(|error| error.to_string())?;
    let id = data.application_id.trim();
    if id.is_empty() {
        Ok(None)
    } else if id.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(Some(id.to_owned()))
    } else {
        Err("application_id is not a number".to_owned())
    }
}

/// The presence, for as long as the game runs.
#[derive(Resource)]
struct Presence {
    application_id: String,
    /// When the session began, Unix milliseconds.
    started_ms: i64,
    /// The thread, once there has been something to show.
    client: Option<Client>,
    /// The last word left with it; none is "show nothing".
    said: Option<Status>,
}

pub fn build(app: &mut App) {
    let id = match std::fs::read_to_string(on_disk(DATA_FILE)) {
        Ok(text) => match application_id(&text) {
            Ok(id) => id,
            Err(error) => {
                warn!("{DATA_FILE}: {error}; Discord presence is off");
                None
            }
        },
        Err(error) => {
            warn!("{DATA_FILE}: {error}; Discord presence is off");
            None
        }
    };
    let Some(application_id) = id else {
        return;
    };
    let started_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as i64);
    app.insert_resource(Presence {
        application_id,
        started_ms,
        client: None,
        said: None,
    })
    .add_systems(Update, tell.run_if(on_real_timer(LOOK)))
    .add_systems(Last, leave);
}

/// What the lines are made from, read from the game.
#[derive(bevy::ecs::system::SystemParam)]
struct Session<'w, 's> {
    play: Play<'w>,
    pause: Option<Res<'w, State<PauseState>>>,
    hud: Option<Res<'w, HudStatus>>,
    rules: Option<Res<'w, HealthRules>>,
    items: Option<Res<'w, Items>>,
    defs: Option<Res<'w, Definitions>>,
    player: Query<'w, 's, (&'static Health, &'static Holder), With<Player>>,
}

impl Session<'_, '_> {
    fn status(&self) -> Status {
        let Some(hud) = self.hud.as_ref().filter(|_| self.play.begun()) else {
            return Status::of(Moment::Loading);
        };
        let player = self.player.single().ok();
        let health = player
            .zip(self.rules.as_ref())
            .map(|((health, _), rules)| (health.total(), rules.most_in_all()));
        let carried_kg = match (player, &self.items, &self.defs) {
            (Some((_, holder)), Some(items), Some(defs)) => {
                Some(items.carried_weight(defs, *holder))
            }
            _ => None,
        };
        Status::of(Moment::Playing {
            clock: &hud.clock(),
            weather: hud.weather.label(),
            health,
            carried_kg,
            paused: self
                .pause
                .as_ref()
                .is_some_and(|pause| *pause.get() == PauseState::Paused),
        })
    }
}

/// Leaves word with the thread when what would be shown has changed.
fn tell(
    mut presence: ResMut<Presence>,
    settings: Res<Settings>,
    unattended: Res<Unattended>,
    session: Session,
) {
    let wanted = (settings.interface.discord_presence && !unattended.0).then(|| session.status());
    if wanted == presence.said {
        return;
    }
    if presence.client.is_none() && wanted.is_some() {
        match Client::start(presence.application_id.clone(), presence.started_ms) {
            Ok(client) => presence.client = Some(client),
            Err(error) => {
                warn!("Discord presence: no thread: {error}");
                return;
            }
        }
    }
    if let Some(client) = &presence.client {
        match &wanted {
            Some(status) => client.show(status.clone()),
            None => client.hide(),
        }
    }
    presence.said = wanted;
}

/// Clears the activity as the game closes.
fn leave(mut exits: MessageReader<AppExit>, mut presence: ResMut<Presence>) {
    if exits.read().next().is_some()
        && let Some(client) = presence.client.take()
    {
        client.quit(PATIENCE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_id_is_off_and_a_number_is_on() {
        assert_eq!(application_id("(application_id: \"\")"), Ok(None));
        assert_eq!(application_id("(application_id: \"  \")"), Ok(None));
        assert_eq!(
            application_id("(application_id: \"1234567890123456789\")"),
            Ok(Some("1234567890123456789".to_owned()))
        );
    }

    #[test]
    fn anything_else_is_refused() {
        assert!(application_id("(application_id: \"wormwood\")").is_err());
        assert!(application_id("(application_id: \"12\", other: 1)").is_err());
        assert!(application_id("").is_err());
    }

    #[test]
    fn the_committed_file_reads() {
        let text = std::fs::read_to_string(on_disk(DATA_FILE)).expect(DATA_FILE);
        assert!(application_id(&text).is_ok());
    }
}
