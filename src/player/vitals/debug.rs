/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The vitals panel (F9): the health of every zone, with rows that hurt
//! the chosen zone, make it bleed or break it; hydration, energy and
//! stamina, to set or refill; an extra load in kilograms that is no item,
//! for trying the bands; the load's band and every multiplier in
//! effect; and what is at work in the body, with the time it has left.
//! It shares the arrow keys with the other debug panels, so only one is
//! open at a time.

use std::fmt::Write;

use bevy::prelude::*;

use super::{
    Limits, VitalsRules,
    load::{Ballast, Burden},
    needs::{Boosts, Vitals},
    using::{Effects, Using, What},
};
use crate::{
    character::health::{Condition, Health, HealthRules, Zone},
    input::{Actions, OpenPanel},
    inventory::{Definitions, defs::Lasting},
    player::Player,
};

/// Held arrows repeat after this delay, at this interval (seconds).
const REPEAT_DELAY: f32 = 0.35;
const REPEAT_INTERVAL: f32 = 0.08;
/// What a press of left or right changes a need by, and the damage by.
const NEED_STEP: f32 = 10.0;
const DAMAGE_STEP: f32 = 5.0;
const BALLAST_STEP: f32 = 5.0;

/// `WORMWOOD_BALLAST=<kg>` starts the game with that much extra load, for
/// films of the load's bands.
const BALLAST_ENV_VAR: &str = "WORMWOOD_BALLAST";

#[derive(Component)]
struct VitalsPanel;

/// The rows that do something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Zone,
    Damage,
    LightBleed,
    HeavyBleed,
    Fracture,
    Hydration,
    Energy,
    Stamina,
    Ballast,
}

const ROWS: [Row; 9] = [
    Row::Zone,
    Row::Damage,
    Row::LightBleed,
    Row::HeavyBleed,
    Row::Fracture,
    Row::Hydration,
    Row::Energy,
    Row::Stamina,
    Row::Ballast,
];

#[derive(Resource)]
struct PanelCursor {
    row: usize,
    zone: usize,
    damage: f32,
    held: IVec2,
    held_for: f32,
    repeat: f32,
}

impl Default for PanelCursor {
    fn default() -> Self {
        Self {
            row: 0,
            zone: 0,
            damage: 10.0,
            held: IVec2::ZERO,
            held_for: 0.0,
            repeat: 0.0,
        }
    }
}

pub(super) fn build(app: &mut App) {
    let ballast = std::env::var(BALLAST_ENV_VAR)
        .ok()
        .and_then(|kilograms| kilograms.parse().ok())
        .unwrap_or(0.0);
    app.insert_resource(Ballast(ballast))
        .init_resource::<PanelCursor>()
        .add_systems(Startup, spawn_panel)
        .add_systems(Update, (toggle_panel, steer, show_panel).chain());
}

fn spawn_panel(mut commands: Commands) {
    commands
        .spawn((
            Name::new("Vitals panel"),
            Node {
                position_type: PositionType::Absolute,
                top: px(236.0),
                right: px(8.0),
                padding: px(6.0).all(),
                border_radius: BorderRadius::all(px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
            Visibility::Hidden,
            GlobalZIndex(200),
            VitalsPanel,
        ))
        .with_child((
            Text::default(),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            TextColor(Color::WHITE),
        ));
}

/// The panels share the arrow keys, so only one is open at a time.
fn toggle_panel(
    actions: Res<Actions>,
    mut open: ResMut<OpenPanel>,
    mut panel: Single<&mut Visibility, With<VitalsPanel>>,
) {
    if actions.toggle_vitals_panel {
        *open = match *open {
            OpenPanel::Vitals => OpenPanel::None,
            _ => OpenPanel::Vitals,
        };
    }
    let wanted = match *open {
        OpenPanel::Vitals => Visibility::Visible,
        _ => Visibility::Hidden,
    };
    if **panel != wanted {
        **panel = wanted;
    }
}

/// Arrow presses this frame, with a held key repeating.
fn presses(cursor: &mut PanelCursor, axis: IVec2, dt: f32) -> IVec2 {
    if axis != cursor.held {
        cursor.held = axis;
        cursor.held_for = 0.0;
        cursor.repeat = 0.0;
        return axis;
    }
    if axis == IVec2::ZERO {
        return axis;
    }
    cursor.held_for += dt;
    if cursor.held_for < REPEAT_DELAY {
        return IVec2::ZERO;
    }
    cursor.repeat += dt;
    if cursor.repeat >= REPEAT_INTERVAL {
        cursor.repeat = 0.0;
        return axis;
    }
    IVec2::ZERO
}

type Body<'a> = (&'a mut Health, &'a mut Vitals, &'a mut Effects, &'a Boosts);

#[allow(clippy::too_many_arguments)]
fn steer(
    time: Res<Time<Real>>,
    actions: Res<Actions>,
    open: Res<OpenPanel>,
    rules: Res<HealthRules>,
    vitals_rules: Res<VitalsRules>,
    mut cursor: ResMut<PanelCursor>,
    mut ballast: ResMut<Ballast>,
    player: Option<Single<Body, With<Player>>>,
) {
    let Some(mut player) = player.filter(|_| *open == OpenPanel::Vitals) else {
        return;
    };
    let (health, vitals, effects, boosts) = &mut *player;
    let press = presses(&mut cursor, actions.panel_axis, time.delta_secs());
    if press.y != 0 {
        cursor.row = (cursor.row as i32 - press.y).rem_euclid(ROWS.len() as i32) as usize;
    }
    let zone = Zone::ALL[cursor.zone];
    let needs = vitals_rules.needs();
    let side = press.x as f32;
    let accept = actions.panel_accept;
    let toggle = |health: &mut Health, condition: Condition| {
        let on = health.has(zone, condition);
        health.set(zone, condition, !on);
    };
    match ROWS[cursor.row] {
        Row::Zone => {
            cursor.zone =
                (cursor.zone as i32 + press.x).rem_euclid(Zone::ALL.len() as i32) as usize;
        }
        Row::Damage => {
            cursor.damage = (cursor.damage + side * DAMAGE_STEP).clamp(DAMAGE_STEP, 200.0);
            if accept {
                health.damage(&rules, zone, cursor.damage);
            }
        }
        Row::LightBleed if accept => toggle(health, Condition::LightBleed),
        Row::HeavyBleed if accept => toggle(health, Condition::HeavyBleed),
        Row::Fracture if accept => toggle(health, Condition::Fracture),
        Row::LightBleed | Row::HeavyBleed | Row::Fracture => {}
        Row::Hydration => {
            let most = needs.hydration.most;
            if accept {
                vitals.hydration = most;
            } else if side != 0.0 {
                vitals.hydration = (vitals.hydration + side * NEED_STEP).clamp(0.0, most);
            }
        }
        Row::Energy => {
            let most = needs.energy.most;
            if accept {
                vitals.energy = most;
            } else if side != 0.0 {
                vitals.energy = (vitals.energy + side * NEED_STEP).clamp(0.0, most);
            }
        }
        Row::Stamina => {
            let pool = vitals.pool(needs, boosts);
            if accept {
                vitals.stamina = pool;
                vitals.spent = false;
            } else if side != 0.0 {
                vitals.stamina = (vitals.stamina + side * NEED_STEP).clamp(0.0, pool);
            }
        }
        Row::Ballast => {
            if accept {
                ballast.0 = 0.0;
            } else if side != 0.0 {
                ballast.0 = (ballast.0 + side * BALLAST_STEP).clamp(0.0, 100.0);
            }
        }
    }
    // Whole again, with nothing at work.
    if actions.panel_clear_all {
        **health = Health::full(&rules);
        **vitals = Vitals::full(needs);
        effects.0.clear();
    }
    // The chosen zone loses what is wrong with it.
    if actions.panel_clear {
        for condition in [
            Condition::LightBleed,
            Condition::HeavyBleed,
            Condition::Fracture,
        ] {
            health.set(zone, condition, false);
        }
    }
}

fn yes(on: bool) -> &'static str {
    if on { "yes" } else { "no" }
}

fn lasting(what: Lasting) -> String {
    match what {
        Lasting::NoPain => "no pain".to_owned(),
        Lasting::StaminaRecovery(times) => format!("stamina recovery x{times:.2}"),
        Lasting::StaminaPool(more) => format!("stamina pool {more:+.0}"),
        Lasting::CarryLimit(more) => format!("weight limits {more:+.0} kg"),
    }
}

type Shown<'a> = (
    &'a Health,
    &'a Vitals,
    &'a Effects,
    &'a Boosts,
    &'a Burden,
    &'a Limits,
    &'a Using,
);

#[allow(clippy::too_many_arguments)]
fn show_panel(
    open: Res<OpenPanel>,
    rules: Res<HealthRules>,
    vitals_rules: Res<VitalsRules>,
    defs: Res<Definitions>,
    cursor: Res<PanelCursor>,
    ballast: Res<Ballast>,
    player: Option<Single<Shown, With<Player>>>,
    panel: Single<&Children, With<VitalsPanel>>,
    mut texts: Query<&mut Text>,
) {
    if *open != OpenPanel::Vitals {
        return;
    }
    let Some(mut text) = panel.first().and_then(|child| texts.get_mut(*child).ok()) else {
        return;
    };
    let mut out = String::from(
        "Vitals (F9)   Up/Down row   Left/Right change   Enter do\n\
         Delete clears the zone's conditions   Backspace makes whole\n",
    );
    let Some(player) = player else {
        out.push_str("  no player\n");
        text.0 = out;
        return;
    };
    let (health, vitals, effects, boosts, burden, limits, using) = *player;
    let chosen = Zone::ALL[cursor.zone];
    for zone in Zone::ALL {
        let state = health.zone(zone);
        let mark = if zone == chosen { '*' } else { ' ' };
        let _ = write!(
            out,
            "{mark} {:<10} {:>5.1} / {:<3.0}",
            zone.label(),
            state.health,
            rules.most(zone)
        );
        for (condition, name) in [
            (Condition::LightBleed, "light bleed"),
            (Condition::HeavyBleed, "heavy bleed"),
            (Condition::Fracture, "fracture"),
        ] {
            if health.has(zone, condition) {
                let _ = write!(out, "  {name}");
            }
        }
        if health.destroyed(zone) {
            out.push_str("  destroyed");
        }
        out.push('\n');
    }
    let _ = writeln!(
        out,
        "  total {:.1} / {:.0}   in pain {}   numbed {}",
        health.total(),
        rules.most_in_all(),
        yes(health.hurts(&rules)),
        yes(health.numbed),
    );
    let needs = vitals_rules.needs();
    let pool = vitals.pool(needs, boosts);
    let on = |condition| yes(health.has(chosen, condition));
    for (at, row) in ROWS.iter().enumerate() {
        let mark = if at == cursor.row { '>' } else { ' ' };
        let _ = match row {
            Row::Zone => writeln!(out, "{mark} Zone          {}", chosen.label()),
            Row::Damage => writeln!(out, "{mark} Damage it by  {:.0}", cursor.damage),
            Row::LightBleed => writeln!(out, "{mark} Light bleed   {}", on(Condition::LightBleed)),
            Row::HeavyBleed => writeln!(out, "{mark} Heavy bleed   {}", on(Condition::HeavyBleed)),
            Row::Fracture => writeln!(out, "{mark} Fracture      {}", on(Condition::Fracture)),
            Row::Hydration => writeln!(
                out,
                "{mark} Hydration     {:>5.1} / {:.0}",
                vitals.hydration, needs.hydration.most
            ),
            Row::Energy => writeln!(
                out,
                "{mark} Energy        {:>5.1} / {:.0}",
                vitals.energy, needs.energy.most
            ),
            Row::Stamina => writeln!(
                out,
                "{mark} Stamina       {:>5.1} / {:.0}{}",
                vitals.stamina,
                pool,
                if vitals.spent { "   spent" } else { "" }
            ),
            Row::Ballast => writeln!(out, "{mark} Extra load    {:.0} kg", ballast.0),
        };
    }
    let _ = writeln!(
        out,
        "Load {:.1} kg: {}   soft {:.0} kg, hard {:.0} kg",
        burden.weight,
        burden.band.label(),
        burden.soft,
        burden.hard
    );
    let _ = writeln!(
        out,
        "  speed x{:.2}   walk x{:.2}   sprint x{:.2}   jump x{:.2}",
        limits.speed, limits.walk, limits.sprint, limits.jump
    );
    let _ = writeln!(
        out,
        "  may sprint {}   may jump {}",
        yes(limits.can_sprint),
        yes(limits.can_jump)
    );
    let _ = writeln!(
        out,
        "  stamina recovery x{:.2} by load, x{:.2} by effects",
        burden.recovery, boosts.recovery
    );
    let _ = writeln!(
        out,
        "  sprint drain x{:.2}   walking drains {:.1}/s",
        burden.sprint_drain, burden.walk_drain
    );
    let _ = writeln!(
        out,
        "  stamina pool {:+.0}   weight limits {:+.0} kg",
        boosts.pool, boosts.limits
    );
    if let Some(using) = using.0 {
        let _ = writeln!(
            out,
            "Using an item: {:.1} of {:.1} s",
            using.done, using.seconds
        );
    }
    out.push_str("Active effects\n");
    for active in &effects.0 {
        let from = &defs.get(active.from).label;
        let what = match active.what {
            What::Lasting(what) => lasting(what),
            What::Change { hydration, energy } => {
                format!("hydration {hydration:+.0}, energy {energy:+.0}")
            }
        };
        let _ = if active.wait > 0.0 {
            writeln!(out, "  {from}: {what}, in {:.0} s", active.wait)
        } else {
            writeln!(out, "  {from}: {what}, {:.0} s left", active.left)
        };
    }
    if effects.0.is_empty() {
        out.push_str("  none\n");
    }
    if text.0 != out {
        text.0 = out;
    }
}
