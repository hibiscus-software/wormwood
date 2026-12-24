/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Modding window worked with no screen: the game's own rifle and
//! data, the window's own input, and what it leaves in the inventory.

use super::{
    super::{GearInput, hand::Reach},
    floating::{self, Seen},
    view::{self, Frame},
    *,
};
use crate::{
    inventory::{
        Definitions, Items,
        fitting::{Builds, assemble, parts},
        instance::{Holder, Location},
        storage::{Grid, Ground},
    },
    render::studio,
};

const WHO: Holder = Holder(0);
const PWS: &str = "MOD_MUZZLE_PWS_FRC_TRIAD";
const FOREGRIP: &str = "MOD_FGRIP_BCM_MOD_3_MLOK_BLK";
const POLONIUM: &str = "MOD_SUPP_OCL_POLONIUM";

struct Bench {
    defs: Definitions,
    items: Items,
    ground: Ground,
    rifle: ItemId,
    news: Vec<News>,
}

impl Bench {
    /// The default rifle on the ground, or the full one.
    fn new(build: &str) -> Self {
        let defs = Definitions::from_repository();
        let builds = Builds::from_repository(&defs);
        let build = builds.0.iter().find(|b| b.name == build).unwrap();
        let mut items = Items::default();
        let mut ground = Ground::default();
        let rifle = assemble(&mut items, &defs, build, Location::World);
        assert!(ground.admit(&items, &defs, rifle));
        Self {
            defs,
            items,
            ground,
            rifle,
            news: Vec::new(),
        }
    }

    fn view(&self) -> View<'_> {
        View {
            items: &self.items,
            defs: &self.defs,
            ground: &self.ground,
            holder: WHO,
        }
    }

    fn make(&mut self, id: &str) -> ItemId {
        let def = self.defs.find(id).unwrap();
        let made = self.items.create(&self.defs, def, 0, Location::World);
        assert!(self.ground.admit(&self.items, &self.defs, made));
        made
    }

    fn open(&self) -> Modding {
        Modding::open(&self.view(), self.rifle).expect("the rifle is in reach")
    }

    /// A frame of the window.
    fn step(&mut self, window: &mut Modding, input: GearInput) -> Asked {
        let mut reach = Reach {
            items: &mut self.items,
            defs: &self.defs,
            ground: &mut self.ground,
            holder: WHO,
            changed: false,
        };
        window.act(&input, &mut reach, &[], &mut self.news)
    }

    fn key(&mut self, window: &mut Modding, set: impl Fn(&mut GearInput)) -> Asked {
        let mut input = GearInput::default();
        set(&mut input);
        self.step(window, input)
    }

    fn tree(&self) -> Vec<ItemId> {
        parts(&self.items, &self.defs, self.rifle)
    }

    /// Everything and where it is.
    fn picture(&self) -> String {
        let items: Vec<String> = self
            .items
            .iter()
            .map(|item| format!("{:?} {:?} {:?}", item.id, item.loc, item.states))
            .collect();
        format!("{items:?} {:?}", self.ground)
    }
}

fn labels(window: &Modding) -> Vec<&str> {
    window
        .cells
        .iter()
        .map(|cell| cell.label.as_str())
        .collect()
}

fn cell<'a>(window: &'a Modding, label: &str) -> &'a Cell {
    window
        .cells
        .iter()
        .find(|cell| cell.label == label)
        .unwrap_or_else(|| panic!("no cell {label}"))
}

fn middle(rect: [f32; 4]) -> Vec2 {
    Vec2::new(rect[0] + rect[2] * 0.5, rect[1] + rect[3] * 0.5)
}

fn click(at: Vec2) -> GearInput {
    GearInput {
        pointer: Some(at),
        left: true,
        left_pressed: true,
        ..default()
    }
}

fn point_at(at: Vec2) -> GearInput {
    GearInput {
        pointer: Some(at),
        ..default()
    }
}

/// Where the studio's camera draws a point of the weapon, in the view's
/// plane: the weapon put on its stand as the window puts it, seen by an
/// orthographic camera looking down -Z at the stand, and the README's
/// `x = (ndc.x + 1) × 489`, `y = (1 − ndc.y) × 326`.
fn through_the_camera(frame: &Frame, point: Vec3) -> Vec2 {
    let on_stand = frame.place().transform_point(point) - studio::stand(view::STAND);
    let size = frame.size();
    let ndc = Vec2::new(on_stand.x / (size.x * 0.5), on_stand.y / (size.y * 0.5));
    Vec2::new((ndc.x + 1.0) * 489.0, (1.0 - ndc.y) * 326.0)
}

/// The slots are the README's thirteen, in the one order the keys go
/// through them; an empty slot's children are not there.
#[test]
fn the_cells_are_the_slots_in_tab_order() {
    let bench = Bench::new("BRN-180 full");
    let window = bench.open();
    assert_eq!(
        labels(&window),
        [
            "Stock",
            "Adapter",
            "Rear sight",
            "Upper",
            "Handguard",
            "Front sight",
            "Muzzle",
            "Butt pad",
            "Pistol grip",
            "Magazine",
            "Foregrip",
            "Barrel",
            "Suppressor"
        ]
    );
    assert!(window.cells.iter().all(|cell| cell.part.is_some()));
    // The default has no foregrip and no suppressor: their cells are
    // there and empty, neither required.
    let bench = Bench::new("BRN-180 default");
    let window = bench.open();
    assert_eq!(window.cells.len(), 13);
    for label in ["Foregrip", "Suppressor"] {
        let cell = cell(&window, label);
        assert!(cell.part.is_none() && !cell.required, "{label}");
    }
    assert!(cell(&window, "Barrel").required);
}

/// Side-on the muzzle is to the left, every point is on the near side
/// and in view, and the cells above the weapon are those of the README's
/// upper band. Seen from behind every point is on the far side.
#[test]
fn it_opens_side_on_with_the_muzzle_left() {
    let bench = Bench::new("BRN-180 full");
    let mut window = bench.open();
    let muzzle = cell(&window, "Suppressor").point;
    let butt = cell(&window, "Butt pad").point;
    assert!(muzzle.x < 250.0 && butt.x > 730.0, "{muzzle} {butt}");
    for cell in &window.cells {
        assert!(!cell.away, "{} is on the far side", cell.label);
        assert!(
            cell.point.x > 0.0
                && cell.point.x < floating::VIEW.x
                && cell.point.y > 0.0
                && cell.point.y < floating::VIEW.y,
            "{} points out of view: {}",
            cell.label,
            cell.point
        );
        let upper = [
            "Stock",
            "Adapter",
            "Rear sight",
            "Upper",
            "Handguard",
            "Front sight",
            "Muzzle",
        ]
        .contains(&cell.label.as_str());
        assert_eq!(cell.at.y < cell.point.y, upper, "{}", cell.label);
    }
    window.seen.yaw = std::f32::consts::PI;
    window.arrange(&bench.view());
    assert!(window.cells.iter().all(|cell| cell.away));
    assert!(cell(&window, "Suppressor").point.x > cell(&window, "Butt pad").point.x);
}

/// However the weapon is turned and enlarged, each line's end is where
/// the camera draws the slot's point, the cells are in the view, and no
/// two overlap.
#[test]
fn the_lines_stay_on_their_points() {
    use std::f32::consts::{FRAC_PI_2, PI};
    let bench = Bench::new("BRN-180 full");
    let mut window = bench.open();
    let view = bench.view();
    let spec = Spec::of(&bench.items, &bench.defs, bench.rifle);
    let places = spec.places(&bench.defs);
    for (name, yaw, pitch) in [
        ("side", 0.0, 0.0),
        ("three-quarter", 0.7, 0.25),
        ("end-on", FRAC_PI_2, 0.0),
        ("reverse", PI, 0.0),
        ("steep", 0.5, 1.3),
        ("steep from below", -2.2, -1.2),
    ] {
        for zoom in [0.5, 1.0, 3.0] {
            let what = format!("{name} at {zoom}");
            window.seen = Seen { yaw, pitch, zoom };
            window.arrange(&view);
            let (_, frame) = window.staged().expect("something is shown");
            assert_eq!(window.cells.len(), 13, "{what}");
            for (index, cell) in window.cells.iter().enumerate() {
                // The slot's point, found again from the data. The stand
                // is four kilometres down, where a float is good to a
                // fraction of a millimetre: under a pixel at three times
                // the size.
                let part = cell.part.expect("the full rifle has no empty slot");
                let at = spec
                    .parts
                    .iter()
                    .position(|p| p.item == Some(part))
                    .unwrap();
                let def = bench.defs.get(spec.parts[at].def);
                let anchor = &def.part.as_ref().unwrap().anchor;
                let (point, _) = view::anchor(&bench.defs, def, &places[at], anchor);
                let drawn = through_the_camera(frame, point);
                assert!(
                    drawn.distance(cell.point) < 1.0,
                    "{what}: {} points at {} and is drawn at {drawn}",
                    cell.label,
                    cell.point
                );
                // The line ends there while it is in view, and is cut at
                // the edge when it is not.
                let line = floating::leader(cell.at, cell.point);
                let in_view = cell.point.x >= 2.0
                    && cell.point.x <= floating::VIEW.x - 2.0
                    && cell.point.y >= 2.0
                    && cell.point.y <= floating::VIEW.y - 2.0;
                assert_eq!(line.inside, in_view, "{what}: {}", cell.label);
                if in_view {
                    assert_eq!(line.to, cell.point, "{what}: {}", cell.label);
                }
                assert!(
                    cell.at.x >= 54.0
                        && cell.at.x <= 924.0
                        && cell.at.y >= 63.0
                        && cell.at.y <= 584.0,
                    "{what}: {} is at {}",
                    cell.label,
                    cell.at
                );
                for other in &window.cells[index + 1..] {
                    let apart = (cell.at - other.at).abs();
                    assert!(
                        apart.x >= 92.0 || apart.y >= 101.0,
                        "{what}: {} and {} overlap",
                        cell.label,
                        other.label
                    );
                }
            }
        }
    }
}

/// An empty slot is pointed at on the part that has it, a filled one on
/// the part that fills it: the two are near each other, not the same.
#[test]
fn an_empty_slot_has_a_point_of_its_own() {
    let mut bench = Bench::new("BRN-180 default");
    let mut window = bench.open();
    let filled = cell(&window, "Muzzle").point;
    let (owner, slot) = cell(&window, "Muzzle").key;
    modding::commit(
        &mut bench.items,
        &bench.defs,
        &mut bench.ground,
        WHO,
        bench.rifle,
        Edit::Remove { owner, slot },
    )
    .unwrap();
    window.arrange(&bench.view());
    let empty = cell(&window, "Muzzle");
    assert!(empty.part.is_none());
    assert!(empty.point.distance(filled) < 60.0, "{}", empty.point);
    // With the muzzle device gone its suppressor slot is not shown.
    assert!(!labels(&window).contains(&"Suppressor"));
    assert_eq!(window.cells.len(), 12);
}

/// The keys: Tab goes through the slots in their order and back, Enter
/// opens the list of the one it is on, Down and Up go through every row,
/// Esc puts the list away, and 0 turns the weapon side-on again.
#[test]
fn the_keys_work_the_window() {
    let mut bench = Bench::new("BRN-180 default");
    let spare = bench.make(PWS);
    let mut window = bench.open();
    let before = bench.picture();

    bench.key(&mut window, |input| input.tab = true);
    assert_eq!(window.focus, Some(cell(&window, "Stock").key));
    bench.key(&mut window, |input| input.tab = true);
    assert_eq!(window.focus, Some(cell(&window, "Adapter").key));
    bench.key(&mut window, |input| {
        input.tab = true;
        input.shift = true;
    });
    bench.key(&mut window, |input| {
        input.tab = true;
        input.shift = true;
    });
    assert_eq!(window.focus, Some(cell(&window, "Suppressor").key));
    // On to the muzzle.
    for _ in 0..7 {
        bench.key(&mut window, |input| input.tab = true);
    }
    let muzzle = cell(&window, "Muzzle").key;
    assert_eq!(window.focus, Some(muzzle));

    bench.key(&mut window, |input| input.accept = true);
    let list = window.list.as_ref().expect("Enter opens the list");
    assert_eq!(list.key, muzzle);
    assert_eq!(list.rows.len(), 2);
    assert_eq!(list.rows[0].kind, RowKind::Remove);
    assert_eq!(list.rows[0].label, "Remove FRC Triad");
    assert_eq!(list.rows[1].kind, RowKind::Part(spare));
    assert_eq!(list.rows[1].from, "Ground");
    // The same part for the same part: nothing gained or lost.
    assert_eq!(list.rows[1].delta, Some((0.0, 0)));
    assert_eq!(list.lit, None);

    bench.key(&mut window, |input| input.down = true);
    assert_eq!(window.list.as_ref().unwrap().lit, Some(0));
    assert!(window.list.as_ref().unwrap().preview.is_some());
    assert_eq!(window.note, Some((PREVIEW.to_owned(), false)));
    bench.key(&mut window, |input| input.down = true);
    bench.key(&mut window, |input| input.down = true);
    assert_eq!(window.list.as_ref().unwrap().lit, Some(0), "it goes round");
    bench.key(&mut window, |input| input.up = true);
    assert_eq!(window.list.as_ref().unwrap().lit, Some(1));
    // All of that was looking: nothing has changed.
    assert_eq!(bench.picture(), before);
    assert!(bench.news.is_empty());

    assert!(window.escape(), "Esc puts the list away first");
    assert!(window.list.is_none() && window.note.is_none());
    assert!(!window.escape(), "and then the window is the screen's");
    assert_eq!(window.focus, Some(muzzle), "the slot keeps the keys");

    window.seen = Seen {
        yaw: 1.0,
        pitch: 0.4,
        zoom: 2.0,
    };
    bench.key(&mut window, |input| input.zero = true);
    assert_eq!(window.seen, Seen::HOME);
    assert_eq!(bench.picture(), before);
}

/// A row pointed at is tried on the weapon and the readouts and changes
/// nothing; clicked, it is fitted, the part that came off lies where the
/// new one lay, and the game is told.
#[test]
fn a_row_is_previewed_and_then_fitted() {
    let mut bench = Bench::new("BRN-180 default");
    let grid = Grid::Pocket(WHO, 1);
    let def = bench.defs.find(PWS).unwrap();
    let spare = bench
        .items
        .create(&bench.defs, def, 0, Location::Cell(grid, 0, 0));
    let mut window = bench.open();
    let fitted = cell(&window, "Muzzle").part.unwrap();
    let key = cell(&window, "Muzzle").key;
    let before = bench.picture();

    let at = middle(window.cell_rect(cell(&window, "Muzzle")));
    bench.step(&mut window, click(at));
    let list = window.list.as_ref().expect("a click opens the list");
    assert_eq!(list.rows[1].from, "Pockets · Right 1");
    let cells_then: Vec<Vec2> = window.cells.iter().map(|cell| cell.at).collect();
    let rows = window.list_rows();
    assert_eq!(rows.len(), 2);

    // Pointed at: the studio is given the weapon as it would be, the
    // inventory is as it was.
    bench.step(&mut window, point_at(middle(rows[1].1)));
    assert_eq!(window.list.as_ref().unwrap().lit, Some(1));
    let (shown, _) = window.staged().unwrap();
    assert!(shown.parts.iter().any(|part| part.item == Some(spare)));
    assert!(!shown.parts.iter().any(|part| part.item == Some(fitted)));
    assert_eq!(bench.picture(), before, "a preview changed the inventory");
    assert!(bench.news.is_empty(), "a preview told of something");
    // The cells are pinned while the list is open.
    let cells_now: Vec<Vec2> = window.cells.iter().map(|cell| cell.at).collect();
    assert_eq!(cells_now, cells_then);

    // Off the rows the weapon is itself again.
    bench.step(&mut window, point_at(Vec2::new(10.0, 10.0)));
    assert_eq!(window.list.as_ref().unwrap().lit, None);
    let (shown, _) = window.staged().unwrap();
    assert!(shown.parts.iter().any(|part| part.item == Some(fitted)));

    // Clicked.
    bench.step(&mut window, click(middle(rows[1].1)));
    assert!(window.list.is_none());
    assert_eq!(
        bench.items.fitted(spare),
        Some(key),
        "the spare is on the muzzle"
    );
    assert_eq!(
        bench.items.get(fitted).unwrap().loc,
        Location::Cell(grid, 0, 0)
    );
    assert_eq!(
        window.note,
        Some(("FRC Triad fitted   /   Pockets · Right 1".to_owned(), false))
    );
    assert_eq!(
        bench.news,
        [
            News::Removed {
                weapon: bench.rifle,
                slot: "Muzzle".to_owned(),
                part: fitted
            },
            News::Fitted {
                weapon: bench.rifle,
                slot: "Muzzle".to_owned(),
                part: spare
            }
        ]
    );
    assert_eq!(cell(&window, "Muzzle").part, Some(spare));
}

/// A right click on a filled cell offers Inspect and Remove; on an
/// empty one, nothing. A row that cannot be done stays, with why, and
/// choosing it says so and tells the game.
#[test]
fn the_cell_menu_and_a_refusal() {
    let mut bench = Bench::new("BRN-180 default");
    let mut window = bench.open();
    let right = |at: Vec2| GearInput {
        pointer: Some(at),
        right_pressed: true,
        ..default()
    };
    let empty = middle(window.cell_rect(cell(&window, "Foregrip")));
    bench.step(&mut window, right(empty));
    assert!(window.list.is_none());

    // The barrel wants the wrenches, which nobody carries.
    let barrel = cell(&window, "Barrel").part.unwrap();
    let at = middle(window.cell_rect(cell(&window, "Barrel")));
    bench.step(&mut window, right(at));
    let list = window.list.as_ref().expect("the cell's menu");
    assert_eq!(
        list.rows.iter().map(|row| row.kind).collect::<Vec<_>>(),
        [RowKind::Inspect(barrel), RowKind::Remove]
    );
    assert_eq!(list.rows[1].refused.as_deref(), Some("Needs wrench set"));
    let rows = window.list_rows();
    let before = bench.picture();
    bench.step(&mut window, click(middle(rows[1].1)));
    assert_eq!(bench.picture(), before);
    assert_eq!(window.note, Some(("Needs wrench set".to_owned(), true)));
    assert!(window.list.is_some(), "the list stays for another choice");
    assert_eq!(
        bench.news,
        [News::Refused {
            weapon: bench.rifle,
            reason: "Needs wrench set".to_owned()
        }]
    );
    // Inspect asks for the part's inspector and puts the list away.
    let asked = bench.step(&mut window, click(middle(rows[0].1)));
    assert_eq!(asked, Asked::InspectPart(barrel));
    assert!(window.list.is_none());
    // A press off an open list only puts it away.
    bench.step(&mut window, right(at));
    assert!(window.list.is_some());
    let close = middle(window.close_rect());
    let asked = bench.step(&mut window, click(close));
    assert_eq!(asked, Asked::Nothing);
    assert!(window.list.is_none());
    let asked = bench.step(&mut window, click(close));
    assert_eq!(asked, Asked::Close);
}

/// The buttons under the tree fold, extend and raise; each says what it
/// would do next, and the fold is refused where five cells are not free
/// again.
#[test]
fn the_pose_buttons() {
    let mut bench = Bench::new("BRN-180 default");
    let mut window = bench.open();
    let poses = window.poses(&bench.view());
    let said: Vec<&str> = poses.iter().map(|button| button.label.as_str()).collect();
    assert_eq!(said.len(), 4);
    for label in [
        "Fold stock",
        "Extend stock",
        "Raise front sight",
        "Raise rear sight",
    ] {
        assert!(said.contains(&label), "{label} in {said:?}");
    }
    let fold = poses
        .iter()
        .position(|button| button.label == "Fold stock")
        .unwrap();
    let rect = window.pose_rects(poses.len())[fold];
    bench.step(&mut window, click(middle(rect)));
    assert_eq!(
        fitting::footprint(&bench.items, &bench.defs, bench.rifle),
        (4, 2)
    );
    assert_eq!(window.note, Some(("Position updated".to_owned(), false)));
    assert_eq!(bench.items.moved.len(), 1, "told as any part that moves");
    let poses = window.poses(&bench.view());
    assert_eq!(poses[fold].label, "Unfold stock");

    // Something in the fifth column: it does not unfold.
    let blocker = bench.make(FOREGRIP);
    let moves = [crate::inventory::placement::Move {
        id: blocker,
        to: crate::inventory::placement::Dest::Cell(Grid::Ground, 4, 0),
        turns: 0,
    }];
    crate::inventory::placement::apply(
        &mut bench.items,
        &bench.defs,
        &mut bench.ground,
        WHO,
        &moves,
    )
    .unwrap();
    bench.step(&mut window, click(middle(rect)));
    assert_eq!(
        fitting::footprint(&bench.items, &bench.defs, bench.rifle),
        (4, 2)
    );
    assert_eq!(window.note, Some(("No space".to_owned(), true)));
}

/// The window is dragged by its title bar and never nearer the edge of
/// the screen than six pixels; the cells go with it.
#[test]
fn the_window_is_dragged_inside_the_screen() {
    let mut bench = Bench::new("BRN-180 default");
    let mut window = bench.open();
    assert_eq!(window.window(), [320.0, 160.0, 1280.0, 760.0]);
    assert_eq!(window.view_rect(), [621.0, 207.0, 978.0, 652.0]);
    let grab = Vec2::new(700.0, 180.0);
    bench.step(&mut window, click(grab));
    let hold = |at: Vec2| GearInput {
        pointer: Some(at),
        left: true,
        ..default()
    };
    bench.step(&mut window, hold(grab + Vec2::new(-100.0, 50.0)));
    assert_eq!(window.origin(), Vec2::new(220.0, 210.0));
    bench.step(&mut window, hold(Vec2::new(-3000.0, 3000.0)));
    assert_eq!(window.origin(), Vec2::new(6.0, 1080.0 - 760.0 - 6.0));
    bench.step(&mut window, point_at(Vec2::ZERO));
    assert!(window.moving.is_none());
    let cell = cell(&window, "Upper");
    let rect = window.cell_rect(cell);
    assert_eq!(rect[0], 6.0 + 301.0 + cell.at.x - 46.0);
}

/// The weapon out of reach ends the session, with the tree as it was;
/// so does a part's own session when the part is fitted to something.
#[test]
fn out_of_reach_closes_it() {
    let mut bench = Bench::new("BRN-180 default");
    let spare = bench.make(POLONIUM);
    let mut window = bench.open();
    let tree = bench.tree();
    // A list is open on a part that could go on.
    let at = middle(window.cell_rect(cell(&window, "Suppressor")));
    bench.step(&mut window, click(at));
    let rows = window.list_rows();
    assert_eq!(
        window.list.as_ref().unwrap().rows[0].kind,
        RowKind::Part(spare)
    );
    // The rifle is carried off (it is no longer in the reach).
    bench.ground.forget(bench.rifle);
    let asked = bench.step(&mut window, click(middle(rows[0].1)));
    assert_eq!(asked, Asked::Close);
    assert_eq!(bench.tree(), tree);
    assert_eq!(bench.items.get(spare).unwrap().loc, Location::World);
    assert!(bench.news.is_empty());
    assert!(Modding::open(&bench.view(), bench.rifle).is_none());
}
