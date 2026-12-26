/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The lamps: lights in the world at the vehicle's lamp nodes, and the
//! lenses that glow with them.
//!
//! The lights are children of the vehicle, placed from the definition's
//! copy of the model, so they are there whichever detail level is shown
//! and where no scene is: a jeep seen from 100 m at night still lights
//! its road. A lamp that is out is hidden and costs nothing.
//!
//! The dipped beam is a cone with a mask over it ([`dipped_mask`]): light
//! only below a flat cut-off, as a headlamp's lens throws it. Main beam
//! is the bare cone. Which headlamps cast shadows follows the shadow
//! tier ([`shadowed`]).
//!
//! The lenses are found by material under a node of each spawned level,
//! as the dashboard's lamps are (`dash`), and swapped for a copy that
//! glows. The model's lamp materials come lit, for looking at it: each is
//! swapped for a dark copy until its lamp is on. The indicator lamps
//! outside are one mesh for both sides; it is cut in two along the
//! vehicle's middle ([`split_sides`]) so that each side flashes alone.

use bevy::{
    asset::RenderAssetUsages,
    camera::primitives::Aabb,
    gltf::GltfMaterialName,
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    light::SpotLightTexture,
    mesh::Indices,
    platform::collections::HashMap,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

use super::Cab;
use crate::{
    character::materials::BoundTextures,
    core::{GraphicsQuality, ShadowQuality},
    render::{MainCamera, light_layers},
    sky::LampLight,
    vehicle::{
        EngineState, PartsState, Vehicle, VehiclePose,
        definition::{
            Definitions,
            controls::{Beam, Lens, LitBy},
            powertrain::Gear,
        },
        lod::{LevelRig, LevelSystems, VehicleLevel},
    },
};

/// The mask's edge, texels.
const MASK_SIZE: usize = 256;
/// The mask covers this half angle, degrees: the dipped beam's cone is
/// drawn this wide and the mask shapes it.
const MASK_ANGLE: f32 = 40.0;
/// The cut-off is this soft, degrees.
const CUT_OFF_SOFT: f32 = 0.6;

/// A headlamp of a vehicle: which of the definition's.
#[derive(Component, Clone, Copy, Debug)]
struct HeadLamp(usize);

/// A tail lamp.
#[derive(Component, Clone, Copy, Debug)]
struct TailLamp;

/// The lamp over the dashboard.
#[derive(Component, Clone, Copy, Debug)]
struct DashLamp;

/// The dipped beam's mask.
#[derive(Resource)]
struct DippedMask(Handle<Image>);

/// The two sides of each indicator mesh that has been cut: the driver's
/// (-X) and the other.
#[derive(Resource, Default)]
struct SplitMeshes(HashMap<AssetId<Mesh>, (Handle<Mesh>, Handle<Mesh>)>);

pub(super) fn build(app: &mut App) {
    app.init_resource::<SplitMeshes>()
        .add_systems(Startup, make_mask)
        .add_observer(add_lamps)
        .add_systems(
            Update,
            (
                (light_lamps, adapt).after(super::cab::run),
                (find_lenses, light_lenses).chain().after(LevelSystems),
            ),
        );
}

/// Seconds the eye takes to follow the lamps going on or off.
const ADAPT_S: f32 = 0.35;

/// Tells the exposure what the lit headlamps about the camera give
/// (`sky::LampLight`): each vehicle's share falls with its distance.
fn adapt(
    time: Res<Time>,
    defs: Res<Definitions>,
    mut light: ResMut<LampLight>,
    cameras: Query<&GlobalTransform, With<MainCamera>>,
    vehicles: Query<(&Vehicle, &Cab, &GlobalTransform)>,
) {
    let Some(eye) = cameras.iter().next().map(GlobalTransform::translation) else {
        return;
    };
    let wanted: f32 = vehicles
        .iter()
        .filter(|(_, cab, _)| cab.head > 0)
        .filter_map(|(vehicle, cab, place)| {
            let lamps = &defs.get(vehicle.def).chassis.as_ref()?.controls.lamps;
            let full = if cab.head == 1 {
                lamps.adapt_lux.0
            } else {
                lamps.adapt_lux.1
            };
            let away = place.translation().distance(eye) / lamps.adapt_distance.max(1.0);
            Some(full * cab.lamp_share / (1.0 + away * away))
        })
        .sum();
    let share = 1.0 - (-time.delta_secs() / ADAPT_S).exp();
    let lux = light.lux + (wanted - light.lux) * share;
    let lux = if lux < 1e-4 && wanted == 0.0 {
        0.0
    } else {
        lux
    };
    if light.lux != lux {
        light.lux = lux;
    }
}

/// How many of a vehicle's headlamps cast shadows at a tier.
pub fn shadowed(tier: GraphicsQuality) -> usize {
    match tier {
        GraphicsQuality::Low | GraphicsQuality::Medium => 0,
        GraphicsQuality::High => 1,
        GraphicsQuality::Ultra => 2,
    }
}

/// The dipped beam's mask: what share of the lamp's light goes each way,
/// for a cone of [`MASK_ANGLE`] whose axis is level. `x` and `y` are the
/// tangents of the angles to the right and up from the axis; `dip` is how
/// far below the level the cut-off is, degrees.
///
/// Nothing above the cut-off; just below it the hot band that reaches
/// down the road, widest to the sides; fading towards the ground at the
/// vehicle's nose.
pub fn dipped_share(x: f32, y: f32, dip: f32) -> f32 {
    let (across, up) = (x.atan().to_degrees(), y.atan().to_degrees());
    let below = -dip - up;
    if below <= 0.0 {
        return 0.0;
    }
    let edge = (below / CUT_OFF_SOFT).min(1.0);
    // Down from the cut-off the light thins out: the road near the nose
    // needs little, being near.
    let down = (-below / 14.0).exp();
    // Wide and flat, falling away to the sides and out before the mask's
    // border.
    let side = (-(across / 26.0).powi(2)).exp();
    let border = ((MASK_ANGLE - 2.0 - across.abs().max(up.abs())) / 4.0).clamp(0.0, 1.0);
    edge * down * side * border
}

fn dipped_mask(dip: f32) -> Image {
    let reach = MASK_ANGLE.to_radians().tan();
    let mut data = Vec::with_capacity(MASK_SIZE * MASK_SIZE);
    for row in 0..MASK_SIZE {
        for column in 0..MASK_SIZE {
            let at = |texel: usize| ((texel as f32 + 0.5) / MASK_SIZE as f32 * 2.0 - 1.0) * reach;
            // The first row is the top of the beam.
            let share = dipped_share(at(column), -at(row), dip);
            data.push((share.clamp(0.0, 1.0) * 255.0).round() as u8);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: MASK_SIZE as u32,
            height: MASK_SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

/// Makes the mask for the first definition that has lamps: its cut-off
/// is the dipped beam's `dip`.
fn make_mask(mut commands: Commands, defs: Res<Definitions>, mut images: ResMut<Assets<Image>>) {
    let dip = defs
        .iter()
        .find_map(|(_, def)| def.chassis.as_ref())
        .map_or(1.6, |chassis| chassis.controls.lamps.dim.dip);
    commands.insert_resource(DippedMask(images.add(dipped_mask(dip))));
}

fn colour((red, green, blue): (f32, f32, f32)) -> Color {
    Color::LinearRgba(LinearRgba::rgb(red, green, blue))
}

/// Gives a new vehicle its lamps, all out.
fn add_lamps(
    add: On<Add<Vehicle>>,
    mut commands: Commands,
    defs: Res<Definitions>,
    vehicles: Query<&Vehicle>,
) {
    let Ok(vehicle) = vehicles.get(add.entity) else {
        return;
    };
    let def = defs.get(vehicle.def);
    let (Some(chassis), Some(rig)) = (&def.chassis, &def.rig.controls) else {
        return;
    };
    let lamps = &chassis.controls.lamps;
    let rest = VehiclePose::rest(def);
    let at = |node: usize| rest.to_root(def, node).translation;
    for (lamp, &node) in rig.head.iter().enumerate() {
        commands.spawn((
            Name::new("Headlamp"),
            HeadLamp(lamp),
            SpotLight {
                color: colour(lamps.head_colour),
                intensity: 0.0,
                radius: 0.08,
                ..default()
            },
            light_layers(),
            // Just ahead of the lens, so that the lamp does not light
            // the wings and the grille about it.
            Transform::from_translation(at(node) - Vec3::Z * 0.10),
            Visibility::Hidden,
            ChildOf(add.entity),
        ));
    }
    for &node in &rig.tail {
        commands.spawn((
            Name::new("Tail lamp"),
            TailLamp,
            PointLight {
                color: colour(lamps.tail_colour),
                intensity: 0.0,
                range: lamps.tail_range,
                radius: 0.04,
                shadow_maps_enabled: false,
                ..default()
            },
            // A little behind the lens, so that the body does not eat it.
            Transform::from_translation(at(node) + Vec3::Z * 0.08),
            Visibility::Hidden,
            ChildOf(add.entity),
        ));
    }
    commands.spawn((
        Name::new("Dashboard lamp"),
        DashLamp,
        PointLight {
            color: colour(lamps.dash_colour),
            intensity: 0.0,
            range: lamps.dash_range,
            radius: 0.02,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_translation(at(rig.dash) + Vec3::Z * 0.12),
        Visibility::Hidden,
        ChildOf(add.entity),
    ));
}

/// The cone a beam is drawn with: the dipped beam's is the mask's, level,
/// and the mask does the rest.
fn cone(beam: &Beam, masked: bool) -> (f32, f32, f32) {
    if masked {
        (MASK_ANGLE.to_radians(), MASK_ANGLE.to_radians(), 0.0)
    } else {
        let outer = beam.angle.to_radians();
        (0.45 * outer, outer, beam.dip.to_radians())
    }
}

type Lit<'a, L> = (&'a ChildOf, &'a mut L, &'a mut Visibility);

#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
fn light_lamps(
    mut commands: Commands,
    defs: Res<Definitions>,
    tier: Res<ShadowQuality>,
    mask: Option<Res<DippedMask>>,
    vehicles: Query<(&Vehicle, &Cab, Option<&PartsState>)>,
    mut heads: Query<(
        Entity,
        &HeadLamp,
        &ChildOf,
        &mut SpotLight,
        &mut Transform,
        &mut Visibility,
        Has<SpotLightTexture>,
    )>,
    mut tails: Query<Lit<PointLight>, (With<TailLamp>, Without<HeadLamp>, Without<DashLamp>)>,
    mut dashes: Query<Lit<PointLight>, (With<DashLamp>, Without<HeadLamp>, Without<TailLamp>)>,
) {
    let show = |visibility: &mut Visibility, lit: bool| {
        let wanted = if lit {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
    };
    let lamps_of = |parent: &ChildOf| {
        let (vehicle, cab, state) = vehicles.get(parent.parent()).ok()?;
        let chassis = defs.get(vehicle.def).chassis.as_ref()?;
        Some((&chassis.controls.lamps, cab, state))
    };
    for (entity, lamp, parent, mut light, mut transform, mut visibility, masked) in &mut heads {
        let Some((lamps, cab, state)) = lamps_of(parent) else {
            continue;
        };
        // A headlamp broken in a crash stays dark (handoff V7): the
        // left is the one on the -X side.
        let side = usize::from(transform.translation.x > 0.0);
        let whole = state.is_none_or(|state| state.lamps[side]);
        show(&mut visibility, cab.head > 0 && whole);
        if cab.head == 0 || !whole {
            continue;
        }
        let dipped = cab.head == 1;
        let beam = if dipped { &lamps.dim } else { &lamps.bright };
        let (inner, outer, dip) = cone(beam, dipped);
        // The mask spreads the lamp's light over the part of the cone it
        // lets through; the cone's own share of the sphere is Bevy's.
        let wanted = SpotLight {
            intensity: beam.lumens * cab.lamp_share,
            range: beam.range,
            inner_angle: inner,
            outer_angle: outer,
            shadow_maps_enabled: lamp.0 < shadowed(tier.0),
            ..*light
        };
        if light.intensity != wanted.intensity
            || light.range != wanted.range
            || light.outer_angle != wanted.outer_angle
            || light.shadow_maps_enabled != wanted.shadow_maps_enabled
        {
            *light = wanted;
        }
        let aim = Quat::from_rotation_x(-dip);
        if transform.rotation != aim {
            transform.rotation = aim;
        }
        match (dipped, masked, &mask) {
            (true, false, Some(mask)) => {
                commands.entity(entity).insert(SpotLightTexture {
                    image: mask.0.clone(),
                });
            }
            (false, true, _) => {
                commands.entity(entity).remove::<SpotLightTexture>();
            }
            _ => {}
        }
    }
    for (parent, mut light, mut visibility) in &mut tails {
        let Some((lamps, cab, _)) = lamps_of(parent) else {
            continue;
        };
        show(&mut visibility, cab.tail > 0);
        let lumens = match cab.tail {
            0 => 0.0,
            1 => lamps.tail_lumens,
            _ => lamps.brake_lumens,
        } * cab.lamp_share;
        if light.intensity != lumens {
            light.intensity = lumens;
        }
    }
    for (parent, mut light, mut visibility) in &mut dashes {
        let Some((lamps, cab, _)) = lamps_of(parent) else {
            continue;
        };
        show(&mut visibility, cab.head > 0);
        let lumens = lamps.dash_lumens * cab.lamp_share;
        if light.intensity != lumens {
            light.intensity = lumens;
        }
    }
}

/// The lenses of one level: the mesh, its material dark and at each of
/// its lit states.
#[derive(Component, Debug, Default)]
struct Lenses(Vec<Glass>);

#[derive(Debug)]
struct Glass {
    mesh: Entity,
    /// Which lamp: 0 the headlamps, 1 the tail lamps, 2 the indicators'
    /// tell-tale, 3 the hazard switch, 4 and 5 the indicator lamps
    /// outside on the left and on the right.
    lamp: usize,
    dark: Handle<StandardMaterial>,
    lit: Vec<Handle<StandardMaterial>>,
}

/// The first of the lamps the data lists itself (`Lamps::more`), as a
/// lens's `lamp`.
const MORE: usize = 6;

/// A level whose maps are bound and whose lenses have not been looked for.
type NewLevel = (With<VehicleLevel>, With<BoundTextures>, Without<Lenses>);

/// The mesh under `node` with the lens's material: where the lens names
/// a node to be near, the smallest whose bounds hold that node.
fn lens_mesh(
    lens: &Lens,
    rig: &LevelRig,
    children: &Query<&Children>,
    named: &Query<(
        &GltfMaterialName,
        &MeshMaterial3d<StandardMaterial>,
        Option<&Aabb>,
    )>,
    places: &Query<&Transform>,
) -> Result<Vec<(Entity, Handle<StandardMaterial>)>, ()> {
    // A coarser level may not have the node.
    let Some(&node) = rig.nodes.get(&lens.node) else {
        return Ok(Vec::new());
    };
    let near = match &lens.near {
        Some(near) => match rig.nodes.get(near).and_then(|&at| places.get(at).ok()) {
            Some(place) => Some(place.translation),
            None => return Ok(Vec::new()),
        },
        None => None,
    };
    let mut found: Vec<(Entity, Handle<StandardMaterial>, f32)> = Vec::new();
    for mesh in children.iter_descendants(node) {
        let Ok((name, material, bounds)) = named.get(mesh) else {
            continue;
        };
        if name.0 != lens.material {
            continue;
        }
        let Some(near) = near else {
            found.push((mesh, material.0.clone(), 0.0));
            continue;
        };
        // The bounds come a frame after the mesh: wait for them.
        let bounds = bounds.ok_or(())?;
        let off = (Vec3::from(bounds.center) - near).abs() - Vec3::from(bounds.half_extents);
        if off.max_element() <= 0.05 {
            let size = bounds.half_extents;
            found.push((mesh, material.0.clone(), size.x * size.y * size.z));
        }
    }
    if near.is_some() {
        found.sort_by(|a, b| a.2.total_cmp(&b.2));
        found.truncate(1);
    }
    Ok(found
        .into_iter()
        .map(|(mesh, material, _)| (mesh, material))
        .collect())
}

/// The triangles of a mesh on each side of its X = 0, as two meshes with
/// the same vertices: left (-X) and right. None if the mesh cannot be
/// read or is not a list of indexed triangles.
pub fn split_sides(mesh: &Mesh) -> Option<(Mesh, Mesh)> {
    let positions = mesh
        .try_attribute(Mesh::ATTRIBUTE_POSITION)
        .ok()?
        .as_float3()?;
    let indices: Vec<u32> = mesh
        .try_indices()
        .ok()?
        .iter()
        .map(|index| index as u32)
        .collect();
    let (mut left, mut right) = (Vec::new(), Vec::new());
    for triangle in indices.as_chunks::<3>().0 {
        let across: f32 = triangle
            .iter()
            .map(|&index| positions.get(index as usize).map_or(0.0, |at| at[0]))
            .sum();
        if across < 0.0 {
            left.extend_from_slice(triangle);
        } else {
            right.extend_from_slice(triangle);
        }
    }
    let side = |indices: Vec<u32>| {
        let mut side = mesh.clone();
        side.try_insert_indices(Indices::U32(indices)).ok()?;
        Some(side)
    };
    Some((side(left)?, side(right)?))
}

/// Finds the lenses in a level that has just arrived with its maps
/// bound, and makes a dark copy of each one's material and a glowing one
/// for each of its lit states.
#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
fn find_lenses(
    mut commands: Commands,
    defs: Res<Definitions>,
    vehicles: Query<&Vehicle>,
    levels: Query<(Entity, &ChildOf, &LevelRig), NewLevel>,
    children: Query<&Children>,
    named: Query<(
        &GltfMaterialName,
        &MeshMaterial3d<StandardMaterial>,
        Option<&Aabb>,
    )>,
    places: Query<&Transform>,
    whole: Query<(&Mesh3d, &ChildOf)>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut split: ResMut<SplitMeshes>,
) {
    'levels: for (holder, parent, rig) in &levels {
        let Some(lamps) = vehicles
            .get(parent.parent())
            .ok()
            .and_then(|vehicle| defs.get(vehicle.def).chassis.as_ref())
            .map(|chassis| &chassis.controls.lamps)
        else {
            commands.entity(holder).insert(Lenses::default());
            continue;
        };
        let turn = lamps.turn_lens.as_slice();
        let hazard = lamps.hazard_lens.as_slice();
        let wanted: [(&[Lens], &[(f32, f32, f32)]); 5] = [
            (&lamps.head_lens, &lamps.head_glow),
            (&lamps.tail_lens, &lamps.tail_glow),
            (turn, std::slice::from_ref(&lamps.turn_glow)),
            (hazard, std::slice::from_ref(&lamps.hazard_glow)),
            (&lamps.signal_lens, std::slice::from_ref(&lamps.signal_glow)),
        ];
        // The lamps after those, in the data's order.
        let more = lamps
            .more
            .iter()
            .map(|group| (&group.lens[..], std::slice::from_ref(&group.glow)));
        let mut lenses = Vec::new();
        for (lamp, (list, glows)) in wanted.into_iter().chain(more).enumerate() {
            for lens in list {
                let Ok(found) = lens_mesh(lens, rig, &children, &named, &places) else {
                    continue 'levels;
                };
                for (mesh, material) in found {
                    let Some(source) = materials.get(&material).cloned() else {
                        continue 'levels;
                    };
                    // A material with a map of where it glows comes lit
                    // from the file: dark is a copy that does not glow.
                    let dark = if lens.mapped || lamp > 4 {
                        materials.add(StandardMaterial {
                            emissive: LinearRgba::BLACK,
                            ..source.clone()
                        })
                    } else {
                        material
                    };
                    let lit: Vec<_> = glows
                        .iter()
                        .map(|&(red, green, blue)| {
                            materials.add(StandardMaterial {
                                emissive: LinearRgba::rgb(red, green, blue),
                                emissive_texture: source
                                    .emissive_texture
                                    .clone()
                                    .filter(|_| lens.mapped),
                                ..source.clone()
                            })
                        })
                        .collect();
                    // The indicators outside: the mesh becomes its left
                    // side and a new one beside it its right.
                    let other = (lamp == 4)
                        .then(|| {
                            let (whole, parent) = whole.get(mesh).ok()?;
                            let sides = match split.0.get(&whole.id()) {
                                Some(sides) => sides.clone(),
                                None => {
                                    let (left, right) = split_sides(meshes.get(&whole.0)?)?;
                                    let sides = (meshes.add(left), meshes.add(right));
                                    split.0.insert(whole.id(), sides.clone());
                                    sides
                                }
                            };
                            commands.entity(mesh).insert(Mesh3d(sides.0));
                            let place = places.get(mesh).copied().unwrap_or_default();
                            Some(
                                commands
                                    .spawn((
                                        Name::new("Indicators, right"),
                                        Mesh3d(sides.1),
                                        MeshMaterial3d(dark.clone()),
                                        place,
                                        ChildOf(parent.parent()),
                                    ))
                                    .id(),
                            )
                        })
                        .flatten();
                    if let Some(right) = other {
                        lenses.push(Glass {
                            mesh: right,
                            lamp: 5,
                            dark: dark.clone(),
                            lit: lit.clone(),
                        });
                    }
                    lenses.push(Glass {
                        mesh,
                        // The listed lamps come after the two sides of
                        // the indicators.
                        lamp: if lamp > 4 { lamp + 1 } else { lamp },
                        dark,
                        lit,
                    });
                }
            }
        }
        commands.entity(holder).insert(Lenses(lenses));
    }
}

fn light_lenses(
    defs: Res<Definitions>,
    vehicles: Query<(&Cab, &Vehicle, &EngineState)>,
    levels: Query<(&ChildOf, &Lenses)>,
    mut meshes: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    for (parent, lenses) in &levels {
        let Ok((cab, vehicle, engine)) = vehicles.get(parent.parent()) else {
            continue;
        };
        let more = defs
            .get(vehicle.def)
            .chassis
            .as_ref()
            .map_or(&[][..], |chassis| &chassis.controls.lamps.more[..]);
        let alive = cab.lamp_share > 0.0;
        let states = [
            usize::from(cab.head),
            usize::from(cab.tail),
            usize::from(cab.turn_lit.0 || cab.turn_lit.1),
            usize::from(cab.turn_lit.0 || cab.turn_lit.1),
            usize::from(cab.turn_lit.0),
            usize::from(cab.turn_lit.1),
        ];
        for glass in &lenses.0 {
            let Ok(mut material) = meshes.get_mut(glass.mesh) else {
                continue;
            };
            let state = match states.get(glass.lamp) {
                Some(&state) => state,
                None => usize::from(
                    alive
                        && match more.get(glass.lamp - MORE).map(|group| group.by) {
                            Some(LitBy::Lights) => cab.head > 0,
                            Some(LitBy::Bright) => cab.head > 1,
                            Some(LitBy::Brake) => cab.tail == 2,
                            Some(LitBy::Reverse) => engine.ignition && engine.gear == Gear::Reverse,
                            Some(LitBy::Nothing) | None => false,
                        },
                ),
            };
            let wanted = match state {
                0 => &glass.dark,
                state => &glass.lit[(state - 1).min(glass.lit.len() - 1)],
            };
            if material.0 != *wanted {
                material.0 = wanted.clone();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Nothing above the cut-off, light below it, most of it just under
    /// the cut-off straight ahead, and a dark border.
    #[test]
    fn the_dipped_mask_cuts_off_flat() {
        let dip = 1.6;
        let tan = |degrees: f32| degrees.to_radians().tan();
        for across in [-30.0, -10.0, 0.0, 10.0, 30.0] {
            assert_eq!(dipped_share(tan(across), tan(0.0), dip), 0.0);
            assert_eq!(dipped_share(tan(across), tan(-1.5), dip), 0.0);
            assert!(dipped_share(tan(across), tan(-3.0), dip) > 0.0);
        }
        let hot = dipped_share(0.0, tan(-2.4), dip);
        assert!(hot > 0.9, "{hot}");
        assert!(dipped_share(0.0, tan(-20.0), dip) < 0.5 * hot);
        assert!(dipped_share(tan(30.0), tan(-2.4), dip) < 0.5 * hot);
        assert_eq!(dipped_share(tan(39.5), tan(-2.4), dip), 0.0);
        assert_eq!(dipped_share(0.0, tan(-39.5), dip), 0.0);
        // The whole border of the image is black.
        let image = dipped_mask(dip);
        let data = image.data.as_ref().unwrap();
        for at in 0..MASK_SIZE {
            for texel in [
                at,
                (MASK_SIZE - 1) * MASK_SIZE + at,
                at * MASK_SIZE,
                at * MASK_SIZE + MASK_SIZE - 1,
            ] {
                assert_eq!(data[texel], 0);
            }
        }
    }

    /// A mesh cut along its middle keeps every triangle, each on its own
    /// side.
    #[test]
    fn a_mesh_is_cut_into_its_sides() {
        use bevy::mesh::PrimitiveTopology;
        let corner = |x: f32| [[x, 0.0, 0.0], [x + 0.1, 0.0, 0.0], [x, 0.1, 0.0]];
        let positions: Vec<[f32; 3]> = [corner(-0.8), corner(0.7), corner(-0.6)].concat();
        let mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_indices(Indices::U16((0..9).collect()));
        let (left, right) = split_sides(&mesh).unwrap();
        let list = |mesh: &Mesh| mesh.indices().unwrap().iter().collect::<Vec<_>>();
        assert_eq!(list(&left), [0, 1, 2, 6, 7, 8]);
        assert_eq!(list(&right), [3, 4, 5]);
        assert_eq!(left.count_vertices(), 9);
    }

    #[test]
    fn shadows_follow_the_tier() {
        assert_eq!(shadowed(GraphicsQuality::Low), 0);
        assert_eq!(shadowed(GraphicsQuality::High), 1);
        assert_eq!(shadowed(GraphicsQuality::Ultra), 2);
    }
}
