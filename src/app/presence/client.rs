/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The thread that talks to Discord, over the pipe its desktop program
//! listens on. Everything that can wait on Discord happens here, never on
//! the game's thread: the game only leaves word of what to show.
//!
//! With Discord not running nothing happens but another look for it every
//! [`PACE`]. What is shown changes at most once every [`PACE`], and is
//! sent again every [`REFRESH`] so that a Discord that was restarted is
//! noticed. On the way out the activity is cleared and the pipe closed.

use std::{
    sync::{
        Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use discord_rich_presence::{
    DiscordIpc, DiscordIpcClient,
    activity::{Activity, Assets, Timestamps},
};

use super::status::Status;

/// The least time between two tries: to find Discord, or to change what
/// it shows (Discord itself takes an update every 15 s).
const PACE: Duration = Duration::from_secs(15);
/// What is shown is sent again this often even if it has not changed.
const REFRESH: Duration = Duration::from_secs(60);
/// How long the thread sleeps between looks at the clock when no word
/// comes.
const TICK: Duration = Duration::from_millis(500);
/// The key of the art asset uploaded to the Discord application, and the
/// text shown over it.
const IMAGE_KEY: &str = "wormwood";
const IMAGE_TEXT: &str = "Wormwood";

/// Word from the game.
enum Word {
    /// Show this.
    Show(Status),
    /// Show nothing (the setting was turned off).
    Hide,
    /// The game is closing.
    Quit,
}

/// The game's end of the thread.
pub struct Client {
    words: Sender<Word>,
    /// Hears once when the thread has cleared up after `Quit`.
    gone: Mutex<Receiver<()>>,
}

impl Client {
    /// Starts the thread. `started_ms` is when the session began, Unix
    /// milliseconds: Discord counts the time played from it.
    pub fn start(application_id: String, started_ms: i64) -> std::io::Result<Self> {
        let (words, heard) = channel();
        let (done, gone) = channel();
        thread::Builder::new()
            .name("discord presence".to_owned())
            .spawn(move || {
                run(&application_id, started_ms, &heard);
                let _ = done.send(());
            })?;
        Ok(Self {
            words,
            gone: Mutex::new(gone),
        })
    }

    /// Leaves word of what to show. Never waits.
    pub fn show(&self, status: Status) {
        let _ = self.words.send(Word::Show(status));
    }

    /// Leaves word to show nothing. Never waits.
    pub fn hide(&self) {
        let _ = self.words.send(Word::Hide);
    }

    /// Tells the thread the game is closing and gives it up to `patience`
    /// to clear the activity. (Discord also drops it by itself when the
    /// pipe closes with the process.)
    pub fn quit(&self, patience: Duration) {
        if self.words.send(Word::Quit).is_ok()
            && let Ok(gone) = self.gone.lock()
        {
            let _ = gone.recv_timeout(patience);
        }
    }
}

/// What the thread keeps between looks.
struct Link {
    pipe: Option<DiscordIpcClient>,
    /// What Discord shows now, and since when.
    shown: Option<(Status, Instant)>,
    /// The last try to connect or to send.
    tried: Option<Instant>,
    /// Whether the log already says Discord could not be reached.
    missed: bool,
}

fn run(application_id: &str, started_ms: i64, heard: &Receiver<Word>) {
    let mut link = Link {
        pipe: None,
        shown: None,
        tried: None,
        missed: false,
    };
    let mut wanted: Option<Status> = None;
    loop {
        match heard.recv_timeout(TICK) {
            Ok(Word::Show(status)) => wanted = Some(status),
            Ok(Word::Hide) => wanted = None,
            Ok(Word::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        match &wanted {
            Some(status) => {
                if due(&link, status, Instant::now()) {
                    link.tried = Some(Instant::now());
                    show(&mut link, application_id, started_ms, status);
                }
            }
            None => close(&mut link),
        }
    }
    close(&mut link);
}

/// Whether to talk to Discord now: there is something new to show, or
/// what is shown is due again, and the last try was long enough ago.
fn due(link: &Link, wanted: &Status, now: Instant) -> bool {
    let paced = link
        .tried
        .is_none_or(|tried| now.duration_since(tried) >= PACE);
    let stale = match &link.shown {
        Some((shown, since)) => shown != wanted || now.duration_since(*since) >= REFRESH,
        None => true,
    };
    paced && stale
}

/// Connects if need be and sets the activity. Any failure drops the pipe:
/// Discord is not there, or has gone.
fn show(link: &mut Link, application_id: &str, started_ms: i64, status: &Status) {
    let mut pipe = match link.pipe.take() {
        Some(pipe) => pipe,
        None => {
            let mut pipe = DiscordIpcClient::new(application_id);
            // `connect` shakes hands and reads Discord's answer itself.
            // Discord is not running; said once, then tried quietly.
            if let Err(error) = pipe.connect() {
                if !link.missed {
                    bevy::log::info!("Discord presence: not reached: {error}");
                    link.missed = true;
                }
                link.shown = None;
                return;
            }
            bevy::log::info!("Discord presence: connected");
            link.missed = false;
            pipe
        }
    };
    let mut activity = Activity::new()
        .details(status.details.as_str())
        .assets(Assets::new().large_image(IMAGE_KEY).large_text(IMAGE_TEXT))
        .timestamps(Timestamps::new().start(started_ms));
    if let Some(state) = &status.state {
        activity = activity.state(state.as_str());
    }
    // Discord answers every command; the answer is read so that the pipe
    // does not fill.
    match pipe.set_activity(activity).and_then(|()| pipe.recv()) {
        Ok((_, answer)) => {
            // An activity Discord will not take (an art key it does not
            // have is not one: it shows no picture, silently).
            if answer["evt"] == "ERROR" {
                bevy::log::warn!("Discord presence: {}", answer["data"]["message"]);
            } else if link.shown.is_none() {
                bevy::log::info!("Discord presence: showing {:?}", status.details);
            }
            link.shown = Some((status.clone(), Instant::now()));
            link.pipe = Some(pipe);
        }
        // The pipe closed: Discord has gone, or it does not know the
        // application.
        Err(error) => {
            if !link.missed {
                bevy::log::warn!("Discord presence: dropped: {error}");
                link.missed = true;
            }
            let _ = pipe.close();
            link.shown = None;
        }
    }
}

/// Clears the activity and closes the pipe, if there is one.
fn close(link: &mut Link) {
    if let Some(mut pipe) = link.pipe.take() {
        let _ = pipe.clear_activity();
        let _ = pipe.close();
    }
    link.shown = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(details: &str) -> Status {
        Status {
            details: details.to_owned(),
            state: None,
        }
    }

    fn link(shown: Option<(Status, Instant)>, tried: Option<Instant>) -> Link {
        Link {
            pipe: None,
            shown,
            tried,
            missed: false,
        }
    }

    #[test]
    fn talks_at_once_then_at_most_every_pace() {
        let start = Instant::now();
        let wanted = status("Loading");
        // Nothing tried yet: now.
        assert!(due(&link(None, None), &wanted, start));
        // Discord was not there: not again until the pace has gone by.
        let missed = link(None, Some(start));
        assert!(!due(
            &missed,
            &wanted,
            start + PACE - Duration::from_secs(1)
        ));
        assert!(due(&missed, &wanted, start + PACE));
    }

    #[test]
    fn a_change_waits_for_the_pace_and_no_change_for_the_refresh() {
        let start = Instant::now();
        let shown = link(Some((status("Loading"), start)), Some(start));
        let next = status("14:30 \u{b7} Overcast");
        assert!(!due(&shown, &next, start + Duration::from_secs(5)));
        assert!(due(&shown, &next, start + PACE));
        // The same again: only when it is due a refresh.
        let same = status("Loading");
        assert!(!due(&shown, &same, start + PACE));
        assert!(due(&shown, &same, start + REFRESH));
    }

    /// With no Discord to talk to, the thread still stops when told, and
    /// says so.
    #[test]
    fn the_thread_stops_when_the_game_closes() {
        let (words, heard) = channel();
        let (done, gone) = channel();
        let thread = thread::spawn(move || {
            // No word to show is ever left, so no pipe is opened.
            run("0", 0, &heard);
            let _ = done.send(());
        });
        words.send(Word::Hide).unwrap();
        words.send(Word::Quit).unwrap();
        assert!(gone.recv_timeout(Duration::from_secs(5)).is_ok());
        thread.join().unwrap();
    }
}
