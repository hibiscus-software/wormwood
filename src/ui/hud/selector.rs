/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the interact key offers, as the HUD is told it: one line an
//! action, and which of them the key would do. With one line it is the
//! single offer (a keycap and a phrase); with more it is the action
//! selector, a panel whose highlighted line carries the keycap and which
//! the scroll wheel moves. With more than five lines the list scrolls
//! under the highlight.
//!
//! [`super::aim`] draws both; the game (`feed`) writes them and the HUD
//! knows nothing of what the lines do.

use bevy::prelude::*;

/// The most lines shown at once.
pub const LINES: usize = 5;

/// One thing the key could do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// Short and in sentence case: "Open", "Close hood".
    pub text: String,
    /// Why it cannot be done now, when it cannot: it is drawn apart from
    /// the lines that can, with the reason after it.
    pub blocked: Option<String>,
}

impl Line {
    #[cfg(test)]
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            blocked: None,
        }
    }

    /// The line as it is written: what it does and, if it cannot be
    /// done, why not.
    pub fn written(&self) -> String {
        match &self.blocked {
            Some(why) if !why.is_empty() => format!("{}  \u{b7}  {why}", self.text),
            _ => self.text.clone(),
        }
    }
}

/// The actions offered and which the key would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offers {
    /// The key the interaction is bound to now.
    pub key: KeyCode,
    /// At least one.
    pub lines: Vec<Line>,
    /// The highlighted line.
    pub highlight: usize,
}

impl Offers {
    /// There is more than one thing to do: the selector shows.
    pub fn choice(&self) -> bool {
        self.lines.len() > 1
    }
}

/// The first line shown, of `lines` with `highlight` kept in view: the
/// highlight sits in the middle of the window until an end of the list
/// is reached.
pub fn window(highlight: usize, lines: usize) -> usize {
    highlight
        .saturating_sub(LINES / 2)
        .min(lines.saturating_sub(LINES))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Up to five lines show whole; past that the list scrolls with the
    /// highlight and stops at its ends.
    #[test]
    fn the_list_scrolls_under_the_highlight() {
        for highlight in 0..5 {
            assert_eq!(window(highlight, 5), 0);
            assert_eq!(window(highlight.min(1), 2), 0);
        }
        let first: Vec<usize> = (0..8).map(|highlight| window(highlight, 8)).collect();
        assert_eq!(first, [0, 0, 0, 1, 2, 3, 3, 3]);
        for (highlight, first) in first.into_iter().enumerate() {
            assert!((first..first + LINES).contains(&highlight));
        }
    }

    #[test]
    fn a_blocked_line_says_why() {
        assert_eq!(Line::new("Open").written(), "Open");
        let blocked = Line {
            text: "Pick up".to_owned(),
            blocked: Some("Hands full".to_owned()),
        };
        assert_eq!(blocked.written(), "Pick up  \u{b7}  Hands full");
    }
}
