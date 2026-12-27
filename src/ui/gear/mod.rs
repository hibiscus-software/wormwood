/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Gear screen (`docs/ui/gear/`): what the player wears and carries
//! and what lies within reach, over a world that keeps running.
//!
//! The inventory key opens and closes it; Esc closes it. While it is open
//! the pointer is free, the HUD is put away and the screen is painted
//! each frame on its [`canvas`] from the inventory as it is: this module
//! keeps no copy of what is where.

pub mod canvas;
mod hand;
mod inspect;
pub mod layout;
mod menu;
pub mod modding;
pub mod thumbs;
mod windows;

use bevy::{
    asset::RenderAssetUsages,
    input::mouse::{AccumulatedMouseScroll, MouseScrollUnit},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    window::PrimaryWindow,
};

use crate::{
    app::{AppState, PauseState},
    character::health::{Health, HealthRules},
    input::{Actions, KeyBindings, PointerFree},
    inventory::{
        Definitions, Items,
        actions::{ActionId, commit},
        ammo::{self, Work},
        instance::{Holder, ItemId},
        placement::apply_plan,
        storage::{Ground, View, quick},
    },
    player::{
        Player,
        interact::{OpenGear, PLAYER_HOLDER},
        rounds::{HandleRounds, Handling},
        vitals::{
            VitalsRules,
            load::Burden,
            needs::Vitals,
            using::{UseItem, UseSaid},
        },
    },
    ui::{
        hud::{HudHidden, status::HudStatus},
        menus::settings::key_name,
    },
};
use canvas::{Canvas, Layer};
use layout::{Geometry, Scroll, TileLook, inside};
use thumbs::Thumbs;

/// Pixels a notch of the wheel is worth where the device reports pixels.
const WHEEL_NOTCH: f32 = 40.0;

/// The Gear screen.
#[derive(Resource, Default)]
pub struct Gear {
    pub open: bool,
    scroll: Scroll,
    /// Where everything was drawn last.
    geometry: Geometry,
    /// The pointer's selection and what it holds.
    hand: hand::Hand,
    /// The item menu, when one is open.
    menu: Option<menu::Menu>,
    /// The question before a loaded pack is dropped.
    confirm: Option<menu::Confirm>,
    /// The open inspectors, front last. They are in front of the
    /// contents windows.
    inspectors: Vec<inspect::Inspector>,
    /// The open contents windows, front last.
    bags: Vec<windows::Bag>,
    /// The cargo's window was there when the screen was last worked: one
    /// that has gone since was closed by hand (`windows::sync_cargo`).
    cargo_shown: bool,
    /// The window held by its title bar, and where on it.
    moving: Option<(ItemId, Vec2)>,
    /// The item the menu or the inspector asked to have used.
    use_asked: Option<ItemId>,
    /// Rounds to be loaded or unloaded, or the job to be stopped, that
    /// the player's systems have not been asked for yet.
    rounds_asked: Option<Option<Work>>,
    /// The Modding window, when it is open: one at a time, in front of
    /// the contents windows. While it is open the screen under it is
    /// not worked; an inspector opened from it is in front of it.
    modding: Option<modding::Modding>,
    /// What the Modding window has to tell (`weapon::modding`).
    news: Vec<modding::News>,
}

/// The figures the screen shows that are not the inventory's own: the
/// vitals (now, and their most) and the load. Whoever owns them keeps
/// them current.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct Figures {
    pub health: (f32, f32),
    pub hydration: (f32, f32),
    pub energy: (f32, f32),
    /// The soft limit of the carried weight, kg.
    pub limit: f32,
}

impl Default for Figures {
    fn default() -> Self {
        Self {
            health: (0.0, 0.0),
            hydration: (0.0, 0.0),
            energy: (0.0, 0.0),
            limit: 0.0,
        }
    }
}

/// What the pointer and the keys are doing on the screen this frame.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct GearInput {
    /// The pointer on the canvas, when it is over the window.
    pub pointer: Option<Vec2>,
    /// The left button: held, just pressed, just let go, and pressed for
    /// the second time in a moment.
    pub left: bool,
    pub left_pressed: bool,
    pub left_released: bool,
    pub double: bool,
    pub right_pressed: bool,
    /// Ctrl or Shift is held.
    pub ctrl: bool,
    pub shift: bool,
    /// The rotate key was pressed.
    pub rotate: bool,
    /// The wheel, in notches: up is positive.
    pub wheel: f32,
    /// The keys that work a menu.
    pub up: bool,
    pub down: bool,
    pub accept: bool,
    /// The keys of the Modding window: Tab from slot to slot, Space to
    /// choose as Enter does, 0 to see the weapon side-on again.
    pub tab: bool,
    pub space: bool,
    pub zero: bool,
}

/// Set by a debug tool that works the screen itself (`debug::gear`):
/// what it says is taken in place of the devices.
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct GearPuppet(pub Option<GearInput>);

/// Pictures the screen draws itself.
#[derive(Resource)]
struct GearAssets {
    /// The hatching of a slot that holds nothing.
    hatch: Handle<Image>,
    /// The glyphs of actions and windows.
    icons: menu::Icons,
    /// The marks of health, hydration and energy.
    vitals: [Handle<Image>; 3],
}

/// The order of the screen's work in a frame.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GearSystems {
    /// Opens and closes; takes Esc before the pause menu does.
    Toggle,
    /// The pointer and the keys act on what was drawn last.
    Act,
    /// Paints the screen as the inventory now is.
    Paint,
}

pub struct GearPlugin;

impl Plugin for GearPlugin {
    fn build(&self, app: &mut App) {
        canvas::build(app);
        thumbs::build(app);
        inspect::build(app);
        modding::build(app);
        app.add_systems(
            Update,
            figures
                .before(GearSystems::Paint)
                .run_if(in_state(AppState::InGame)),
        );
        app.init_resource::<Gear>()
            .init_resource::<GearInput>()
            .init_resource::<GearPuppet>()
            .init_resource::<Figures>()
            .add_systems(Startup, make_assets)
            .configure_sets(
                Update,
                (GearSystems::Toggle, GearSystems::Act, GearSystems::Paint)
                    .chain()
                    .run_if(in_state(AppState::InGame)),
            )
            .add_systems(
                Update,
                (
                    toggle
                        .in_set(GearSystems::Toggle)
                        .before(crate::ui::menus::handle_escape),
                    (read_input, wheel, act)
                        .chain()
                        .in_set(GearSystems::Act)
                        .run_if(is_open),
                    using.in_set(GearSystems::Act).after(act),
                    (paint, canvas::show).chain().in_set(GearSystems::Paint),
                ),
            );
    }
}

pub fn is_open(gear: Res<Gear>) -> bool {
    gear.open
}

/// The hatching: light diagonal lines, nine pixels apart.
fn make_assets(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    asset_server: Res<AssetServer>,
) {
    const SIZE: usize = 36;
    const PITCH: f32 = 9.0;
    let mut data = Vec::with_capacity(SIZE * SIZE * 4);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let across = (x as f32 - y as f32).rem_euclid(PITCH);
            let off = across.min(PITCH - across) * std::f32::consts::FRAC_1_SQRT_2;
            let cover = (1.5 - off).clamp(0.0, 1.0);
            data.extend_from_slice(&[0x36, 0x3b, 0x3a, (cover * 0.52 * 255.0) as u8]);
        }
    }
    let image = Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    commands.insert_resource(GearAssets {
        hatch: images.add(image),
        icons: menu::ICON_NAMES
            .into_iter()
            .map(|name| {
                let path = format!("ui/textures/icons/gear_{name}.png");
                (name, asset_server.load(path))
            })
            .collect(),
        vitals: ["health", "hydration", "energy"]
            .map(|name| asset_server.load(format!("ui/textures/icons/vital_{name}.png"))),
    });
}

/// Opens and closes the screen.
#[allow(clippy::too_many_arguments)]
fn toggle(
    actions: Res<Actions>,
    bindings: Res<KeyBindings>,
    pause: Option<Res<State<PauseState>>>,
    mut asked: MessageReader<OpenGear>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut gear: ResMut<Gear>,
    mut pointer: ResMut<PointerFree>,
    mut hud: ResMut<HudHidden>,
    mut canvas: ResMut<Canvas>,
    items: Option<ResMut<Items>>,
) {
    let paused = pause.is_some_and(|state| *state.get() == PauseState::Paused);
    let mut open = gear.open;
    if !paused {
        if asked.read().count() > 0 {
            open = true;
        }
        // In the Modding window Tab goes from slot to slot: where it is
        // also the inventory key it does not shut the screen there.
        let tabbing = gear.modding.is_some() && bindings.inventory == KeyCode::Tab;
        if actions.toggle_inventory && !tabbing {
            open = !open;
        }
        if open && keys.just_pressed(KeyCode::Escape) {
            // Esc goes no further than this screen: it lets go of what
            // the pointer holds, then of the selection, then closes.
            keys.clear_just_pressed(KeyCode::Escape);
            open = gear.escape();
        }
    }
    if open != gear.open {
        gear.open = open;
        if !open {
            // Closing the screen stops rounds going into a magazine.
            gear.rounds_asked = Some(None);
            canvas.clear();
            gear.hand.reset();
            gear.menu = None;
            gear.confirm = None;
            gear.inspectors.clear();
            gear.bags.clear();
            gear.cargo_shown = false;
            // The screen shut is the cargo shut.
            if let Some(mut items) = items
                && items.store_open_to(PLAYER_HOLDER).is_some()
            {
                items.close_store(PLAYER_HOLDER, None);
            }
            gear.moving = None;
            if let Some(modding) = gear.modding.take() {
                gear.news.push(modding::News::Closed(modding.root));
            }
        }
    }
    if pointer.0 != open {
        pointer.0 = open;
    }
    if hud.0 != open {
        hud.0 = open;
    }
}

/// Two presses within this long, this near each other, are a double
/// click: seconds and canvas pixels.
const DOUBLE_CLICK_S: f32 = 0.35;
const DOUBLE_CLICK_PX: f32 = 6.0;

/// Reads the pointer and the keys.
#[allow(clippy::too_many_arguments)]
fn read_input(
    window: Single<&Window, With<PrimaryWindow>>,
    scale: Res<UiScale>,
    time: Res<Time<Real>>,
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    scroll: Res<AccumulatedMouseScroll>,
    bindings: Res<KeyBindings>,
    puppet: Res<GearPuppet>,
    mut input: ResMut<GearInput>,
    mut last_press: Local<Option<(f32, Vec2)>>,
) {
    if let Some(puppet) = puppet.0 {
        *input = puppet;
        return;
    }
    let pointer = window
        .cursor_position()
        .map(|at| canvas::on_canvas(&window, scale.0, at));
    let left_pressed = mouse.just_pressed(MouseButton::Left);
    let now = time.elapsed_secs();
    let mut double = false;
    if left_pressed && let Some(at) = pointer {
        double = last_press.is_some_and(|(then, there)| {
            now - then <= DOUBLE_CLICK_S && there.distance(at) <= DOUBLE_CLICK_PX
        });
        *last_press = (!double).then_some((now, at));
    }
    *input = GearInput {
        pointer,
        left: mouse.pressed(MouseButton::Left),
        left_pressed,
        left_released: mouse.just_released(MouseButton::Left),
        double,
        right_pressed: mouse.just_pressed(MouseButton::Right),
        ctrl: keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]),
        shift: keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]),
        rotate: keys.just_pressed(bindings.rotate_item),
        wheel: match scroll.unit {
            MouseScrollUnit::Line => scroll.delta.y,
            MouseScrollUnit::Pixel => scroll.delta.y / WHEEL_NOTCH,
        },
        up: keys.just_pressed(KeyCode::ArrowUp),
        down: keys.just_pressed(KeyCode::ArrowDown),
        accept: keys.just_pressed(KeyCode::Enter),
        tab: keys.just_pressed(KeyCode::Tab),
        space: keys.just_pressed(KeyCode::Space),
        zero: keys.any_just_pressed([KeyCode::Digit0, KeyCode::Numpad0]),
    };
}

/// Keeps the screen's figures those of the player's condition.
fn figures(
    rules: Res<HealthRules>,
    needs: Res<VitalsRules>,
    player: Single<(&Health, &Vitals, &Burden), With<Player>>,
    mut figures: ResMut<Figures>,
) {
    let (health, vitals, burden) = *player;
    let now = Figures {
        health: (health.total(), rules.most_in_all()),
        hydration: (vitals.hydration, needs.hydration.most),
        energy: (vitals.energy, needs.energy.most),
        limit: burden.soft,
    };
    if *figures != now {
        *figures = now;
    }
}

/// The wheel scrolls the grid under the pointer.
fn wheel(input: Res<GearInput>, mut gear: ResMut<Gear>) {
    let (Some(pointer), true) = (input.pointer, input.wheel != 0.0) else {
        return;
    };
    let gear = &mut *gear;
    // Under the Modding window nothing scrolls: the wheel is its own.
    if gear.modding.is_some()
        || gear.geometry.window_at(pointer).is_some()
        || inspect::at(&gear.inspectors, pointer).is_some()
    {
        return;
    }
    let over = gear.geometry.areas.iter().find(|area| {
        let [x, y, _, h] = area.at;
        pointer.x >= x - 6.0 && pointer.x < area.bar_x + 9.0 && pointer.y >= y && pointer.y < y + h
    });
    if let Some(area) = over {
        let at = gear.scroll.of(area.key);
        *at = (*at - input.wheel * area.step).clamp(0.0, area.max);
    }
}

impl Gear {
    /// The middle of an item's tile as it was last drawn: in a grid or on
    /// the mount, not in a contents window or on a Quick Use key. For
    /// scripts, which cannot know where the ground's items came to lie.
    pub fn tile_middle(&self, id: ItemId) -> Option<Vec2> {
        self.geometry
            .tiles
            .iter()
            .find(|tile| {
                tile.id == id
                    && tile.window.is_none()
                    && !matches!(tile.kind, layout::TileKind::Quick(_))
            })
            .map(|tile| Vec2::new(tile.at[0] + tile.at[2] / 2.0, tile.at[1] + tile.at[3] / 2.0))
    }

    /// Esc: puts away the topmost thing. A drag is let go of, then the
    /// question, the menu and the selection. Says whether there was
    /// anything; if not, the screen closes.
    fn escape(&mut self) -> bool {
        self.hand.cancel_drag()
            || self.confirm.take().is_some()
            || self.menu.take().is_some()
            // An inspector open over the Modding window, then its list,
            // then the window itself.
            || self.inspectors.pop().is_some()
            || self.modding.as_mut().is_some_and(modding::Modding::escape)
            || self.close_modding()
            || self.hand.clear_selection()
            || self.bags.pop().is_some()
    }
}

impl Gear {
    /// Opens the Modding window on something parts are fitted to. The
    /// inspectors go: it is the one window in front.
    fn open_modding(&mut self, view: &View, id: ItemId) {
        let Some(opened) = modding::Modding::open(view, id) else {
            return;
        };
        self.close_modding();
        self.hand.cancel_drag();
        self.hand.clear_selection();
        self.inspectors.clear();
        self.menu = None;
        self.news.push(modding::News::Opened(id));
        self.modding = Some(opened);
    }

    /// Shuts the Modding window. Says whether it was open.
    fn close_modding(&mut self) -> bool {
        match self.modding.take() {
            Some(modding) => {
                self.news.push(modding::News::Closed(modding.root));
                true
            }
            None => false,
        }
    }
}

/// Passes on what is to be used: what the menu or the inspector asked
/// for, and a Quick Use key's item. In play the key uses its item; with
/// the screen open it inspects it. What the player's systems say of a use
/// is told here while the screen is open (the HUD tells it in play).
#[allow(clippy::too_many_arguments)]
fn using(
    time: Res<Time<Real>>,
    actions: Res<Actions>,
    items: Res<Items>,
    holder: Single<&Holder, With<Player>>,
    mut gear: ResMut<Gear>,
    mut ask: MessageWriter<UseItem>,
    mut handle: MessageWriter<HandleRounds>,
    mut said: MessageReader<UseSaid>,
    handling: Single<&Handling, With<Player>>,
) {
    let linked = actions
        .quick_use
        .and_then(|slot| items.quick(**holder, slot));
    if gear.use_asked.is_none()
        && gear.rounds_asked.is_none()
        && linked.is_none()
        && said.is_empty()
        && handling.0.is_none()
    {
        return;
    }
    let gear = &mut *gear;
    // Rounds on their way into a magazine or out of it: how far along.
    if let (Some(job), true) = (handling.0, gear.open) {
        let what = match job.work {
            Work::Load { .. } => "Loading",
            Work::Unload { .. } => "Unloading",
        };
        let percent = (job.progress() * 100.0).round();
        gear.hand.tell(
            format!(
                "{what}   /   {} of {}   /   {percent} %",
                job.moved, job.total
            ),
            time.elapsed_secs(),
        );
    }
    if let Some(work) = gear.rounds_asked.take() {
        handle.write(HandleRounds(work));
    }
    if let Some(id) = gear.use_asked.take() {
        ask.write(UseItem(id));
    }
    if let Some(id) = linked {
        if !gear.open {
            ask.write(UseItem(id));
        } else if gear.menu.is_none()
            && gear.confirm.is_none()
            && gear.modding.is_none()
            && !gear.hand.dragging()
        {
            inspect::open(&mut gear.inspectors, id);
        }
    }
    for UseSaid { text, .. } in said.read() {
        if gear.open {
            gear.hand.tell(text.clone(), time.elapsed_secs());
        }
    }
}

/// Does an action of the menu.
fn perform(gear: &mut Gear, reach: &mut hand::Reach, id: ItemId, action: ActionId, now: f32) {
    let view = reach.view();
    let Some(item) = view.items.get(id).filter(|_| view.reach(id)) else {
        return;
    };
    let def = reach.defs.get(item.def);
    let name = def.full_name(item.finish);
    match action {
        // The inspector, the contents window and using come with their
        // own parts of the screen.
        ActionId::Open => {
            windows::open(&mut gear.bags, id);
            return;
        }
        ActionId::Inspect => {
            gear.hand.cancel_drag();
            inspect::open(&mut gear.inspectors, id);
            return;
        }
        ActionId::Modding => {
            gear.open_modding(&view, id);
            return;
        }
        // The player's own systems do the using and say what came of it.
        ActionId::Use => {
            gear.use_asked = Some(id);
            return;
        }
        // Loading takes time: the player's systems do it, a round at a
        // time, and say how far it got.
        ActionId::Load(at) => {
            if let Some((source, _)) = ammo::sources(&view, id).get(usize::from(at)) {
                gear.rounds_asked = Some(Some(Work::Load {
                    magazine: id,
                    source: *source,
                }));
            }
            return;
        }
        ActionId::Unload => {
            gear.rounds_asked = Some(Some(Work::Unload { magazine: id }));
            return;
        }
        ActionId::Drop if def.is_pack() && view.items.inside(id).next().is_some() => {
            gear.confirm = Some(menu::Confirm { id, plan: None });
            return;
        }
        _ => {}
    }
    drop_or_do(gear, reach, id, action, &name, now);
}

/// Commits an action and says what was done.
fn drop_or_do(
    gear: &mut Gear,
    reach: &mut hand::Reach,
    id: ItemId,
    action: ActionId,
    name: &str,
    now: f32,
) {
    gear.hand.clear_selection();
    let done = commit(
        reach.items,
        reach.defs,
        reach.ground,
        reach.holder,
        id,
        action,
    );
    if let Err(reject) = done {
        let why = match action {
            ActionId::Carry | ActionId::TakeRounds | ActionId::Split => reject.text(),
            _ => "No free space",
        };
        gear.hand.tell(why, now);
        return;
    }
    reach.changed = true;
    let said = match action {
        ActionId::Equip => {
            gear.scroll.pack = 0.0;
            "Equipped".to_owned()
        }
        ActionId::Drop => {
            // The Ground scrolls to where it landed.
            if let Some((_, y)) = reach.ground.cell(id) {
                let h = reach.items.footprint(reach.defs, id).1;
                let top = f32::from(y) * layout::CELL;
                let bottom = top + f32::from(h) * layout::CELL;
                let seen = gear
                    .geometry
                    .areas
                    .iter()
                    .find(|area| area.key == layout::AreaKey::Ground)
                    .map_or(0.0, |area| area.at[3]);
                if top < gear.scroll.ground || bottom > gear.scroll.ground + seen {
                    gear.scroll.ground = top;
                }
            }
            "Dropped".to_owned()
        }
        ActionId::Take => "Taken".to_owned(),
        ActionId::Carry => "Carried".to_owned(),
        ActionId::PutDown => "Put down".to_owned(),
        ActionId::ToPack => "Moved to backpack".to_owned(),
        ActionId::ToPockets => "Moved to pockets".to_owned(),
        ActionId::Shortcut => match reach.items.quick_slot_of(reach.holder, id) {
            Some(slot) => format!("Assigned to {}", quick::key_label(slot)),
            None => "Shortcut removed".to_owned(),
        },
        ActionId::Split => "Split".to_owned(),
        ActionId::OpenCarton => "Opened".to_owned(),
        ActionId::TakeRounds => "Rounds taken".to_owned(),
        ActionId::Pose
        | ActionId::Inspect
        | ActionId::Open
        | ActionId::Use
        | ActionId::Modding
        | ActionId::Load(_)
        | ActionId::Unload => {
            return;
        }
    };
    gear.hand.tell(format!("{said}   /   {name}"), now);
}

/// The pointer and the keys: on the question if one is asked, else on
/// the menu if one is open, else on the items.
fn act(
    time: Res<Time<Real>>,
    input: Res<GearInput>,
    mut gear: ResMut<Gear>,
    mut items: ResMut<Items>,
    defs: Res<Definitions>,
    player: Single<(&Holder, &mut Ground), With<Player>>,
) {
    let gear = &mut *gear;
    let now = time.elapsed_secs();
    let (holder, mut ground) = player.into_inner();
    // Nothing is marked changed unless something is moved.
    let mut reach = hand::Reach {
        items: items.bypass_change_detection(),
        defs: &defs,
        ground: ground.bypass_change_detection(),
        holder: *holder,
        changed: false,
    };
    work(gear, &input, &mut reach, now);
    if reach.changed {
        items.set_changed();
        ground.set_changed();
    }
}

fn work(gear: &mut Gear, input: &GearInput, reach: &mut hand::Reach, now: f32) {
    {
        // A window goes when its pack is out of reach.
        let view = reach.view();
        gear.bags
            .retain(|bag| bag.id == windows::CARGO || (view.reach(bag.id) && view.is_pack(bag.id)));
    }
    // The cargo's window is there while a store is open to the holder;
    // closed by hand, it shuts the store. A store shut on the holder
    // says why.
    let open = reach.items.store_open_to(reach.holder).is_some();
    if windows::sync_cargo(&mut gear.bags, open, gear.cargo_shown) {
        reach.items.close_store(reach.holder, None);
        reach.changed = true;
    }
    gear.cargo_shown = gear.bags.iter().any(|bag| bag.id == windows::CARGO);
    for why in reach.items.take_shut_on(reach.holder) {
        gear.hand.tell(why, now);
    }
    if let Some(confirm) = gear.confirm.clone() {
        match confirm.act(&reach.view(), input) {
            Some(true) => {
                gear.confirm = None;
                match &confirm.plan {
                    Some(plan) => {
                        let done =
                            apply_plan(reach.items, reach.defs, reach.ground, reach.holder, plan);
                        match done {
                            Ok(()) => reach.changed = true,
                            Err(_) => gear.hand.tell("Placement changed", now),
                        }
                    }
                    None => {
                        let name = reach
                            .items
                            .get(confirm.id)
                            .map(|item| reach.defs.get(item.def).full_name(item.finish));
                        if let Some(name) = name {
                            drop_or_do(gear, reach, confirm.id, ActionId::Drop, &name, now);
                        }
                    }
                }
            }
            Some(false) => gear.confirm = None,
            None => {}
        }
        return;
    }

    if let Some(open) = &mut gear.menu {
        let (chosen, keep) = open.act(&reach.view(), input);
        if !keep || input.right_pressed {
            gear.menu = None;
        }
        match chosen {
            menu::Chosen::Action(id, action) => {
                perform(gear, reach, id, action, now);
                return;
            }
            menu::Chosen::Swallowed => return,
            menu::Chosen::Nothing => {}
        }
        if !input.right_pressed {
            return;
        }
    }

    // The Modding window is the one thing worked while it is open, but
    // for an inspector opened from it, which is in front of it.
    if gear.modding.is_some() {
        let (asked, took) = inspect::act(&mut gear.inspectors, &reach.view(), input);
        if asked.is_some() || took {
            // What an inspector of a fitted part can do is look.
            return;
        }
        let open: Vec<ItemId> = gear.bags.iter().map(|bag| bag.id).collect();
        let mut news = std::mem::take(&mut gear.news);
        let asked = gear
            .modding
            .as_mut()
            .map_or(modding::Asked::Close, |modding| {
                modding.act(input, reach, &open, &mut news)
            });
        gear.news = news;
        match asked {
            modding::Asked::Nothing => {}
            modding::Asked::Close => {
                gear.close_modding();
            }
            modding::Asked::Inspect => {
                if let Some(modding) = gear.modding.take() {
                    gear.news.push(modding::News::Closed(modding.root));
                    inspect::open(&mut gear.inspectors, modding.root);
                }
            }
            modding::Asked::InspectPart(part) => inspect::open(&mut gear.inspectors, part),
        }
        return;
    }

    // The inspectors are windows in front of everything but a menu: a
    // press on one is its own, and it stays open whatever is done under
    // or beside it. Each goes when its item is out of reach.
    if gear.hand.dragging() {
        // Something let go of over one goes back where it was, not into
        // what the inspector hides.
        if input.left_released
            && input
                .pointer
                .is_some_and(|at| inspect::at(&gear.inspectors, at).is_some())
        {
            gear.hand.cancel_drag();
            return;
        }
    } else if gear.moving.is_none() {
        let (asked, took) = inspect::act(&mut gear.inspectors, &reach.view(), input);
        if let Some((id, action)) = asked {
            perform(gear, reach, id, action, now);
        }
        if took {
            return;
        }
    }

    if input.right_pressed {
        // A right click lets go of what is held, or opens the menu of
        // what it is on.
        if gear.hand.cancel_drag() {
            return;
        }
        let view = reach.view();
        let pointer = input.pointer.unwrap_or(gear.hand.pointer());
        let on = hand::tile_at(&gear.geometry, pointer).map(|tile| tile.id);
        gear.menu = on.and_then(|id| menu::Menu::open(&view, id, pointer));
        if gear.menu.is_some() {
            gear.hand.clear_selection();
        }
        return;
    }

    if input.double
        && let Some(pointer) = input.pointer
        && let Some(id) = hand::tile_at(&gear.geometry, pointer).map(|tile| tile.id)
        && reach.view().reach(id)
    {
        perform(gear, reach, id, ActionId::Inspect, now);
        return;
    }

    // A window held by its title bar follows the pointer.
    if let Some((id, grab)) = gear.moving {
        match (input.left, input.pointer) {
            (true, Some(pointer)) => {
                if let Some(bag) = gear.bags.iter_mut().find(|bag| bag.id == id) {
                    bag.at = pointer - grab;
                }
            }
            (true, None) => {}
            (false, _) => gear.moving = None,
        }
        return;
    }
    if input.left_pressed
        && let Some(pointer) = input.pointer
        && let Some(id) = gear.geometry.window_at(pointer)
        && let Some(frame) = gear.geometry.frames.iter().find(|f| f.id == id).cloned()
    {
        // A press on a window brings it to the front.
        windows::open(&mut gear.bags, id);
        if inside(frame.close, pointer) {
            gear.bags.retain(|bag| bag.id != id);
            return;
        }
        let button = frame.buttons.iter().find(|(_, at, _)| inside(*at, pointer));
        if let Some((action, _, blocked)) = button {
            if !blocked {
                perform(gear, reach, id, *action, now);
            }
            return;
        }
        if inside(frame.title, pointer) {
            gear.moving = Some((id, pointer - Vec2::new(frame.at[0], frame.at[1])));
            return;
        }
    }

    match hand::act(
        &mut gear.hand,
        input,
        &gear.geometry,
        &mut gear.scroll,
        reach,
        now,
    ) {
        hand::Outcome::Close => gear.open = false,
        hand::Outcome::ConfirmDrop(id, plan) => {
            gear.confirm = Some(menu::Confirm {
                id,
                plan: Some(plan),
            });
        }
        hand::Outcome::Load(magazine, source) => {
            gear.rounds_asked = Some(Some(Work::Load { magazine, source }));
        }
        hand::Outcome::Nothing => {}
    }
}

/// Paints the screen.
#[allow(clippy::too_many_arguments)]
fn paint(
    mut gear: ResMut<Gear>,
    mut canvas: ResMut<Canvas>,
    (items, defs, recoil, wear): (
        Res<Items>,
        Res<Definitions>,
        Res<crate::weapon::recoil::RecoilTuning>,
        Res<crate::weapon::wear::WearTuning>,
    ),
    (figures, status, bindings): (Res<Figures>, Res<HudStatus>, Res<KeyBindings>),
    (thumbs, assets, input): (Res<Thumbs>, Res<GearAssets>, Res<GearInput>),
    (viewer, stage): (Res<inspect::Viewer>, Res<modding::view::Stage>),
    player: Single<(&Holder, &Ground), With<Player>>,
) {
    if !gear.open {
        canvas.clear();
        return;
    }
    let gear = &mut *gear;
    let (holder, ground) = *player;
    let view = View {
        items: &items,
        defs: &defs,
        ground,
        holder: *holder,
    };
    let scene = layout::Scene {
        view: &view,
        figures: &figures,
        weight: items.carried_weight(&defs, *holder),
        hatch: &assets.hatch,
        vital_icons: [&assets.vitals[0], &assets.vitals[1], &assets.vitals[2]],
        clock: status.clock(),
        close_key: key_name(bindings.inventory).to_uppercase(),
        rotate_key: key_name(bindings.rotate_item).to_uppercase(),
        pointer: input.pointer,
    };
    let mut panel = canvas.paint(Layer::Panel);
    gear.geometry = layout::draw(&mut panel, &scene, &mut gear.scroll);
    windows::place(&view, &mut gear.bags, &mut gear.geometry);
    let mut painter = canvas.paint(Layer::Items);
    let hand = &gear.hand;
    let busy = hand.dragging()
        || gear.modding.is_some()
        || gear.menu.is_some()
        || gear.confirm.is_some()
        || input
            .pointer
            .is_some_and(|at| inspect::at(&gear.inspectors, at).is_some());
    let under = (!busy)
        .then_some(input.pointer)
        .flatten()
        .and_then(|pointer| hand::tile_at(&gear.geometry, pointer))
        .map(|tile| tile.id);
    let menu_on = gear.menu.as_ref().map(|menu| menu.id);
    let look = |tile: &layout::Tile| {
        let quick = matches!(tile.kind, layout::TileKind::Quick(_));
        if hand.lifted(tile.id) && !quick {
            TileLook::Lifted
        } else if hand.selected.contains(&tile.id) && !quick {
            TileLook::Chosen
        } else if under == Some(tile.id) || menu_on == Some(tile.id) {
            TileLook::Lit
        } else {
            TileLook::Plain
        }
    };
    for tile in gear.geometry.tiles.iter().filter(|t| t.window.is_none()) {
        layout::tile(&mut painter, &view, &thumbs, tile, look(tile));
    }
    let mut frames = canvas.paint(Layer::Windows);
    windows::paint(
        &mut frames,
        &view,
        &thumbs,
        &assets.icons,
        &gear.geometry,
        input.pointer,
        look,
    );
    let mut window = canvas.paint(Layer::Modding);
    if let Some(modding) = &gear.modding {
        // An inspector over it has the pointer where it covers it.
        let pointer = input
            .pointer
            .filter(|at| gear.confirm.is_none() && inspect::at(&gear.inspectors, *at).is_none());
        let picture = stage.picture(modding.root);
        modding.paint(
            &mut window,
            &view,
            (&thumbs, &assets.icons),
            (&recoil, &wear),
            picture,
            pointer,
        );
    }
    let mut over = canvas.paint(Layer::Inspector);
    // Back to front; only the front one under the pointer answers it.
    let pointed = input
        .pointer
        .filter(|_| gear.confirm.is_none() && gear.menu.is_none() && !hand.dragging())
        .and_then(|at| inspect::at(&gear.inspectors, at))
        .map(|inspector| inspector.id);
    for inspector in &gear.inspectors {
        let pointer = input.pointer.filter(|_| pointed == Some(inspector.id));
        let picture = viewer.picture(inspector);
        inspector.paint(&mut over, &view, &assets.icons, picture, pointer);
    }
    let mut float = canvas.paint(Layer::Float);
    hand::paint(&mut float, hand, &view, &gear.geometry, &thumbs);
    if let (Some(id), Some(pointer)) = (under, input.pointer)
        && let Some(item) = view.items.get(id)
    {
        let name = view.defs.get(item.def).full_name(item.finish);
        let weight = view.items.loaded_weight(view.defs, id);
        menu::tip(&mut float, &format!("{name}   ·   {weight:.2} kg"), pointer);
    }
    if let Some(menu) = &gear.menu {
        menu.paint(&mut float, &view, &assets.icons);
    }
    if let Some(confirm) = &gear.confirm {
        confirm.paint(&mut float, &view, &assets.icons, input.pointer);
    }
}
