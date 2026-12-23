/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Menu focus: which control the keyboard, the pointer and a controller
//! are on, and the keys that move it.
//!
//! One control has the focus at a time ([`MenuFocus`]) and only it is
//! drawn as selected, so the three kinds of input never show two
//! selections. The arrows (or a d-pad) move it through the [`Focusable`]s
//! of the topmost layer ([`MenuLayer`]: a page, a list open over it, a
//! confirmation over that); Enter, Space or the south button activate it;
//! left and right change its value ([`Adjust`]). The pointer takes the
//! focus only when it moves: left where it is, it does not pull the focus
//! back from the keys.

use bevy::{
    input::mouse::AccumulatedMouseMotion, picking::hover::Hovered, prelude::*,
    ui::InteractionDisabled, ui_widgets::Activate,
};

/// Held direction keys repeat after this delay, at this interval, seconds.
const REPEAT_DELAY: f32 = 0.38;
const REPEAT_INTERVAL: f32 = 0.06;

/// The layers of a menu, lowest first.
pub mod layer {
    pub const PAGE: u8 = 0;
    pub const LIST: u8 = 1;
    pub const DIALOG: u8 = 2;
}

/// The control that has the focus.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuFocus(pub Option<Entity>);

/// The layer that takes input: the topmost one open.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuLayer(pub u8);

/// The layer whose first control has been given the focus. A screen
/// clears it when it opens, so its first control takes the focus again.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct FocusSettled(pub Option<u8>);

/// Set while something else reads the keyboard raw (a key binding waiting
/// for its key): the menu keys do nothing.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuKeysHeld(pub bool);

/// A control the focus can be on, in a layer, at a place in its order.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Focusable {
    pub layer: u8,
    pub order: i32,
}

/// Takes the focus when its layer opens.
#[derive(Component, Debug, Clone, Copy)]
pub struct FocusFirst;

/// Left or right on the focused control: one step down (-1) or up (1).
#[derive(EntityEvent, Debug, Clone, Copy)]
pub struct Adjust {
    pub entity: Entity,
    pub delta: i32,
}

/// What the menu keys ask for this frame, from the keyboard and the first
/// controller.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuInput {
    /// Down (1) or up (-1) the list.
    pub vertical: i32,
    /// Right (1) or left (-1).
    pub horizontal: i32,
    pub accept: bool,
    /// A controller's back button; Esc is read where the layers are known.
    pub back: bool,
    /// The next (1) or the previous (-1) tab.
    pub tab: i32,
}

#[derive(Default)]
pub(super) struct Repeat {
    held: IVec2,
    since: f32,
    fired: f32,
}

impl Repeat {
    /// The steps to take this frame for a held direction.
    fn step(&mut self, held: IVec2, dt: f32) -> IVec2 {
        if held != self.held {
            self.held = held;
            self.since = 0.0;
            self.fired = 0.0;
            return held;
        }
        if held == IVec2::ZERO {
            return IVec2::ZERO;
        }
        self.since += dt;
        if self.since < REPEAT_DELAY {
            return IVec2::ZERO;
        }
        let due = ((self.since - REPEAT_DELAY) / REPEAT_INTERVAL).floor() + 1.0;
        if due > self.fired {
            self.fired = due;
            held
        } else {
            IVec2::ZERO
        }
    }
}

pub(super) fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    time: Res<Time<Real>>,
    held: Res<MenuKeysHeld>,
    mut input: ResMut<MenuInput>,
    mut repeat: Local<Repeat>,
) {
    if held.0 {
        *input = MenuInput::default();
        *repeat = Repeat::default();
        return;
    }
    let pad = pads.iter().next();
    let down = |key: KeyCode, button: GamepadButton| {
        keys.pressed(key) || pad.is_some_and(|pad| pad.pressed(button))
    };
    let pressed = |key: KeyCode, button: GamepadButton| {
        keys.just_pressed(key) || pad.is_some_and(|pad| pad.just_pressed(button))
    };
    let axis = |positive: bool, negative: bool| positive as i32 - negative as i32;
    let direction = IVec2::new(
        axis(
            down(KeyCode::ArrowRight, GamepadButton::DPadRight),
            down(KeyCode::ArrowLeft, GamepadButton::DPadLeft),
        ),
        axis(
            down(KeyCode::ArrowDown, GamepadButton::DPadDown),
            down(KeyCode::ArrowUp, GamepadButton::DPadUp),
        ),
    );
    let step = repeat.step(direction, time.delta_secs());
    *input = MenuInput {
        vertical: step.y,
        // One thing at a time: up and down win over a value change.
        horizontal: if step.y == 0 { step.x } else { 0 },
        accept: pressed(KeyCode::Enter, GamepadButton::South)
            || keys.just_pressed(KeyCode::Space)
            || keys.just_pressed(KeyCode::NumpadEnter),
        back: pad.is_some_and(|pad| pad.just_pressed(GamepadButton::East)),
        tab: axis(
            pressed(KeyCode::KeyE, GamepadButton::RightTrigger),
            pressed(KeyCode::KeyQ, GamepadButton::LeftTrigger),
        ),
    };
}

type Candidate<'a> = (
    Entity,
    &'a Focusable,
    Has<InteractionDisabled>,
    Has<FocusFirst>,
    Option<&'a Hovered>,
);

/// Moves the focus and passes the keys on to the control that has it.
pub(super) fn navigate(
    input: Res<MenuInput>,
    layer: Res<MenuLayer>,
    motion: Res<AccumulatedMouseMotion>,
    controls: Query<Candidate>,
    mut focus: ResMut<MenuFocus>,
    mut commands: Commands,
    mut settled: ResMut<FocusSettled>,
) {
    let mut open: Vec<_> = controls
        .iter()
        .filter(|(_, focusable, disabled, ..)| focusable.layer == layer.0 && !disabled)
        .collect();
    open.sort_by_key(|(_, focusable, ..)| focusable.order);
    let mut at = focus
        .0
        .and_then(|entity| open.iter().position(|(other, ..)| *other == entity));

    // A layer that has just opened starts on its first control, once its
    // controls are there.
    if settled.0 != Some(layer.0) {
        at = open.iter().position(|(.., first, _)| *first);
        if !open.is_empty() {
            settled.0 = Some(layer.0);
        }
    }

    // The pointer takes the focus when it moves onto a control.
    if motion.delta != Vec2::ZERO
        && let Some(hovered) = open
            .iter()
            .position(|(.., hovered)| hovered.is_some_and(Hovered::get))
    {
        at = Some(hovered);
    }

    if input.vertical != 0 && !open.is_empty() {
        let count = open.len() as i32;
        at = Some(match at {
            Some(at) => (at as i32 + input.vertical).rem_euclid(count) as usize,
            None if input.vertical > 0 => 0,
            None => open.len() - 1,
        });
    }
    let entity = at.map(|at| open[at].0);
    focus.set_if_neq(MenuFocus(entity));
    let Some(entity) = entity else {
        return;
    };
    if input.accept {
        commands.trigger(Activate { entity });
    } else if input.horizontal != 0 {
        commands.trigger(Adjust {
            entity,
            delta: input.horizontal,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_key_repeats_after_a_pause() {
        let mut repeat = Repeat::default();
        let right = IVec2::X;
        assert_eq!(repeat.step(right, 0.016), right);
        let mut steps = 0;
        for _ in 0..20 {
            // 0.32 s: still inside the delay.
            steps += repeat.step(right, 0.016).x;
        }
        assert_eq!(steps, 0);
        for _ in 0..30 {
            steps += repeat.step(right, 0.016).x;
        }
        // 0.48 s more: the repeat started at 0.38 s and fires every 0.06 s.
        assert!((6..=8).contains(&steps), "{steps}");
        assert_eq!(repeat.step(IVec2::ZERO, 0.016), IVec2::ZERO);
        assert_eq!(repeat.step(right, 0.016), right);
    }
}
