/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The Character tab of the debug panel (`debug::panel`): the character
//! marked [`Inspected`] (the player's body), what was measured from it,
//! and controls to change it.
//!
//! Its sections, each of which folds away:
//!
//! - Character: which character it is, what it wears (everything,
//!   everything but one garment in turn, nothing), its hair, the level of
//!   detail (by distance or held), whether its head is drawn for the
//!   camera inside it, and the skeleton drawn over it.
//! - Rifle review ([`rifle`]): the rifle takes and the finger poses,
//!   played, stopped and stepped on the character, and where the take is.
//! - Upper body (`upper`): the procedural layers and the solvers on or
//!   off, their lines, a hand target to try the arms on, and what the
//!   layers and solvers are doing.
//! - Colours: the skin tint and the eye colour, each channel with a
//!   button that puts it back to what `characters.ron` gives.
//! - Measurements: what was measured from the body, and its skeleton.
//! - Movement: what the character's owner says of it ([`OwnerNotes`]:
//!   stance, posture, capsule, clearance, speed) and what its animation
//!   is playing (the groups and clips with their weights).
//!
//! Nothing here knows whose body it is. Changing the character changes
//! [`Character`] on the inspected entity and whoever owns it follows; the
//! head switch only sets [`DrawHead`], which the owner of the camera
//! reads.

pub mod rifle;
mod upper;

use bevy::prelude::*;
use bevy_mod_imgui::ImguiContext;
use imgui::{SliderFlags, TreeNodeFlags, Ui};

pub use rifle::{ReviewCamera, RifleReview};
use upper::{UpperGizmos, UpperReview};

use super::{
    animation::{
        AnimationReport,
        rifle::{Grips, HandPoses, RifleDrive, RifleLayer, RifleMotion},
    },
    ik::{
        Footing,
        hands::{HandNote, HandsReached},
    },
    materials::CharacterColours,
    model::{Character, CharacterLibrary, CharacterLod},
    procedural::{PoseTuning, Posed, UpperBody},
    skeleton::{BodyMeasurements, Bone, CharacterSkeleton},
    wearables::{Bald, Wearing},
};
use crate::{
    debug::panel::{self, PanelSystems},
    input::OpenPanel,
};

/// The most a colour factor can be set to.
const TINT_MAX: f32 = 2.0;
const IRIS_MAX: f32 = 4.0;
/// The room between the two columns of a readout, pixels.
const READOUT_GAP: f32 = 16.0;
/// Half the length of the cross drawn at a socket, metres.
const SOCKET_MARK: f32 = 0.02;

/// The character the tab shows and changes.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Inspected;

/// Lines the owner of a character writes for the tab: a label and what
/// to say of it. The tab knows nothing about who moves a character.
#[derive(Component, Clone, Debug, Default)]
pub struct OwnerNotes {
    pub lines: Vec<(&'static str, String)>,
}

/// Draw the head of the inspected character even for the camera that
/// looks out of it.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrawHead(pub bool);

/// The lines of the skeleton view; drawn over the body, off until asked
/// for.
#[derive(Default, Reflect, GizmoConfigGroup)]
pub struct SkeletonGizmos;

/// The levels of detail a character can be given: by distance, then each
/// level held.
const LEVELS: [CharacterLod; 4] = [
    CharacterLod::Auto,
    CharacterLod::Fixed(0),
    CharacterLod::Fixed(1),
    CharacterLod::Fixed(2),
];

const CHANNELS: [&str; 3] = ["red", "green", "blue"];

pub(super) fn build(app: &mut App) {
    app.init_resource::<DrawHead>()
        .init_gizmo_group::<SkeletonGizmos>()
        .add_systems(Startup, set_up_gizmos)
        .add_systems(
            Update,
            (draw.in_set(PanelSystems::Tabs), draw_skeleton).chain(),
        );
    rifle::build(app);
    upper::build(app);
}

fn set_up_gizmos(mut store: ResMut<GizmoConfigStore>) {
    let config = store.config_mut::<SkeletonGizmos>().0;
    config.enabled = false;
    // In front of the body it is inside of.
    config.depth_bias = -1.0;
    config.line.width = 2.0;
}

/// What the character can be dressed in: everything the character's
/// entry gives it, that without each garment in turn, and nothing.
fn outfits(library: &CharacterLibrary, id: &str) -> Vec<Wearing> {
    let all = Wearing::all(library, id);
    let mut choices = vec![all.clone()];
    if all.0.len() > 1 {
        for key in &all.0 {
            let mut without = all.clone();
            without.0.remove(key);
            choices.push(without);
        }
    }
    if !all.0.is_empty() {
        choices.push(Wearing::default());
    }
    choices
}

/// What an outfit is called in the list: its garments, or off.
fn outfit_name(wearing: &Wearing) -> String {
    if wearing.0.is_empty() {
        "off".to_owned()
    } else {
        wearing.0.iter().cloned().collect::<Vec<_>>().join(", ")
    }
}

/// What a level of detail is called in the list.
fn level_name(lod: CharacterLod) -> String {
    match lod {
        CharacterLod::Auto => "by distance".to_owned(),
        CharacterLod::Fixed(level) => format!("{level} held"),
    }
}

/// The colours `characters.ron` gives a character.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Given {
    skin_tint: Vec3,
    iris_inner: Vec3,
    iris_outer: Vec3,
}

impl Given {
    fn of(library: &CharacterLibrary, id: &str) -> Option<Self> {
        let entry = library.characters.get(id)?;
        let eyes = entry.eyes;
        Some(Self {
            skin_tint: Vec3::from(entry.skin_tint),
            iris_inner: eyes.map_or(Vec3::ONE, |eyes| Vec3::from(eyes.iris_inner)),
            iris_outer: eyes.map_or(Vec3::ONE, |eyes| Vec3::from(eyes.iris_outer)),
        })
    }
}

/// Sets a channel of the eye colour at the pupil's edge. Both ends of
/// the iris move together and keep their difference.
fn move_iris(colours: &mut CharacterColours, channel: usize, inner: f32) {
    let step = inner - colours.iris_inner[channel];
    let inner = (colours.iris_inner[channel] + step).clamp(0.0, IRIS_MAX);
    let outer = (colours.iris_outer[channel] + step).clamp(0.0, IRIS_MAX);
    colours.iris_inner[channel] = inner;
    colours.iris_outer[channel] = outer;
}

/// Readouts in two columns: what it is, and what it is now. The first
/// column is as wide as its longest label; the second has the rest and
/// wraps.
fn readout(ui: &Ui, id: &str, lines: &[(&str, String)]) {
    if lines.is_empty() {
        return;
    }
    let widest = lines
        .iter()
        .map(|(label, _)| ui.calc_text_size(label)[0])
        .fold(0.0, f32::max);
    ui.columns(2, id, false);
    ui.set_column_width(0, widest + READOUT_GAP);
    for (label, value) in lines {
        ui.text_disabled(label);
        ui.next_column();
        ui.text_wrapped(value);
        ui.next_column();
    }
    ui.columns(1, id, false);
}

/// What was changed in the tab this frame, to be done once it is drawn.
#[derive(Default)]
struct Asked {
    character: Option<String>,
    wearing: Option<Wearing>,
    bald: Option<bool>,
    level: Option<CharacterLod>,
    head: Option<bool>,
    skeleton: Option<bool>,
    colours: Option<CharacterColours>,
    rifle: Option<rifle::Asked>,
    upper: Option<upper::Asked>,
}

/// What the Character section shows.
struct Body<'a> {
    character: &'a Character,
    wearing: Option<&'a Wearing>,
    bald: bool,
    lod: CharacterLod,
    head: bool,
    skeleton: bool,
}

/// The Character section: which character, what it wears and how it is
/// drawn.
fn body_controls(ui: &Ui, library: &CharacterLibrary, body: &Body, asked: &mut Asked) {
    let Body {
        character,
        wearing,
        bald,
        lod,
        head,
        skeleton,
    } = *body;
    if let Some(_combo) = ui.begin_combo("character", &character.id) {
        for id in library.characters.keys() {
            let picked = ui
                .selectable_config(id)
                .selected(*id == character.id)
                .build();
            if picked && *id != character.id {
                asked.character = Some(id.clone());
            }
        }
    }
    match wearing {
        Some(wearing) => {
            if let Some(_combo) = ui.begin_combo("garments", outfit_name(wearing)) {
                for (at, choice) in outfits(library, &character.id).into_iter().enumerate() {
                    let _id = ui.push_id_usize(at);
                    let picked = ui
                        .selectable_config(outfit_name(&choice))
                        .selected(choice == *wearing)
                        .build();
                    if picked && choice != *wearing {
                        asked.wearing = Some(choice);
                    }
                }
            }
        }
        None => ui.text_disabled("garments: none"),
    }
    let mut hair = !bald;
    if ui.checkbox("hair", &mut hair) {
        asked.bald = Some(!hair);
    }
    if let Some(_combo) = ui.begin_combo("level of detail", level_name(lod)) {
        for level in LEVELS {
            let picked = ui
                .selectable_config(level_name(level))
                .selected(level == lod)
                .build();
            if picked && level != lod {
                asked.level = Some(level);
            }
        }
    }
    let mut drawn = head;
    if ui.checkbox("own head drawn for the camera inside it", &mut drawn) {
        asked.head = Some(drawn);
    }
    let mut drawn = skeleton;
    if ui.checkbox("skeleton drawn", &mut drawn) {
        asked.skeleton = Some(drawn);
    }
}

/// The Colours section: the skin tint and the eye colour, a slider for
/// each channel and a button that puts it back to what `given` has.
/// Gives the colours as they are wanted, if they were changed.
fn colour_controls(
    ui: &Ui,
    colours: &CharacterColours,
    given: Option<Given>,
) -> Option<CharacterColours> {
    let mut wanted = colours.clone();
    ui.text("skin tint");
    for (channel, name) in CHANNELS.into_iter().enumerate() {
        let _id = ui.push_id_usize(channel);
        ui.slider_config(name, 0.0, TINT_MAX)
            .display_format("%.2f")
            .flags(SliderFlags::ALWAYS_CLAMP)
            .build(&mut wanted.skin_tint[channel]);
        if let Some(given) = given {
            ui.same_line();
            if ui.small_button("reset") {
                wanted.skin_tint[channel] = given.skin_tint[channel];
            }
        }
    }
    ui.text("eye colour at the pupil's edge; the rim keeps its difference");
    for (channel, name) in CHANNELS.into_iter().enumerate() {
        let _id = ui.push_id_usize(CHANNELS.len() + channel);
        let mut inner = wanted.iris_inner[channel];
        let moved = ui
            .slider_config(name, 0.0, IRIS_MAX)
            .display_format("%.2f")
            .flags(SliderFlags::ALWAYS_CLAMP)
            .build(&mut inner);
        if moved {
            move_iris(&mut wanted, channel, inner);
        }
        ui.same_line();
        ui.text(format!("to {:.2}", wanted.iris_outer[channel]));
        if let Some(given) = given {
            ui.same_line();
            if ui.small_button("reset") {
                wanted.iris_inner[channel] = given.iris_inner[channel];
                wanted.iris_outer[channel] = given.iris_outer[channel];
            }
        }
    }
    (wanted != *colours).then_some(wanted)
}

/// The Measurements section: what was measured from the body, and how
/// many joints and sockets its skeleton has.
fn measured(ui: &Ui, body: Option<&BodyMeasurements>, skeleton: Option<&CharacterSkeleton>) {
    let mut lines = Vec::new();
    match body {
        Some(body) => {
            lines.push(("height", format!("{:.3} m", body.height)));
            lines.push((
                "eyes",
                format!("{:.3} m up, {:.3} m forward", body.eye.y, body.eye.z),
            ));
            lines.push((
                "neck pivot",
                format!(
                    "{:.3} m up, {:.3} m forward",
                    body.neck_pivot.y, body.neck_pivot.z
                ),
            ));
            lines.push((
                "shoulder joints",
                format!("{:.3} m apart", body.shoulder_width),
            ));
            lines.push(("hip height", format!("{:.3} m", body.hip_height)));
            lines.push(("knee height", format!("{:.3} m", body.knee_height)));
        }
        None => ui.text_disabled("not measured yet"),
    }
    if let Some(skeleton) = skeleton {
        let sockets = skeleton.iter().filter(|(bone, _)| bone.is_socket()).count();
        lines.push((
            "skeleton",
            format!(
                "{} joints, {sockets} sockets",
                skeleton.iter().count() - sockets
            ),
        ));
    }
    readout(ui, "measured", &lines);
}

/// The Movement section: what the owner says of the character, and what
/// its animation is playing.
fn movement(ui: &Ui, notes: Option<&OwnerNotes>, report: Option<&AnimationReport>) {
    if let Some(notes) = notes {
        readout(ui, "owner", &notes.lines);
    }
    let Some(report) = report else {
        return;
    };
    let [upright, prone, changing, air, seated] = report.groups;
    readout(
        ui,
        "animation",
        &[
            (
                "animation",
                format!(
                    "upright {upright:.2}, prone {prone:.2}, changing {changing:.2}, air {air:.2}, seated {seated:.2}"
                ),
            ),
            ("stride", format!("{:.2}", report.stride)),
        ],
    );
    // Every clip with a weight, heaviest first.
    let clips: Vec<(&str, String)> = report
        .weights
        .iter()
        .map(|(clip, weight)| (clip.as_str(), format!("{weight:.2}")))
        .collect();
    readout(ui, "clips", &clips);
}

/// What the tab shows of the inspected character, and changes on it.
type Looked<'a> = (
    Entity,
    (
        &'a mut Character,
        Option<&'a mut Wearing>,
        Has<Bald>,
        Option<&'a CharacterLod>,
        Option<&'a mut CharacterColours>,
    ),
    (Option<&'a mut RifleDrive>, Option<&'a RifleLayer>),
    (
        Option<&'a mut UpperBody>,
        Option<&'a Posed>,
        Option<&'a Footing>,
        (Option<&'a HandsReached>, Option<&'a HandNote>),
    ),
    (
        Option<&'a BodyMeasurements>,
        Option<&'a CharacterSkeleton>,
        Option<&'a OwnerNotes>,
        Option<&'a AnimationReport>,
    ),
);

/// The Character tab: the inspected character's controls and readouts,
/// in sections. What was changed is done once the tab is drawn.
#[allow(clippy::too_many_arguments)]
fn draw(
    mut commands: Commands,
    mut context: NonSendMut<ImguiContext>,
    open: Res<OpenPanel>,
    library: Res<CharacterLibrary>,
    (motion, poses, grips): (Res<RifleMotion>, Res<HandPoses>, Res<Grips>),
    tuning: Option<Res<PoseTuning>>,
    mut draw_head: ResMut<DrawHead>,
    (mut review, mut upper_review): (ResMut<RifleReview>, ResMut<UpperReview>),
    mut gizmos: ResMut<GizmoConfigStore>,
    mut inspected: Query<Looked, With<Inspected>>,
) {
    if *open != OpenPanel::Character {
        return;
    }
    let Some((
        entity,
        (mut character, wearing, bald, lod, colours),
        (drive, layer),
        (upper, posed, footing, hands),
        (measurements, skeleton, notes, report),
    )) = inspected.iter_mut().next()
    else {
        panel::tab(&mut context, &open, OpenPanel::Character, |ui| {
            ui.text_disabled("no character to look at");
        });
        return;
    };
    let body = Body {
        character: &character,
        wearing: wearing.as_deref(),
        bald,
        lod: lod.copied().unwrap_or_default(),
        head: draw_head.0,
        skeleton: gizmos.config::<SkeletonGizmos>().0.enabled,
    };
    let lines = gizmos.config::<UpperGizmos>().0.enabled;
    let given = Given::of(&library, &character.id);
    let mut asked = Asked::default();
    panel::tab(&mut context, &open, OpenPanel::Character, |ui| {
        if ui.collapsing_header("Character", TreeNodeFlags::DEFAULT_OPEN) {
            body_controls(ui, &library, &body, &mut asked);
        }
        if ui.collapsing_header("Rifle review", TreeNodeFlags::DEFAULT_OPEN) {
            asked.rifle = rifle::controls(ui, &review, &motion, &poses, drive.is_some());
            if let Some(layer) = layer {
                rifle::readouts(ui, &review, layer, &motion, &grips);
            }
        }
        if ui.collapsing_header("Upper body", TreeNodeFlags::empty()) {
            asked.upper = upper::controls(ui, &upper_review, upper.as_deref(), lines);
            ui.separator();
            let lines =
                upper::describe(tuning.as_deref(), (upper.as_deref(), posed), footing, hands);
            readout(ui, "upper lines", &lines);
        }
        if ui.collapsing_header("Colours", TreeNodeFlags::empty()) {
            match colours.as_deref() {
                Some(colours) => asked.colours = colour_controls(ui, colours, given),
                None => ui.text_disabled("this character has no colours to set"),
            }
        }
        if ui.collapsing_header("Measurements", TreeNodeFlags::empty()) {
            measured(ui, measurements, skeleton);
        }
        if ui.collapsing_header("Movement", TreeNodeFlags::DEFAULT_OPEN) {
            movement(ui, notes, report);
        }
    });
    let Asked {
        character: id,
        wearing: outfit,
        bald,
        level,
        head,
        skeleton,
        colours: tint,
        rifle,
        upper: layers,
    } = asked;
    if let Some(id) = id {
        character.id = id;
    }
    if let (Some(outfit), Some(mut wearing)) = (outfit, wearing) {
        *wearing = outfit;
    }
    match bald {
        Some(true) => {
            commands.entity(entity).insert(Bald);
        }
        Some(false) => {
            commands.entity(entity).remove::<Bald>();
        }
        None => {}
    }
    if let Some(level) = level {
        commands.entity(entity).insert(level);
    }
    if let Some(head) = head {
        draw_head.0 = head;
    }
    if let Some(skeleton) = skeleton {
        gizmos.config_mut::<SkeletonGizmos>().0.enabled = skeleton;
    }
    if let (Some(tint), Some(mut colours)) = (tint, colours) {
        *colours = tint;
    }
    if let (Some(rifle), Some(mut drive)) = (rifle, drive) {
        rifle::apply(&mut review, &mut drive, &motion, rifle);
    }
    if let Some(layers) = layers {
        upper::apply(&mut upper_review, upper, &mut gizmos, layers);
    }
}

/// Every joint joined to its parent, and a cross at every socket.
fn draw_skeleton(
    mut gizmos: Gizmos<SkeletonGizmos>,
    inspected: Query<&CharacterSkeleton, With<Inspected>>,
    places: Query<&GlobalTransform>,
) {
    let joint = Color::srgb(1.0, 0.85, 0.2);
    let socket = Color::srgb(0.2, 0.9, 1.0);
    for skeleton in &inspected {
        let at = |bone: Bone| {
            skeleton
                .get(bone)
                .and_then(|entity| places.get(entity).ok())
        };
        for (bone, _) in skeleton.iter() {
            let Some(here) = at(bone) else {
                continue;
            };
            if bone.is_socket() {
                for axis in [here.right(), here.up(), here.forward()] {
                    let reach = axis * SOCKET_MARK;
                    gizmos.line(
                        here.translation() - reach,
                        here.translation() + reach,
                        socket,
                    );
                }
            } else if let Some(parent) = bone.parent().and_then(at) {
                gizmos.line(parent.translation(), here.translation(), joint);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn every_level_has_its_own_name() {
        let names: Vec<String> = LEVELS.into_iter().map(level_name).collect();
        assert_eq!(names, ["by distance", "0 held", "1 held", "2 held"]);
        // What a character has when it was given none is among them.
        assert!(LEVELS.contains(&CharacterLod::default()));
    }

    #[test]
    fn an_outfit_is_named_by_its_garments() {
        assert_eq!(outfit_name(&Wearing::default()), "off");
        let both = Wearing(["trousers".to_owned(), "jacket".to_owned()].into());
        assert_eq!(outfit_name(&both), "jacket, trousers");
    }

    /// Both ends of the iris move together and keep their difference,
    /// until one of them is at an end.
    #[test]
    fn the_iris_moves_as_one() {
        let mut colours = CharacterColours {
            skin_tint: Vec3::ONE,
            iris_inner: Vec3::new(0.5, 1.0, 3.5),
            iris_outer: Vec3::new(0.8, 0.25, 3.75),
            hair: BTreeMap::new(),
        };
        move_iris(&mut colours, 0, 0.75);
        assert!((colours.iris_inner.x - 0.75).abs() < 1e-6);
        assert!((colours.iris_outer.x - 1.05).abs() < 1e-6);
        // Down to nothing: the rim stops there.
        move_iris(&mut colours, 1, 0.0);
        assert_eq!(colours.iris_inner.y, 0.0);
        assert_eq!(colours.iris_outer.y, 0.0);
        // Up to the most: so does the rim.
        move_iris(&mut colours, 2, IRIS_MAX);
        assert_eq!(colours.iris_inner.z, IRIS_MAX);
        assert_eq!(colours.iris_outer.z, IRIS_MAX);
    }
}
