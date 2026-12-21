/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! A plain side view of a skeleton as a PNG, for judging habit and
//! proportions without starting the game: wood dark, leaves as dots, a
//! 1.8 m figure for scale.

use glam::Vec3;
use image::{Rgb, RgbImage};

use crate::growth::Skeleton;

const BACKGROUND: Rgb<u8> = Rgb([208, 212, 214]);
const WOOD: [f32; 3] = [52.0, 44.0, 38.0];
const LEAF: [f32; 3] = [96.0, 104.0, 52.0];

fn blend(image: &mut RgbImage, x: i32, y: i32, colour: [f32; 3], alpha: f32) {
    if x < 0 || y < 0 || x >= image.width() as i32 || y >= image.height() as i32 {
        return;
    }
    let pixel = image.get_pixel_mut(x as u32, y as u32);
    for (channel, target) in pixel.0.iter_mut().zip(colour) {
        *channel = (*channel as f32 + (target - *channel as f32) * alpha) as u8;
    }
}

fn disc(image: &mut RgbImage, x: f32, y: f32, radius: f32, colour: [f32; 3], alpha: f32) {
    let r = radius.max(0.5);
    let reach = r.ceil() as i32;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            if ((dx * dx + dy * dy) as f32).sqrt() <= r {
                blend(image, x as i32 + dx, y as i32 + dy, colour, alpha);
            }
        }
    }
}

/// `pixels_per_metre` fixes the scale so plants can be compared.
pub fn render(skeleton: &Skeleton, pixels_per_metre: f32, width: u32, height: u32) -> RgbImage {
    let mut image = RgbImage::from_pixel(width, height, BACKGROUND);
    let ground = height as f32 - 12.0;
    let project = |p: Vec3| {
        (
            width as f32 * 0.5 + p.x * pixels_per_metre,
            ground - p.y * pixels_per_metre,
        )
    };

    for leaf in &skeleton.leaves {
        let (x, y) = project(leaf.base + leaf.along * leaf.length * 0.5);
        disc(
            &mut image,
            x,
            y,
            leaf.length * 0.5 * pixels_per_metre,
            LEAF,
            0.35,
        );
    }
    for branch in &skeleton.branches {
        for (pair, radii) in branch.points.windows(2).zip(branch.radii.windows(2)) {
            let (a, b) = (project(pair[0]), project(pair[1]));
            let steps = ((a.0 - b.0).hypot(a.1 - b.1).ceil() as usize).max(1);
            for i in 0..=steps {
                let k = i as f32 / steps as f32;
                let radius = (radii[0] + (radii[1] - radii[0]) * k) * pixels_per_metre;
                disc(
                    &mut image,
                    a.0 + (b.0 - a.0) * k,
                    a.1 + (b.1 - a.1) * k,
                    radius,
                    WOOD,
                    1.0,
                );
            }
        }
    }
    // Scale figure, 1.8 m, left of the plant.
    let x = 14.0;
    for i in 0..=(1.8 * pixels_per_metre) as i32 {
        disc(
            &mut image,
            x,
            ground - i as f32,
            1.0,
            [150.0, 40.0, 40.0],
            1.0,
        );
    }
    for x in 0..width as i32 {
        blend(&mut image, x, ground as i32 + 1, [90.0, 84.0, 70.0], 1.0);
    }
    image
}
