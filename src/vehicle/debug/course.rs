/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The test course of handoff V2: flat tarmac, lanes of each surface to
//! brake on, a one-wheel bump, a kerb, a 30 degree dirt hill, a 20 degree
//! side slope and a 25 degree tarmac slope to park on. It is a debug
//! scene, not part of the world: plain coloured slabs, each saying what it
//! is made of with a `SurfaceTag`, put high above the meadow where nothing
//! is in its way. The headless checks (`vehicle::tests`) stand on the same
//! pieces, so a film and a measured result are of the same thing.
//!
//! The course's own frame: the tarmac's top is y = 0, vehicles are put
//! down facing -Z, and distances along it are towards -Z.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    physics::GameLayer,
    world::terrain::{Surface, SurfaceTag},
};

/// Where the course is put in the world: above the highest hill and the
/// trees on it.
pub const COURSE_ORIGIN: Vec3 = Vec3::new(0.0, 150.0, 200.0);

/// Marks every piece of the course.
#[derive(Component)]
pub struct CoursePiece;

/// One slab or lump of the course.
pub struct Piece {
    pub name: &'static str,
    pub surface: Surface,
    /// A box of this size, or the hull of these points.
    pub shape: PieceShape,
    /// In the course's frame.
    pub place: Transform,
}

pub enum PieceShape {
    Box(Vec3),
    Hull(Vec<Vec3>),
}

/// Thickness of the slabs, metres.
const THICK: f32 = 1.0;

/// A slab whose top face runs from `from` to `to` along its length (two
/// points in the Y-Z plane, as (z, y)) at `x`, `width` wide.
fn slab(
    name: &'static str,
    surface: Surface,
    x: f32,
    width: f32,
    from: (f32, f32),
    to: (f32, f32),
) -> Piece {
    let (dz, dy) = (to.0 - from.0, to.1 - from.1);
    let length = dz.hypot(dy);
    // Rising towards -Z is a positive turn about X.
    let tilt = Quat::from_rotation_x(dy.atan2(-dz));
    let middle = Vec3::new(x, 0.5 * (from.1 + to.1), 0.5 * (from.0 + to.0));
    Piece {
        name,
        surface,
        shape: PieceShape::Box(Vec3::new(width, THICK, length)),
        place: Transform::from_translation(middle - tilt * Vec3::Y * (0.5 * THICK))
            .with_rotation(tilt),
    }
}

/// The lanes for braking: tarmac to get up to speed on, then 100 m of the
/// surface.
pub const LANES: [(Surface, f32); 4] = [
    (Surface::Gravel, 34.0),
    (Surface::Grass, 42.0),
    (Surface::Mud, 50.0),
    (Surface::Sand, 58.0),
];
/// Where a lane's surface begins and ends.
pub const LANE_START: f32 = -150.0;
pub const LANE_END: f32 = -250.0;
/// The one-wheel bump: under the left wheels of a vehicle driving along
/// `BUMP_LINE`.
pub const BUMP_LINE: f32 = -12.0;
pub const BUMP_AT: f32 = -60.0;
pub const BUMP_HEIGHT: f32 = 0.15;
/// The kerb: the near edge of a platform across `KERB_LINE`.
pub const KERB_LINE: f32 = 12.0;
pub const KERB_AT: f32 = -40.0;
pub const KERB_HEIGHT: f32 = 0.15;
/// The hill: up 30 degrees, a flat top, down 30 degrees.
pub const HILL_LINE: f32 = 80.0;
pub const HILL_ANGLE: f32 = 30.0;
pub const HILL_HEIGHT: f32 = 5.0;
pub const HILL_TOP: f32 = 12.0;
/// The side slope: 20 degrees, falling to the right of a vehicle on it.
pub const SIDE_LINE: f32 = 104.0;
pub const SIDE_ANGLE: f32 = 20.0;
pub const SIDE_HEIGHT: f32 = 4.0;
/// The parking slope: 25 degrees of tarmac, rising towards -Z.
pub const PARK_LINE: f32 = 128.0;
pub const PARK_ANGLE: f32 = 25.0;
/// The strip: tarmac long enough to find the top speed on, beside the pad.
pub const STRIP_LINE: f32 = -44.0;
pub const STRIP_END: f32 = -3200.0;
/// The long slope: 15 degrees up towards -Z for `LONG_RUN` metres over
/// the ground in two lanes (tarmac along `LONG_LINE`, grass along
/// `LONG_GRASS_LINE`), a flat top, then 15 degrees down for `LONG_DOWN`
/// metres of tarmac.
pub const LONG_LINE: f32 = 156.0;
pub const LONG_GRASS_LINE: f32 = 164.0;
pub const LONG_ANGLE: f32 = 15.0;
pub const LONG_RUN: f32 = 60.0;
pub const LONG_TOP: f32 = 24.0;
pub const LONG_DOWN: f32 = 260.0;

/// The height of the long slope's top.
pub fn long_height() -> f32 {
    LONG_RUN * LONG_ANGLE.to_radians().tan()
}

/// The middle of the steady circle and of the slalom's first cone.
pub const CIRCLE_CENTRE: Vec3 = Vec3::new(0.0, 0.0, -130.0);
pub const CIRCLE_RADIUS: f32 = 20.0;

/// Length of the hill's slope over the ground.
pub fn hill_run() -> f32 {
    HILL_HEIGHT / HILL_ANGLE.to_radians().tan()
}

/// Every piece of the course.
pub fn pieces() -> Vec<Piece> {
    let mut pieces = vec![slab(
        "pad",
        Surface::Tarmac,
        0.0,
        60.0,
        (60.0, 0.0),
        (-700.0, 0.0),
    )];
    for (surface, x) in LANES {
        pieces.push(slab(
            "lane run-up",
            Surface::Tarmac,
            x,
            8.0,
            (60.0, 0.0),
            (LANE_START, 0.0),
        ));
        pieces.push(slab(
            "lane",
            surface,
            x,
            8.0,
            (LANE_START, 0.0),
            (LANE_END, 0.0),
        ));
        pieces.push(slab(
            "lane run-out",
            Surface::Tarmac,
            x,
            8.0,
            (LANE_END, 0.0),
            (LANE_END - 40.0, 0.0),
        ));
    }
    // The bump: 0.15 m high, ramped 0.3 m either side of a 0.3 m top, wide
    // enough for one wheel only.
    let (half, top, ramp) = (0.4, 0.15, 0.3);
    pieces.push(Piece {
        name: "bump",
        surface: Surface::Tarmac,
        shape: PieceShape::Hull(
            [-half, half]
                .into_iter()
                .flat_map(|x| {
                    [
                        Vec3::new(x, -0.05, top + ramp),
                        Vec3::new(x, BUMP_HEIGHT, top),
                        Vec3::new(x, BUMP_HEIGHT, -top),
                        Vec3::new(x, -0.05, -top - ramp),
                    ]
                })
                .collect(),
        ),
        place: Transform::from_xyz(BUMP_LINE - 0.721, 0.0, BUMP_AT),
    });
    pieces.push(Piece {
        name: "kerb",
        surface: Surface::Tarmac,
        shape: PieceShape::Box(Vec3::new(4.0, KERB_HEIGHT + 0.2, 10.0)),
        place: Transform::from_xyz(KERB_LINE, 0.5 * (KERB_HEIGHT - 0.2), KERB_AT - 5.0),
    });
    // The hill, of dirt.
    let run = hill_run();
    let dirt = Surface::Gravel;
    pieces.extend([
        slab(
            "hill approach",
            dirt,
            HILL_LINE,
            8.0,
            (40.0, 0.0),
            (0.0, 0.0),
        ),
        slab(
            "hill climb",
            dirt,
            HILL_LINE,
            8.0,
            (0.0, 0.0),
            (-run, HILL_HEIGHT),
        ),
        slab(
            "hill top",
            dirt,
            HILL_LINE,
            8.0,
            (-run, HILL_HEIGHT),
            (-run - HILL_TOP, HILL_HEIGHT),
        ),
        slab(
            "hill descent",
            dirt,
            HILL_LINE,
            8.0,
            (-run - HILL_TOP, HILL_HEIGHT),
            (-2.0 * run - HILL_TOP, 0.0),
        ),
        slab(
            "hill run-out",
            dirt,
            HILL_LINE,
            8.0,
            (-2.0 * run - HILL_TOP, 0.0),
            (-2.0 * run - HILL_TOP - 40.0, 0.0),
        ),
    ]);
    // The side slope: a slab turned about its length, so that it falls to
    // the right (+X) of a vehicle driving towards -Z.
    let lean = Quat::from_rotation_z(-SIDE_ANGLE.to_radians());
    pieces.push(Piece {
        name: "side slope",
        surface: Surface::Gravel,
        shape: PieceShape::Box(Vec3::new(14.0, THICK, 80.0)),
        place: Transform::from_translation(
            Vec3::new(SIDE_LINE, SIDE_HEIGHT, -40.0) - lean * Vec3::Y * (0.5 * THICK),
        )
        .with_rotation(lean),
    });
    let rise = 30.0 * PARK_ANGLE.to_radians().tan();
    pieces.push(slab(
        "parking slope",
        Surface::Tarmac,
        PARK_LINE,
        10.0,
        (0.0, 0.0),
        (-30.0, rise),
    ));
    pieces.push(slab(
        "strip",
        Surface::Tarmac,
        STRIP_LINE,
        10.0,
        (60.0, 0.0),
        (STRIP_END, 0.0),
    ));
    let (top, fall) = (long_height(), LONG_ANGLE.to_radians().tan());
    let over = -LONG_RUN - LONG_TOP;
    let foot = top - LONG_DOWN * fall;
    for (surface, x) in [
        (Surface::Tarmac, LONG_LINE),
        (Surface::Grass, LONG_GRASS_LINE),
    ] {
        pieces.push(slab(
            "long approach",
            surface,
            x,
            8.0,
            (30.0, 0.0),
            (0.0, 0.0),
        ));
        pieces.push(slab(
            "long slope",
            surface,
            x,
            8.0,
            (0.0, 0.0),
            (-LONG_RUN, top),
        ));
    }
    pieces.extend([
        slab(
            "long top",
            Surface::Tarmac,
            LONG_LINE + 4.0,
            16.0,
            (-LONG_RUN, top),
            (over, top),
        ),
        slab(
            "long descent",
            Surface::Tarmac,
            LONG_LINE,
            8.0,
            (over, top),
            (over - LONG_DOWN, foot),
        ),
        slab(
            "long run-out",
            Surface::Tarmac,
            LONG_LINE,
            8.0,
            (over - LONG_DOWN, foot),
            (over - LONG_DOWN - 80.0, foot),
        ),
    ]);
    pieces
}

/// The collider of a piece.
pub fn collider(piece: &Piece) -> Collider {
    match &piece.shape {
        PieceShape::Box(size) => Collider::cuboid(size.x, size.y, size.z),
        PieceShape::Hull(points) => {
            Collider::convex_hull(points).expect("the course's hulls are solid")
        }
    }
}

/// What a piece is to physics, at `origin` in the world.
pub fn body(piece: &Piece, origin: Vec3) -> impl Bundle {
    let mut place = piece.place;
    place.translation += origin;
    (
        CoursePiece,
        Name::new(format!("Course {}", piece.name)),
        RigidBody::Static,
        collider(piece),
        GameLayer::terrain(),
        SurfaceTag(piece.surface),
        place,
    )
}

fn colour(surface: Surface) -> Color {
    match surface {
        Surface::Tarmac => Color::srgb(0.16, 0.16, 0.17),
        Surface::Gravel => Color::srgb(0.38, 0.33, 0.27),
        Surface::Grass => Color::srgb(0.22, 0.30, 0.14),
        Surface::Mud => Color::srgb(0.17, 0.13, 0.10),
        Surface::Sand => Color::srgb(0.62, 0.55, 0.40),
        Surface::Snow => Color::srgb(0.85, 0.87, 0.90),
        Surface::Water => Color::srgb(0.16, 0.2, 0.22),
    }
}

/// Spawns the course with something to see: each piece a plain slab in
/// its surface's colour, and cones for the circle and the slalom.
pub fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    for piece in pieces() {
        let mesh = match &piece.shape {
            PieceShape::Box(size) => Mesh::from(Cuboid::new(size.x, size.y, size.z)),
            // The bump is the only hull: a box of its bounds, sunk so that
            // its top is the bump's, stands in for the ramps.
            PieceShape::Hull(points) => {
                let (low, high) = points.iter().fold(
                    (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
                    |(low, high), point| (low.min(*point), high.max(*point)),
                );
                let size = high - low;
                Mesh::from(Cuboid::new(size.x, size.y, size.z * 0.6))
                    .translated_by(0.5 * (low + high))
            }
        };
        let rough = if piece.name == "bump" || piece.name == "kerb" {
            Color::srgb(0.75, 0.65, 0.15)
        } else {
            colour(piece.surface)
        };
        commands.spawn((
            body(&piece, COURSE_ORIGIN),
            Mesh3d(meshes.add(mesh)),
            MeshMaterial3d(materials.add(StandardMaterial {
                base_color: rough,
                perceptual_roughness: 0.95,
                ..default()
            })),
        ));
    }
    let cone = meshes.add(Cone::new(0.18, 0.5));
    let orange = materials.add(StandardMaterial {
        base_color: Color::srgb(0.9, 0.35, 0.05),
        perceptual_roughness: 0.8,
        ..default()
    });
    let circle = (0..24).map(|i| {
        let angle = i as f32 / 24.0 * std::f32::consts::TAU;
        CIRCLE_CENTRE + Vec3::new(angle.cos(), 0.0, angle.sin()) * (CIRCLE_RADIUS - 1.6)
    });
    for at in circle.chain(slalom_cones()) {
        commands.spawn((
            CoursePiece,
            Name::new("Course cone"),
            Mesh3d(cone.clone()),
            MeshMaterial3d(orange.clone()),
            Transform::from_translation(COURSE_ORIGIN + at + Vec3::Y * 0.25),
        ));
    }
}

/// The slalom: cones along `SLALOM_LINE`, the first at `SLALOM_START`.
pub const SLALOM_LINE: f32 = -20.0;
pub const SLALOM_START: f32 = -280.0;
pub const SLALOM_SPACING: f32 = 30.0;
pub const SLALOM_CONES: usize = 7;

pub fn slalom_cones() -> impl Iterator<Item = Vec3> {
    (0..SLALOM_CONES).map(|i| Vec3::new(SLALOM_LINE, 0.0, SLALOM_START - i as f32 * SLALOM_SPACING))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ray down onto the course: the height and what is there.
    fn under(x: f32, z: f32) -> Option<(f32, Surface)> {
        pieces()
            .iter()
            .filter_map(|piece| {
                let (distance, _) = collider(piece).cast_ray(
                    piece.place.translation,
                    piece.place.rotation,
                    Vec3::new(x, 50.0, z),
                    Vec3::NEG_Y,
                    100.0,
                    true,
                )?;
                Some((50.0 - distance, piece.surface))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
    }

    #[test]
    fn the_pieces_are_where_the_checks_expect_them() {
        let flat = |at: Option<(f32, Surface)>, surface: Surface| {
            let (height, found) = at.expect("something is there");
            assert!(height.abs() < 1e-3, "height {height}");
            assert_eq!(found, surface);
        };
        flat(under(0.0, 0.0), Surface::Tarmac);
        flat(under(0.0, -690.0), Surface::Tarmac);
        for (surface, x) in LANES {
            flat(under(x, 0.0), Surface::Tarmac);
            flat(under(x, LANE_START - 10.0), surface);
        }
        // The bump and the kerb are 0.15 m high.
        let (bump, _) = under(BUMP_LINE - 0.721, BUMP_AT).unwrap();
        assert!((bump - BUMP_HEIGHT).abs() < 1e-3, "{bump}");
        flat(under(BUMP_LINE + 0.721, BUMP_AT), Surface::Tarmac);
        let (kerb, _) = under(KERB_LINE, KERB_AT - 1.0).unwrap();
        assert!((kerb - KERB_HEIGHT).abs() < 1e-3, "{kerb}");
        flat(under(KERB_LINE, KERB_AT + 0.5), Surface::Tarmac);
        // The hill climbs at 30 degrees to its top and comes down again.
        let run = hill_run();
        let (half, dirt) = under(HILL_LINE, -0.5 * run).unwrap();
        assert!((half - 0.5 * HILL_HEIGHT).abs() < 1e-2, "{half}");
        assert_eq!(dirt, Surface::Gravel);
        let (top, _) = under(HILL_LINE, -run - 0.5 * HILL_TOP).unwrap();
        assert!((top - HILL_HEIGHT).abs() < 1e-2, "{top}");
        let (down, _) = under(HILL_LINE, -1.5 * run - HILL_TOP).unwrap();
        assert!((down - 0.5 * HILL_HEIGHT).abs() < 1e-2, "{down}");
        // The side slope falls to the right at 20 degrees.
        let (left, _) = under(SIDE_LINE - 2.0, -40.0).unwrap();
        let (right, _) = under(SIDE_LINE + 2.0, -40.0).unwrap();
        assert!(((left - right) / 4.0 - SIDE_ANGLE.to_radians().tan()).abs() < 1e-3);
        // The parking slope rises at 25 degrees.
        let (near, _) = under(PARK_LINE, -10.0).unwrap();
        let (far, _) = under(PARK_LINE, -20.0).unwrap();
        assert!(((far - near) / 10.0 - PARK_ANGLE.to_radians().tan()).abs() < 1e-3);
    }
}
