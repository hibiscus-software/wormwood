/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Draws the vehicles' effects (handoff V10): five meshes of quads, each
//! with room for all it may hold, filled on the CPU as the weapons' are
//! (`crate::effects::draw`). The two pools; the lens glows and the
//! beams, added to the picture; the drops on the glass; and what lies
//! on the ground, the stains and the skid marks. And the light of a
//! backfire, from a small pool of point lights without shadows.

use bevy::{camera::visibility::NoFrustumCulling, light::NotShadowCaster, prelude::*};

use super::{
    Cone, Flare, GlassQuad, SkidPiece, Stain, Tuning, VehicleEffects,
    sheet::{self, glow, mark},
};
use crate::{
    effects::{
        draw::{Buffers, Eye, fill, mesh, put},
        sheet::{Sheet, cell_uv},
    },
    render::{MainCamera, light_layers},
};

/// Metres a stain and a skid mark lie off the ground.
const LIFT: f32 = 0.012;
/// Seconds between two makings of the marks' mesh while one fades.
const MARKS_EVERY: f32 = 0.25;
/// Metres across the near end of a beam.
const LENS: f32 = 0.16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    Glow,
    Dust,
    Lamps,
    Glass,
    Marks,
}

/// The mesh of one layer.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn(pub Layer);

#[derive(Resource, Default)]
pub struct Meshes {
    handles: [Handle<Mesh>; 5],
    /// Whether each had anything in it when it was last made.
    had: [bool; 5],
    marks_at: f32,
    buffers: Buffers,
}

/// A light of a backfire, and how long it still burns.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct BackfireLight {
    pub left: f32,
}

fn quads_of(tuning: &Tuning, layer: Layer) -> usize {
    let limits = &tuning.limits;
    match layer {
        Layer::Glow => limits.glow,
        Layer::Dust => limits.dust,
        Layer::Lamps => limits.lamps + limits.beams * limits.beam_sides,
        Layer::Glass => limits.drops,
        Layer::Marks => limits.stains + limits.skids,
    }
}

pub(super) fn setup(
    mut commands: Commands,
    tuning: Res<Tuning>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut textures = |kind| images.add(sheet::image(kind));
    let (glow, dust, marks) = (
        textures(Sheet::Glow),
        textures(Sheet::Dust),
        textures(Sheet::Mark),
    );
    let base = |texture: &Handle<Image>| StandardMaterial {
        base_color_texture: Some(texture.clone()),
        double_sided: true,
        cull_mode: None,
        perceptual_roughness: 1.0,
        reflectance: 0.0,
        ..default()
    };
    // Added to the picture and its own light: nothing lights it, and
    // the air between is taken out of it as it is made.
    let added = materials.add(StandardMaterial {
        unlit: true,
        fog_enabled: false,
        alpha_mode: AlphaMode::Add,
        ..base(&glow)
    });
    let lit = materials.add(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        ..base(&dust)
    });
    // On the glass and on the ground: a little toward the eye, so that
    // what it lies on does not show through it.
    let on_glass = materials.add(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        depth_bias: 8.0,
        ..base(&dust)
    });
    let on_ground = materials.add(StandardMaterial {
        alpha_mode: AlphaMode::Blend,
        depth_bias: 16.0,
        ..base(&marks)
    });
    let mut made = Meshes::default();
    for (index, (layer, material)) in [
        (Layer::Glow, added.clone()),
        (Layer::Dust, lit),
        (Layer::Lamps, added),
        (Layer::Glass, on_glass),
        (Layer::Marks, on_ground),
    ]
    .into_iter()
    .enumerate()
    {
        let handle = meshes.add(mesh(quads_of(&tuning, layer)));
        made.handles[index] = handle.clone();
        commands.spawn((
            Name::new(format!("Vehicle effects: {layer:?}")),
            Drawn(layer),
            Mesh3d(handle),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            // The quads are anywhere, in the world's own space.
            NoFrustumCulling,
            NotShadowCaster,
            Visibility::Hidden,
        ));
    }
    commands.insert_resource(made);
    for _ in 0..tuning.limits.lights {
        commands.spawn((
            Name::new("Backfire light"),
            BackfireLight::default(),
            PointLight {
                intensity: 0.0,
                radius: 0.03,
                shadow_maps_enabled: false,
                ..default()
            },
            light_layers(),
            Transform::IDENTITY,
            Visibility::Hidden,
        ));
    }
}

type Lit<'a> = (
    &'a mut BackfireLight,
    &'a mut PointLight,
    &'a mut Transform,
    &'a mut Visibility,
);

/// Lights the backfires of this frame and puts out those whose time is
/// over. A light burns as long as the flash is seen.
pub(super) fn flash(time: Res<Time>, mut effects: ResMut<VehicleEffects>, mut lights: Query<Lit>) {
    let dt = time.delta_secs();
    for (mut light, mut point, _, mut visibility) in &mut lights {
        if light.left <= 0.0 {
            continue;
        }
        light.left -= dt;
        if light.left <= 0.0 {
            point.intensity = 0.0;
            *visibility = Visibility::Hidden;
        }
    }
    if effects.flashes.is_empty() {
        return;
    }
    for (at, lumens, range, colour) in std::mem::take(&mut effects.flashes) {
        // The one that has least left.
        let Some((mut light, mut point, mut placed, mut visibility)) = lights
            .iter_mut()
            .min_by(|a, b| a.0.left.total_cmp(&b.0.left))
        else {
            break;
        };
        light.left = 0.05;
        point.intensity = lumens;
        point.range = range;
        point.color = Color::linear_rgb(colour.x, colour.y, colour.z);
        placed.translation = at;
        *visibility = Visibility::Visible;
    }
}

fn push(
    out: &mut Buffers,
    corners: [Vec3; 4],
    normal: Vec3,
    uvs: [[f32; 2]; 4],
    colours: [[f32; 4]; 4],
) {
    for ((corner, uv), colour) in corners.into_iter().zip(uvs).zip(colours) {
        out.positions.push(corner.to_array());
        out.normals.push(normal.to_array());
        out.uvs.push(uv);
        out.colours.push(colour);
    }
}

/// The glows of the lenses, flat to the eye.
pub fn fill_flares(flares: &[Flare], eye: &Eye, out: &mut Buffers) {
    for flare in flares {
        let (right, up) = (eye.right * flare.size * 0.5, eye.up * flare.size * 0.5);
        let at = flare.at;
        out.quad(
            [
                at - right - up,
                at + right - up,
                at + right + up,
                at - right + up,
            ],
            Vec3::Y,
            glow::HALO.first,
            [flare.colour.x, flare.colour.y, flare.colour.z, 1.0],
        );
    }
}

/// How much of a beam's side shows at a point of it, 0 to 1: `along` is
/// how far down the beam it is (0 at the lamp, 1 at the end), `out` the
/// way out of the beam there.
pub fn side_shows(cone: &Cone, at: Vec3, out: Vec3, along: f32, eye: Vec3) -> f32 {
    let view = (eye - at).normalize_or(Vec3::Y);
    // Seen from its side a beam is brightest through its middle and
    // gone at its edges; seen along its length it has no edges.
    let across = (1.0 - view.dot(cone.way).powi(2)).max(0.0).sqrt();
    let facing = view.dot(out).abs().powf(1.5);
    let edge = 1.0 - across * (1.0 - facing);
    (1.0 - along).powi(2) * edge
}

/// The sides of the beams: `sides` quads each, from the lens to the
/// end, their corners shaded so that a beam fades toward its end and at
/// its edges.
pub fn fill_cones(cones: &[Cone], sides: usize, eye: &Eye, out: &mut Buffers) {
    let (least, most) = cell_uv(glow::SOLID.first);
    let middle = ((least + most) * 0.5).to_array();
    for cone in cones {
        let (a, b) = cone.way.any_orthonormal_pair();
        let ring = |side: usize| {
            let round = side as f32 / sides as f32 * std::f32::consts::TAU;
            a * round.cos() + b * round.sin()
        };
        let far = cone.from + cone.way * cone.long;
        let wide = cone.long * cone.spread;
        let colour = |at: Vec3, way_out: Vec3, along: f32| {
            let shows = side_shows(cone, at, way_out, along, eye.at);
            [cone.colour.x, cone.colour.y, cone.colour.z, shows]
        };
        for side in 0..sides {
            let (here, next) = (ring(side), ring(side + 1));
            let corners = [
                cone.from + here * LENS * 0.5,
                cone.from + next * LENS * 0.5,
                far + next * wide,
                far + here * wide,
            ];
            let colours = [
                colour(corners[0], here, 0.0),
                colour(corners[1], next, 0.0),
                colour(corners[2], next, 1.0),
                colour(corners[3], here, 1.0),
            ];
            push(out, corners, Vec3::Y, [middle; 4], colours);
        }
    }
}

/// The drops and the film on the glass, each where its vehicle is.
pub fn fill_glass(
    glass: &[GlassQuad],
    placed: impl Fn(Entity) -> Option<GlobalTransform>,
    out: &mut Buffers,
) -> usize {
    let mut last: Option<(Entity, Option<GlobalTransform>)> = None;
    let mut drawn = 0;
    for quad in glass {
        if last.is_none_or(|(vehicle, _)| vehicle != quad.vehicle) {
            last = Some((quad.vehicle, placed(quad.vehicle)));
        }
        let Some((_, Some(placed))) = last else {
            continue;
        };
        let affine = placed.affine();
        let at = affine.transform_point3(quad.at);
        let right = affine.transform_vector3(quad.right);
        let up = affine.transform_vector3(quad.up);
        out.quad(
            [
                at - right - up,
                at + right - up,
                at + right + up,
                at - right + up,
            ],
            affine.transform_vector3(quad.out).normalize_or(Vec3::Y),
            quad.cell,
            quad.colour,
        );
        drawn += 1;
    }
    drawn
}

/// How much of a piece of skid mark still shows.
pub fn skid_shows(piece: &SkidPiece, now: f32) -> f32 {
    piece.alpha * (1.0 - (now - piece.at_s) / piece.fade_s).clamp(0.0, 1.0)
}

/// The stains and the skid marks, flat on the ground. Gives how many
/// skid pieces still show.
pub fn fill_marks(stains: &[Stain], skids: &[SkidPiece], now: f32, out: &mut Buffers) -> usize {
    for stain in stains {
        let (a, b) = stain.normal.any_orthonormal_pair();
        let (sin, cos) = stain.roll.sin_cos();
        let right = (a * cos + b * sin) * stain.size * 0.5;
        // Wound so that it faces out of the ground.
        let up = stain.normal.cross(right);
        let at = stain.at + stain.normal * LIFT;
        out.quad(
            [
                at - right - up,
                at + right - up,
                at + right + up,
                at - right + up,
            ],
            stain.normal,
            stain.cell,
            [stain.colour.x, stain.colour.y, stain.colour.z, stain.alpha],
        );
    }
    // A piece shows the middle of its cell all along, so that two
    // pieces meet without a seam.
    let (least, most) = cell_uv(mark::SKID.first);
    let u = (least.x + most.x) * 0.5;
    let uvs = [[u, most.y], [u, most.y], [u, least.y], [u, least.y]];
    let mut showing = 0;
    for piece in skids {
        let shows = skid_shows(piece, now);
        if shows <= 0.0 {
            continue;
        }
        showing += 1;
        let lift = piece.normal * LIFT;
        push(
            out,
            piece.corners.map(|corner| corner + lift),
            piece.normal,
            uvs,
            [[0.02, 0.02, 0.02, shows]; 4],
        );
    }
    showing
}

/// Makes the meshes for the frame, once everything is where it is.
pub(super) fn draw(
    time: Res<Time>,
    tuning: Res<Tuning>,
    mut effects: ResMut<VehicleEffects>,
    made: Option<ResMut<Meshes>>,
    mut meshes: ResMut<Assets<Mesh>>,
    (camera, placed): (
        Query<&GlobalTransform, With<MainCamera>>,
        Query<&GlobalTransform>,
    ),
    mut shown: Query<(&Drawn, &mut Visibility)>,
) {
    let (Some(mut made), Some(camera)) = (made, camera.iter().next()) else {
        return;
    };
    let eye = Eye {
        at: camera.translation(),
        right: *camera.right(),
        up: *camera.up(),
    };
    let now = time.elapsed_secs();
    let made = &mut *made;
    let marks_due = effects.marks_changed
        || (made.had[4] && !effects.skids.is_empty() && now - made.marks_at >= MARKS_EVERY);
    for (index, layer) in [
        Layer::Glow,
        Layer::Dust,
        Layer::Lamps,
        Layer::Glass,
        Layer::Marks,
    ]
    .into_iter()
    .enumerate()
    {
        let has = match layer {
            Layer::Glow => !effects.glow.live().is_empty(),
            Layer::Dust => !effects.dust.live().is_empty(),
            Layer::Lamps => !(effects.flares.is_empty() && effects.cones.is_empty()),
            Layer::Glass => !effects.glass.is_empty(),
            Layer::Marks => !(effects.stains.is_empty() && effects.skids.is_empty()),
        };
        // Empty, and empty when it was last made: it is as it was drawn.
        if (!has && !made.had[index]) || (layer == Layer::Marks && !marks_due) {
            continue;
        }
        made.had[index] = has;
        let out = &mut made.buffers;
        let anchors = |anchor| placed.get(anchor).ok().copied();
        match layer {
            Layer::Glow => {
                fill(&effects.glow, &eye, anchors, false, out);
            }
            Layer::Dust => {
                fill(&effects.dust, &eye, anchors, true, out);
            }
            Layer::Lamps => {
                out.clear();
                fill_flares(&effects.flares, &eye, out);
                fill_cones(&effects.cones, tuning.limits.beam_sides, &eye, out);
            }
            Layer::Glass => {
                out.clear();
                fill_glass(&effects.glass, anchors, out);
            }
            Layer::Marks => {
                out.clear();
                let showing = fill_marks(&effects.stains, &effects.skids, now, out);
                effects.marks_changed = false;
                made.marks_at = now;
                made.had[index] = showing > 0 || !effects.stains.is_empty();
            }
        }
        out.pad(quads_of(&tuning, layer));
        if let Some(mut mesh) = meshes.get_mut(&made.handles[index]) {
            put(&mut mesh, out);
        }
    }
    for (drawn, mut visibility) in &mut shown {
        let wanted = if made.had[drawn.0 as usize] {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
    }
}
