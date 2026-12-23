/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Where the main menu, the pause list and the loading screens put their
//! parts, on the 1920 by 1080 drawing of `docs/ui/menus/WORMWOOD_MENUS.md`
//! ("Drawing reference"), and the rows each menu has. Knows nothing of
//! the renderer: the screens place nodes with [`Rect::fit`].
//!
//! The main menu ([`Menu::Title`], [`GARAGE`], [`TITLE_SHADE`]) is kept
//! here and tested, and shown nowhere yet.

/// What a row of a menu does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Continue,
    NewGame,
    Settings,
    Exit,
    Resume,
    MainMenu,
}

impl Action {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Continue => "CONTINUE",
            Self::NewGame => "NEW GAME",
            Self::Settings => "SETTINGS",
            Self::Exit => "EXIT TO DESKTOP",
            Self::Resume => "RESUME",
            Self::MainMenu => "MAIN MENU",
        }
    }
}

/// A list of actions under the title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    /// The main menu. Continue is listed, and first, only with a save.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the main menu is kept but not shown yet")
    )]
    Title { can_continue: bool },
    /// The pause list. Main menu is listed only where there is one to go
    /// back to.
    Pause { main_menu: bool },
}

impl Menu {
    pub fn rows(self) -> &'static [Action] {
        use Action::*;
        match self {
            Self::Title { can_continue: true } => &[Continue, NewGame, Settings, Exit],
            Self::Title {
                can_continue: false,
            } => &[NewGame, Settings, Exit],
            Self::Pause { main_menu: true } => &[Resume, Settings, MainMenu, Exit],
            Self::Pause { main_menu: false } => &[Resume, Settings, Exit],
        }
    }

    /// Where a row is hit, on the drawing. The focus stroke stands outside
    /// it, to the left.
    pub fn row(self, index: usize) -> Option<Rect> {
        let action = self.rows().get(index)?;
        let exit = *action == Action::Exit;
        let (y, w, h, gap) = match self {
            Self::Title { .. } => (454., 354., 58., 24.),
            Self::Pause { .. } => (496., 306., 43., 18.),
        };
        Some(Rect(
            154.,
            y + h * index as f32 + if exit { gap } else { 0. },
            w,
            h,
        ))
    }

    /// Where the title logo goes: 16:3 in both menus.
    pub const fn logo(self) -> Rect {
        match self {
            Self::Title { .. } => Rect(154., 176., 688., 129.),
            Self::Pause { .. } => Rect(154., 372., 384., 72.),
        }
    }

    /// Size of the rows' type, pixels on the drawing.
    pub const fn text_size(self) -> f32 {
        match self {
            Self::Title { .. } => 26.,
            Self::Pause { .. } => 19.,
        }
    }

    /// The focused row's stroke: how far left of the label it begins, how
    /// wide it is, and how far it stays from the row's top and bottom.
    pub const fn stroke(self) -> (f32, f32, f32) {
        match self {
            Self::Title { .. } => (22., 4., 4.),
            Self::Pause { .. } => (18., 3., 3.),
        }
    }
}

/// The textures, relative to the asset root. The logo's are the logo
/// kit's exports; the rest came with the menus package.
pub const TITLE: &str = "ui/textures/logo/title_2048.png";
/// The badge alone: the window's icon (`app::icon`).
#[cfg(test)]
pub const BADGE: &str = "ui/textures/logo/badge_256.png";
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the main menu is kept but not shown yet")
)]
pub const GARAGE: &str = "ui/textures/menus/garage.png";
pub const LANDSCAPE: &str = "ui/textures/menus/loading.png";
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the main menu is kept but not shown yet")
)]
pub const TITLE_SHADE: &str = "ui/textures/menus/menu_shade.png";
pub const PAUSE_SHADE: &str = "ui/textures/menus/pause_shade.png";
pub const FOCUS: &str = "ui/textures/menus/focus.png";

/// The drawing's size.
pub const DRAWING: (f32, f32) = (1920., 1080.);

/// Left, top, width and height, on the drawing or (after [`Rect::fit`])
/// in the viewport.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect(pub f32, pub f32, pub f32, pub f32);

impl Rect {
    /// How much the drawing is scaled to fit a viewport: the largest 16:9
    /// area inside it.
    pub fn scale(width: f32, height: f32) -> f32 {
        (width / DRAWING.0).min(height / DRAWING.1).max(0.)
    }

    /// The same place in a viewport: inside the centred 16:9 area.
    /// Backgrounds cover the whole viewport instead. Takes logical units,
    /// the UI's own scale already taken out.
    pub fn fit(self, width: f32, height: f32) -> Self {
        let s = Self::scale(width, height);
        Self(
            ((width - DRAWING.0 * s) * 0.5 + self.0 * s).round(),
            ((height - DRAWING.1 * s) * 0.5 + self.1 * s).round(),
            self.2 * s,
            self.3 * s,
        )
    }
}

/// The boot field: the title logo over a short line, and the one label
/// between. (The guide draws the badge alone here and on the world
/// screen; Cody asked for the full logo, 16:3, about the same middle.)
pub const BOOT_EMBLEM: Rect = Rect(640., 448., 640., 120.);
pub const BOOT_LABEL: Rect = Rect(750., 633., 420., 27.);
pub const BOOT_TRACK: Rect = Rect(750., 674., 420., 3.);
/// The share of the boot track its moving segment covers.
pub const BOOT_SEGMENT: f32 = 0.17;

/// The world loading screen: the title logo clear of the treetops; the stage
/// and the percentage at opposite ends of one line; the track under it;
/// the hint under that.
pub const WORLD_EMBLEM: Rect = Rect(640., 259., 640., 120.);
pub const WORLD_STATUS: Rect = Rect(154., 876., 1612., 27.);
pub const WORLD_TRACK: Rect = Rect(154., 919., 1612., 4.);
pub const WORLD_HINT: Rect = Rect(154., 946., 1612., 26.);

/// Type sizes of the loading screens, pixels on the drawing.
pub const STAGE_TEXT: f32 = 23.;
pub const PERCENT_TEXT: f32 = 21.;
pub const HINT_TEXT: f32 = 18.;
pub const HINT_KEYCAP_TEXT: f32 = 15.;
pub const BOOT_TEXT: f32 = 19.;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_rows_and_proportions() {
        let first = Menu::Title {
            can_continue: false,
        };
        let later = Menu::Title { can_continue: true };
        let pause = Menu::Pause { main_menu: true };
        assert_eq!(first.rows()[0], Action::NewGame);
        assert_eq!(later.rows()[0], Action::Continue);
        assert_eq!(pause.rows()[0], Action::Resume);
        assert_eq!(first.row(2), Some(Rect(154., 594., 354., 58.)));
        assert_eq!(first.row(3), None);
        assert_eq!(pause.row(3), Some(Rect(154., 643., 306., 43.)));
        for menu in [first, later, pause, Menu::Pause { main_menu: false }] {
            for (w, h) in [
                (1280., 720.),
                (1920., 1080.),
                (3440., 1440.),
                (1280., 1024.),
            ] {
                let r = menu.logo().fit(w, h);
                assert!((r.2 / r.3 - 16. / 3.).abs() < 0.001);
                assert!(r.0 > 0. && r.0 + r.2 < w);
                assert!(menu.row(menu.rows().len() - 1).unwrap().fit(w, h).1 < h);
            }
        }
    }

    /// Until there is a main menu to go back to, pause has three rows and
    /// the exit keeps its gap.
    #[test]
    fn pause_without_a_main_menu() {
        let pause = Menu::Pause { main_menu: false };
        assert_eq!(
            pause.rows(),
            [Action::Resume, Action::Settings, Action::Exit]
        );
        assert_eq!(pause.row(1), Some(Rect(154., 539., 306., 43.)));
        assert_eq!(pause.row(2), Some(Rect(154., 600., 306., 43.)));
        assert_eq!(pause.row(3), None);
    }

    #[test]
    fn the_drawing_fits_a_centred_16_by_9_area() {
        assert_eq!(WORLD_TRACK.fit(1920., 1080.), WORLD_TRACK);
        // Wider: the same size, moved in by half the spare width.
        assert_eq!(
            WORLD_TRACK.fit(2580., 1080.),
            Rect(154. + 330., 919., 1612., 4.)
        );
        // Narrower: smaller, and centred top to bottom.
        let narrow = BOOT_EMBLEM.fit(960., 1080.);
        assert_eq!(narrow, Rect(320., 494., 320., 60.));
        // The loading screen's rows stay inside the drawing, in order.
        assert!(WORLD_STATUS.1 + WORLD_STATUS.3 <= WORLD_TRACK.1);
        assert!(WORLD_TRACK.1 + WORLD_TRACK.3 <= WORLD_HINT.1);
        assert!(WORLD_HINT.1 + WORLD_HINT.3 <= DRAWING.1);
        assert!(BOOT_LABEL.1 + BOOT_LABEL.3 <= BOOT_TRACK.1);
    }

    /// Every texture the menus name is in the repository, the main menu's
    /// too.
    #[test]
    fn the_textures_are_there() {
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for texture in [
            TITLE,
            BADGE,
            GARAGE,
            LANDSCAPE,
            TITLE_SHADE,
            PAUSE_SHADE,
            FOCUS,
        ] {
            assert!(assets.join(texture).is_file(), "{texture} is missing");
        }
    }
}
