/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Draws the weapon effects (handoff W5): each sheet's quads are one
//! mesh, made again each frame they change, turned to the camera here
//! on the CPU. The glow sheet is added to the picture and not lit; the
//! dust sheet is lit and blended; the marks lie on their surfaces. A
//! mesh always has room for its whole pool, so its size never changes;
//! the quads that are not in use have no size.
//!
//! The sheets are their files' (`file`, handoff W6b) or, without them,
//! the stand-ins. A sheet from a file is drawn `sheets` times as bright
//! (`weapon_effects.ron`), and where its cells have their own colour a
//! quad's tint only makes them brighter or darker. The marks from a
//! file have their relief: a normal map, and tangents on their mesh.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use super::{
    Counts, Effects, EffectsTuning,
    file::{self, Loaded},
    impact::{Mark, Marks},
    pool::{Facing, Particle, Pool},
    sheet::{self, Sheet, cell_uv},
};
use crate::{
    core::{TextureQuality, tiered_textures::tier_name},
    render::MainCamera,
};

/// Who looks: where from, and which ways are right and up to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    pub at: Vec3,
    pub right: Vec3,
    pub up: Vec3,
}

/// The vertices of a mesh of quads, four a quad.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Buffers {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub colours: Vec<[f32; 4]>,
    /// Which way a sheet's u runs on each quad, for a mesh that is drawn
    /// with a normal map; none for one that is not.
    pub tangents: Vec<[f32; 4]>,
}

impl Buffers {
    pub fn clear(&mut self) {
        self.positions.clear();
        self.normals.clear();
        self.uvs.clear();
        self.colours.clear();
        self.tangents.clear();
    }

    pub fn quad(&mut self, corners: [Vec3; 4], normal: Vec3, cell: u8, colour: [f32; 4]) {
        let (least, most) = cell_uv(cell);
        // Bottom left, bottom right, top right, top left; a sheet's v
        // runs down.
        let uvs = [
            [least.x, most.y],
            [most.x, most.y],
            [most.x, least.y],
            [least.x, least.y],
        ];
        for (corner, uv) in corners.into_iter().zip(uvs) {
            self.positions.push(corner.to_array());
            self.normals.push(normal.to_array());
            self.uvs.push(uv);
            self.colours.push(colour);
        }
    }

    /// Fills what is left of `quads` quads with quads of no size.
    pub fn pad(&mut self, quads: usize) {
        let all = quads * 4;
        self.positions.resize(all, [0.0; 3]);
        self.normals.resize(all, [0.0, 1.0, 0.0]);
        self.uvs.resize(all, [0.0; 2]);
        self.colours.resize(all, [0.0; 4]);
        if !self.tangents.is_empty() {
            self.tangents.resize(all, FLAT);
        }
    }
}

/// The tangent of a quad of no size.
const FLAT: [f32; 4] = [1.0, 0.0, 0.0, 1.0];

/// The corners of a quad in the world: bottom left, bottom right, top
/// right, top left. `at` and `line` are the particle's place and the
/// line it lies along (if it does), in the world.
pub fn corners(particle: &Particle, at: Vec3, line: Option<Vec3>, eye: &Eye) -> [Vec3; 4] {
    let half = particle.width() * 0.5;
    match line {
        None => {
            let (sin, cos) = particle.roll.sin_cos();
            let right = (eye.right * cos + eye.up * sin) * half;
            let up = (eye.up * cos - eye.right * sin) * half;
            [
                at - right - up,
                at + right - up,
                at + right + up,
                at - right + up,
            ]
        }
        Some(line) => {
            let long = line * particle.width() * particle.long;
            // Turned about its line to whoever looks.
            let side = line.cross(eye.at - at).normalize_or(eye.up) * half;
            let from = match particle.facing {
                Facing::Flying => at - long * 0.5,
                Facing::Standing => {
                    // Its foot on its place, as wide as it is high.
                    let high = line * particle.width();
                    return [at - side, at + side, at + side + high, at - side + high];
                }
                _ => at,
            };
            [
                from - side,
                from + long - side,
                from + long + side,
                from + side,
            ]
        }
    }
}

/// Makes the quads of a pool. `placed` gives where an anchor is in the
/// world; a quad whose anchor is gone is not drawn. Gives how many
/// there are.
pub fn fill(
    pool: &Pool,
    eye: &Eye,
    placed: impl Fn(Entity) -> Option<GlobalTransform>,
    lit: bool,
    out: &mut Buffers,
) -> usize {
    fill_tinted(pool, eye, placed, lit, |particle| particle.colour, out)
}

/// How bright a linear colour is.
fn brightness(colour: Vec3) -> f32 {
    colour.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}

/// The tint of a quad on a sheet: its own, or, where the sheet is a
/// file's and the cell has its own colour, a grey as bright.
pub fn tint_of(sheet: Sheet, from_file: bool, particle: &Particle) -> Vec3 {
    if from_file && sheet::own_colour(sheet, particle.cell()) {
        Vec3::splat(brightness(particle.colour))
    } else {
        particle.colour
    }
}

/// [`fill`], each quad tinted as `tint` says.
pub fn fill_tinted(
    pool: &Pool,
    eye: &Eye,
    placed: impl Fn(Entity) -> Option<GlobalTransform>,
    lit: bool,
    tint: impl Fn(&Particle) -> Vec3,
    out: &mut Buffers,
) -> usize {
    out.clear();
    let mut drawn = 0;
    for particle in pool.live() {
        let own_line = match particle.facing {
            Facing::Eye => None,
            Facing::Along(line) => Some(line),
            Facing::Flying => Some(particle.velocity.normalize_or(Vec3::Y)),
            Facing::Standing => Some(Vec3::Y),
        };
        let (at, line) = match particle.anchor {
            None => (particle.at, own_line),
            Some(anchor) => {
                let Some(placed) = placed(anchor) else {
                    continue;
                };
                let affine = placed.affine();
                (
                    affine.transform_point3(particle.at),
                    own_line.map(|line| affine.transform_vector3(line).normalize_or(Vec3::Y)),
                )
            }
        };
        let shows = particle.shows();
        if shows <= 0.0 {
            continue;
        }
        // What is lit takes the light of the sky and of the side it is
        // seen from.
        let normal = if lit {
            ((eye.at - at).normalize_or(Vec3::Y) + Vec3::Y).normalize_or(Vec3::Y)
        } else {
            Vec3::Y
        };
        let tint = tint(particle);
        let colour = [tint.x, tint.y, tint.z, shows];
        out.quad(
            corners(particle, at, line, eye),
            normal,
            particle.cell(),
            colour,
        );
        drawn += 1;
    }
    out.pad(pool.most());
    drawn
}

/// Makes the quads of the marks, each flat on its surface and `lift`
/// off it, with the way its sheet's u runs for its relief.
pub fn fill_marks(marks: &[Mark], most: usize, lift: f32, out: &mut Buffers) {
    out.clear();
    for mark in marks {
        let (a, b) = mark.normal.any_orthonormal_pair();
        let (sin, cos) = mark.roll.sin_cos();
        let half = mark.size * 0.5;
        let right = (a * cos + b * sin) * half;
        // Wound so that it faces out of the surface.
        let up = mark.normal.cross(right);
        let at = mark.at + mark.normal * lift;
        out.quad(
            [
                at - right - up,
                at + right - up,
                at + right + up,
                at - right + up,
            ],
            mark.normal,
            mark.cell,
            [1.0; 4],
        );
        // Up on the sheet is the normal crossed with this: the relief's
        // green is up, as it came.
        let along = right.normalize_or(a);
        out.tangents.extend([[along.x, along.y, along.z, 1.0]; 4]);
    }
    out.pad(most);
}

/// A mesh with room for `quads` quads, none of them of any size.
pub fn mesh(quads: usize) -> Mesh {
    mesh_of(quads, false)
}

/// [`mesh`], with tangents if it is to be drawn with a normal map.
pub fn mesh_of(quads: usize, tangents: bool) -> Mesh {
    let mut buffers = Buffers::default();
    if tangents {
        buffers.tangents.push(FLAT);
    }
    buffers.pad(quads);
    let indices = (0..quads as u16)
        .flat_map(|quad| {
            let first = quad * 4;
            [first, first + 1, first + 2, first, first + 2, first + 3]
        })
        .collect();
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_indices(Indices::U16(indices));
    put(&mut mesh, &buffers);
    mesh
}

/// Puts the vertices of a frame into a mesh of quads.
pub fn put(mesh: &mut Mesh, buffers: &Buffers) {
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, buffers.positions.clone());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, buffers.normals.clone());
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, buffers.uvs.clone());
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, buffers.colours.clone());
    // A mesh with tangents keeps them; an empty frame leaves them be.
    if buffers.tangents.len() == buffers.positions.len() {
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, buffers.tangents.clone());
    }
}

/// The mesh of one sheet.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn(pub Sheet);

/// The meshes, and whether each had anything in it when it was last
/// made.
#[derive(Resource, Default)]
pub struct Meshes {
    glow: Handle<Mesh>,
    dust: Handle<Mesh>,
    marks: Handle<Mesh>,
    had: [bool; 2],
    buffers: Buffers,
}

pub(super) fn setup(
    mut commands: Commands,
    tuning: Res<EffectsTuning>,
    (asset_server, quality): (Res<AssetServer>, Option<Res<TextureQuality>>),
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let limits = &tuning.limits;
    let tier = tier_name(quality.map_or_else(default, |quality| quality.0));
    let mut made = Meshes::default();
    let mut loaded = Loaded::default();
    for (kind, quads, gain) in [
        (Sheet::Glow, limits.glow, tuning.sheets.glow),
        (Sheet::Dust, limits.dust, tuning.sheets.dust),
        (Sheet::Mark, limits.marks, tuning.sheets.mark),
    ] {
        let (texture, cell) = file::load(kind, tier, &asset_server, &mut images);
        loaded.set(kind, cell);
        // The gains make up for what a file's sheet is against the
        // stand-in: the stand-in is drawn as it is.
        let gain = if cell.is_some() { gain } else { 1.0 };
        let relief = match (kind, cell) {
            (Sheet::Mark, Some(cell)) => file::relief(tier, cell, &asset_server),
            _ => None,
        };
        loaded.relief |= relief.is_some();
        let base = StandardMaterial {
            base_color: LinearRgba::rgb(gain, gain, gain).into(),
            base_color_texture: Some(texture),
            normal_map_texture: relief,
            double_sided: true,
            cull_mode: None,
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            ..default()
        };
        let material = materials.add(match kind {
            // Added to the picture, and its own light: the haze does
            // not dim it and nothing lights it.
            Sheet::Glow => StandardMaterial {
                unlit: true,
                fog_enabled: false,
                alpha_mode: AlphaMode::Add,
                ..base
            },
            Sheet::Dust => StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                ..base
            },
            // Drawn a little toward the eye, so that the surface it is
            // on does not show through it.
            Sheet::Mark => StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                depth_bias: 16.0,
                ..base
            },
        });
        let handle = meshes.add(mesh_of(quads, kind == Sheet::Mark));
        match kind {
            Sheet::Glow => made.glow = handle.clone(),
            Sheet::Dust => made.dust = handle.clone(),
            Sheet::Mark => made.marks = handle.clone(),
        }
        commands.spawn((
            Name::new(format!("Weapon effects: {kind:?}")),
            Drawn(kind),
            Mesh3d(handle),
            MeshMaterial3d(material),
            Transform::IDENTITY,
            // The quads are anywhere, and they are in the world's own
            // space: the mesh has no bounds worth testing.
            NoFrustumCulling,
            NotShadowCaster,
            Visibility::Hidden,
        ));
    }
    info!(
        "weapon effects: cells of {} (glow), {} (dust), {} (marks) texels{}",
        loaded.cell(Sheet::Glow),
        loaded.cell(Sheet::Dust),
        loaded.cell(Sheet::Mark),
        if loaded.relief {
            ", the marks with their relief"
        } else {
            ""
        }
    );
    commands.insert_resource(loaded);
    commands.insert_resource(made);
}

/// Makes the meshes for the frame, once everything is where it is.
pub(super) fn draw(
    (tuning, effects): (Res<EffectsTuning>, Res<Effects>),
    mut marks: ResMut<Marks>,
    (made, loaded): (Option<ResMut<Meshes>>, Option<Res<Loaded>>),
    mut counts: ResMut<Counts>,
    mut meshes: ResMut<Assets<Mesh>>,
    (camera, anchors): (
        Query<&GlobalTransform, With<MainCamera>>,
        Query<&GlobalTransform>,
    ),
    mut shown: Query<(&Drawn, &mut Visibility)>,
) {
    let Some(mut made) = made else {
        return;
    };
    let Some(camera) = camera.iter().next() else {
        return;
    };
    let eye = Eye {
        at: camera.translation(),
        right: *camera.right(),
        up: *camera.up(),
    };
    let made = &mut *made;
    let loaded = loaded.map_or_else(default, |loaded| *loaded);
    let mut live = [0; 2];
    for (index, (pool, handle, lit, sheet)) in [
        (&effects.glow, &made.glow, false, Sheet::Glow),
        (&effects.dust, &made.dust, true, Sheet::Dust),
    ]
    .into_iter()
    .enumerate()
    {
        // An empty pool that was empty last time is as it was drawn.
        let has = !pool.live().is_empty();
        if !has && !made.had[index] {
            continue;
        }
        made.had[index] = has;
        let from_file = loaded.is_file(sheet);
        live[index] = fill_tinted(
            pool,
            &eye,
            |anchor| anchors.get(anchor).ok().copied(),
            lit,
            |particle| tint_of(sheet, from_file, particle),
            &mut made.buffers,
        );
        if let Some(mut mesh) = meshes.get_mut(handle) {
            put(&mut mesh, &made.buffers);
        }
    }
    if marks.changed {
        marks.changed = false;
        fill_marks(
            marks.live(),
            marks.most(),
            tuning.impacts.mark_lift_m,
            &mut made.buffers,
        );
        if let Some(mut mesh) = meshes.get_mut(&made.marks) {
            put(&mut mesh, &made.buffers);
        }
    }
    let next = Counts {
        glow: live[0],
        dust: live[1],
        lights: counts.lights,
        marks: marks.live().len(),
    };
    if *counts != next {
        *counts = next;
    }
    for (drawn, mut visibility) in &mut shown {
        let wanted = match drawn.0 {
            Sheet::Glow => made.had[0],
            Sheet::Dust => made.had[1],
            Sheet::Mark => !marks.live().is_empty(),
        };
        let wanted = if wanted {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *visibility != wanted {
            *visibility = wanted;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::weapon::effects::pool::Frames;

    fn eye() -> Eye {
        Eye {
            at: Vec3::new(0.0, 1.6, 0.0),
            right: Vec3::X,
            up: Vec3::Y,
        }
    }

    /// A quad that faces the eye is square to it and as wide as its
    /// particle; a jet starts at its place and lies along its line; a
    /// spark has its middle on its place. All of them face the eye.
    #[test]
    fn quads_face_the_eye() {
        let eye = eye();
        let at = Vec3::new(0.0, 1.6, -5.0);
        let ball = Particle {
            size: (0.2, 0.2),
            roll: 0.7,
            ..default()
        };
        let quad = corners(&ball, at, None, &eye);
        let middle = quad.iter().sum::<Vec3>() / 4.0;
        assert!((middle - at).length() < 1e-5);
        assert!((quad[1] - quad[0]).length() - 0.2 < 1e-5);
        for corner in quad {
            assert!((corner.z - at.z).abs() < 1e-5, "flat to the eye");
        }
        // Wound against the clock, seen from the eye.
        let facing = (quad[1] - quad[0]).cross(quad[2] - quad[0]);
        assert!(facing.dot(eye.at - at) > 0.0);

        let jet = Particle {
            size: (0.06, 0.06),
            long: 2.5,
            facing: Facing::Along(Vec3::X),
            ..default()
        };
        let quad = corners(&jet, at, Some(Vec3::X), &eye);
        assert!(((quad[0] + quad[3]) * 0.5 - at).length() < 1e-5);
        let tip = (quad[1] + quad[2]) * 0.5;
        assert!((tip - (at + Vec3::X * 0.15)).length() < 1e-5, "{tip}");
        assert!(((quad[3] - quad[0]).length() - 0.06).abs() < 1e-5);

        let spark = Particle {
            size: (0.01, 0.01),
            long: 8.0,
            facing: Facing::Flying,
            velocity: Vec3::Y * 5.0,
            ..default()
        };
        let quad = corners(&spark, at, Some(Vec3::Y), &eye);
        let middle = quad.iter().sum::<Vec3>() / 4.0;
        assert!((middle - at).length() < 1e-5);
        assert!(((quad[1] - quad[0]).length() - 0.08).abs() < 1e-5);
    }

    /// A mesh always has its pool's whole size, the quads in use first;
    /// one on an anchor is where the anchor is, and is left out when
    /// the anchor is gone.
    #[test]
    fn a_mesh_holds_its_whole_pool() {
        let mut pool = Pool::new(8);
        let anchor = Entity::from_raw_u32(7).unwrap();
        pool.add(Particle {
            at: Vec3::new(0.0, 0.0, -0.5),
            anchor: Some(anchor),
            frames: Frames {
                first: 9,
                frames: 1,
            },
            ..default()
        });
        pool.add(Particle {
            at: Vec3::new(1.0, 1.0, -3.0),
            colour: Vec3::new(4.0, 3.0, 2.0),
            alpha: 0.5,
            ..default()
        });
        let mut out = Buffers::default();
        let rifle = GlobalTransform::from(Transform::from_xyz(10.0, 1.0, 0.0));
        let drawn = fill(&pool, &eye(), |_| Some(rifle), false, &mut out);
        assert_eq!(drawn, 2);
        assert_eq!(out.positions.len(), 32);
        assert_eq!(out.colours.len(), 32);
        let middle = (Vec3::from(out.positions[0]) + Vec3::from(out.positions[2])) * 0.5;
        assert!(
            (middle - Vec3::new(10.0, 1.0, -0.5)).length() < 1e-5,
            "{middle}"
        );
        assert_eq!(out.uvs[3], [0.125, 0.125]);
        assert_eq!(out.colours[4], [4.0, 3.0, 2.0, 0.5]);
        assert_eq!(out.positions[8], [0.0; 3]);
        assert_eq!(fill(&pool, &eye(), |_| None, false, &mut out), 1);
        assert_eq!(out.positions.len(), 32);

        let mesh = mesh(8);
        assert_eq!(mesh.count_vertices(), 32);
        assert_eq!(mesh.indices().unwrap().len(), 48);
    }

    /// A mark lies flat on its surface, a little off it, facing out.
    #[test]
    fn a_mark_lies_on_its_surface() {
        let normal = Vec3::new(1.0, 0.0, 1.0).normalize();
        let mark = Mark {
            at: Vec3::new(2.0, 1.0, -4.0),
            normal,
            roll: 1.1,
            size: 0.06,
            cell: 17,
        };
        let mut out = Buffers::default();
        fill_marks(&[mark], 4, 0.003, &mut out);
        assert_eq!(out.positions.len(), 16);
        let quad: Vec<Vec3> = out.positions[..4].iter().map(|p| Vec3::from(*p)).collect();
        for corner in &quad {
            let off = (*corner - mark.at).dot(normal);
            assert!((off - 0.003).abs() < 1e-5, "{off}");
        }
        assert!(((quad[1] - quad[0]).length() - 0.06).abs() < 1e-5);
        assert!(((quad[3] - quad[0]).length() - 0.06).abs() < 1e-5);
        let facing = (quad[1] - quad[0]).cross(quad[2] - quad[0]);
        assert!(facing.dot(normal) > 0.0);
        assert_eq!(out.normals[0], normal.to_array());
        // Its relief: u runs along its bottom, and up on the sheet is
        // the normal crossed with that.
        assert_eq!(out.tangents.len(), 16);
        let along = Vec3::from_slice(&out.tangents[0][..3]);
        assert!((along - (quad[1] - quad[0]).normalize()).length() < 1e-5);
        let up = normal.cross(along) * out.tangents[0][3];
        assert!((up - (quad[3] - quad[0]).normalize()).length() < 1e-5);
        assert_eq!(out.tangents[4], FLAT);
        let mut mesh = mesh_of(4, true);
        assert!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
        put(&mut mesh, &out);
        assert_eq!(mesh.count_vertices(), 16);
        // No marks: the mesh keeps its tangents.
        fill_marks(&[], 4, 0.003, &mut out);
        assert!(out.tangents.is_empty());
        put(&mut mesh, &out);
        assert!(mesh.attribute(Mesh::ATTRIBUTE_TANGENT).is_some());
        assert!(super::mesh(4).attribute(Mesh::ATTRIBUTE_TANGENT).is_none());
    }

    /// Water thrown up stands on its place, as wide as it is high, and
    /// faces whoever looks. On a sheet from a file a cell with its own
    /// colour takes a tint as brightness only; a grey cell, and every
    /// cell of a stand-in, takes the tint.
    #[test]
    fn spray_stands_and_keeps_its_colour() {
        let eye = eye();
        let at = Vec3::new(1.0, 0.0, -6.0);
        let spray = Particle {
            size: (0.5, 0.5),
            facing: Facing::Standing,
            colour: Vec3::new(0.2, 0.6, 0.4),
            frames: Frames {
                first: sheet::dust::SPRAY.first,
                frames: 1,
            },
            ..default()
        };
        let quad = corners(&spray, at, Some(Vec3::Y), &eye);
        assert!(((quad[0] + quad[1]) * 0.5 - at).length() < 1e-5);
        assert!(((quad[3] - quad[0]) - Vec3::Y * 0.5).length() < 1e-5);
        assert!(((quad[1] - quad[0]).length() - 0.5).abs() < 1e-5);
        let facing = (quad[1] - quad[0]).cross(quad[2] - quad[0]);
        assert!(facing.dot(eye.at - at) > 0.0);

        let grey = tint_of(Sheet::Dust, true, &spray);
        assert!(grey.x == grey.y && grey.y == grey.z);
        assert!((grey.x - 0.5006).abs() < 1e-3, "{grey}");
        assert_eq!(tint_of(Sheet::Dust, false, &spray), spray.colour);
        let smoke = Particle {
            frames: Frames {
                first: sheet::dust::SMOKE.first,
                frames: 4,
            },
            ..spray
        };
        assert_eq!(tint_of(Sheet::Dust, true, &smoke), smoke.colour);
        assert_ne!(tint_of(Sheet::Glow, true, &smoke), smoke.colour);
    }
}
