/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Rain streaks: camera-facing quads built from the instance index alone, in
// two boxes around the eye (a small dense one for the streaks that pass
// close by, a large sparse one behind it), drawn after the temporal
// anti-aliasing so each streak stays one frame's sharp trace.
//
// - A streak's place is a hash of its index, moved by how far the rain has
//   fallen and drifted with the mean wind, and wrapped into its box. Each
//   time it wraps past the bottom it comes back somewhere else.
// - It lies along the drop's velocity relative to the camera: the fall
//   speed and the local wind from the gust field (so it slants with the
//   gust the grass shows), and is as long as the drop travels in the eye's
//   integration time.
// - It is as wide as the drop, but never thinner than a pixel; a streak
//   widened to a pixel is that much fainter. The quad is a pixel wider on
//   each side than the streak, and the fragment shader covers the pixels
//   the streak crosses in proportion, so thin streaks do not break into
//   dashes.
// - A drop is a small lens that shows mostly the sky behind it, so a streak
//   has about the radiance of the sky under the clouds: it darkens bright
//   sky a little and shows light against dark ground. Direct light adds a
//   strongly forward-scattered glint, so rain between the eye and a sun
//   break shines.
// - Streaks below the cover depth (under a roof or a crown) are not drawn,
//   and the scene's depth hides those behind things.

import bevy_pbr::render::mesh_view_bindings::view;
import bevy_pbr::render::view_transformations::position_world_to_clip;
import super::super::grass::hash::{pcg3d, unit};
import super::super::wind::field::{gust_noise, gust_speed};
import super::rain_frame::{rain, gusts, gust_sampler, cover_height};
import super::rain_light::{steady_radiance, flash_radiance};

// Narrowest a streak is drawn, pixels.
const MIN_PIXELS: f32 = 1.0;
// How much wider than the drop its blurred trace is.
const TRACE_WIDTH: f32 = 1.3;
// Streaks fade in over this range from the eye, metres.
const NEAR_FADE: vec2<f32> = vec2<f32>(0.25, 1.0);
// Opacity of the closest streaks against that of far ones.
const NEAR_OPACITY: f32 = 0.45;
// Lightning freezes the rain. A streak is the path of a drop over the
// eye's integration time; a stroke's light lasts a small part of that, so
// it shows the drop where it was, not the path: this share of the streak's
// length (the strokes of a flash and their continuing light spread it a
// little). All the light the drop returned is in that piece, which would
// make it brighter by the inverse of the share; it is shown brighter by
// this much, the rest being highlight the display has no room for.
const FROZEN_SHARE: f32 = 0.05;
const FROZEN_GAIN: f32 = 2.0;

struct StreakOutput {
    @builtin(position) position: vec4<f32>,
    // x: across the streak, -1 to 1. y: along it, 0 (tail) to 1 (head).
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) alpha: f32,
    @location(2) to_eye: vec3<f32>,
    // Half the quad's width and half the streak's, in pixels.
    @location(3) @interpolate(flat) half_widths: vec2<f32>,
    // Where along the streak the drop was when the lightning lit it.
    @location(4) @interpolate(flat) frozen_at: f32,
}

fn corner(vertex: u32) -> vec2<f32> {
    // Two triangles: (-1,0) (1,0) (1,1) and (-1,0) (1,1) (-1,1).
    let x = select(-1.0, 1.0, vertex == 1u || vertex == 2u || vertex == 4u);
    let y = select(0.0, 1.0, vertex == 2u || vertex == 4u || vertex == 5u);
    return vec2<f32>(x, y);
}

fn hidden() -> StreakOutput {
    var out: StreakOutput;
    // Behind the far plane (reverse-Z): clipped.
    out.position = vec4<f32>(0.0, 0.0, -1.0, 1.0);
    return out;
}

@vertex
fn vertex(
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) instance: u32,
) -> StreakOutput {
    let far_layer = instance & 1u;
    let id = instance >> 1u;
    if (id >= rain.count) {
        return hidden();
    }
    let box = select(rain.near_box, rain.far_box, far_layer == 1u);
    let eye = view.world_position;
    let h = pcg3d(vec3<u32>(id, far_layer, 0x5eedu));
    // Drops fall at 14/16 to 18/16 of the median speed. The steps keep a
    // wrap of `travel` (a whole number of boxes at each speed) invisible.
    let k = (14.0 + floor(unit(h.x) * 5.0)) / 16.0;

    // Height: the hash, less the fall, wrapped into the box.
    let rel_y = (unit(h.y) * box.y - rain.travel.y * k - (eye.y - box.w)) / box.y;
    let cycle = floor(rel_y);
    let fy = rel_y - cycle;
    // A new place every time it comes round.
    let turn = u32(((i32(cycle) % 16) + 16) % 16);
    let h2 = pcg3d(vec3<u32>(id, far_layer + 2u, turn));
    let rel_xz = (vec2<f32>(unit(h2.x), unit(h2.y)) * box.xz + rain.travel.xz - eye.xz) / box.xz + 0.5;
    let f = rel_xz - floor(rel_xz);
    let p = vec3<f32>(
        eye.x + (f.x - 0.5) * box.x,
        eye.y - box.w + fy * box.y,
        eye.z + (f.y - 0.5) * box.z,
    );
    // Hidden once its lower end is under cover, so a streak does not poke
    // through a roof.
    let reach = 0.5 * rain.travel.w * k * rain.drop.y;
    if (p.y - reach < cover_height(p.xz)) {
        return hidden();
    }

    // The drop's velocity: its fall and the wind where it is.
    let noise = gust_noise(gusts, gust_sampler, rain.wind, p.xz, rain.wind.gust_offset);
    let wind = rain.wind.direction * gust_speed(rain.wind, noise);
    let velocity = vec3<f32>(wind.x, -rain.travel.w * k, wind.y) - rain.camera_motion.xyz;
    let axis = velocity * rain.drop.y;

    let to_eye = eye - p;
    let distance = length(to_eye);
    var side = cross(axis, to_eye);
    let side_length = length(side);
    if (side_length < 1e-6) {
        side = vec3<f32>(1.0, 0.0, 0.0);
    } else {
        side = side / side_length;
    }
    let true_width = rain.drop.x * TRACE_WIDTH * (0.7 + 0.6 * unit(h.z));
    let pixel = rain.camera_motion.w * distance;
    let width = max(true_width, pixel * MIN_PIXELS);
    let coverage = true_width / width;
    // A pixel of margin on each side for the edge's falloff.
    let quad_width = width + 2.0 * pixel;

    let c = corner(vertex);
    let position = p - axis * (c.y - 0.5) + side * (c.x * 0.5 * quad_width);

    // Fades: the box's edges (so no streak pops as it wraps), the eye, and
    // the fog between.
    let edge = max(abs(f.x - 0.5), abs(f.y - 0.5));
    // A close streak is no denser than a far one, only larger: hold the
    // nearest ones back so they do not read as drawn lines.
    var alpha = rain.drop.z * sqrt(coverage) * mix(NEAR_OPACITY, 1.0, smoothstep(1.0, 8.0, distance));
    alpha *= 1.0 - smoothstep(0.4, 0.5, edge);
    alpha *= smoothstep(0.0, 0.1, fy) * (1.0 - smoothstep(0.88, 1.0, fy));
    alpha *= smoothstep(NEAR_FADE.x, NEAR_FADE.y, distance);
    alpha *= exp(-rain.drop.w * distance);
    if (alpha <= 0.001) {
        return hidden();
    }

    var out: StreakOutput;
    out.position = position_world_to_clip(position);
    out.uv = c;
    out.alpha = alpha;
    out.to_eye = to_eye;
    out.half_widths = 0.5 * vec2<f32>(quad_width, width) / pixel;
    out.frozen_at = mix(0.25, 0.75, unit(h2.z));
    return out;
}

@fragment
fn fragment(in: StreakOutput) -> @location(0) vec4<f32> {
    // Across: the share of this pixel the streak covers. Along: tapered at
    // both ends.
    let across = saturate(in.half_widths.y - abs(in.uv.x) * in.half_widths.x + 0.5);
    let along = smoothstep(0.0, 0.25, in.uv.y) * (1.0 - smoothstep(0.75, 1.0, in.uv.y));
    let alpha = in.alpha * across * along;
    var radiance = steady_radiance(in.to_eye);
    let frozen = abs(in.uv.y - in.frozen_at) / (0.5 * FROZEN_SHARE);
    if (frozen < 1.0) {
        radiance += flash_radiance(in.to_eye) * (FROZEN_GAIN * (1.0 - frozen * frozen));
    }
    // Premultiplied: the blend is streak + scene * (1 - alpha).
    return vec4<f32>(radiance * view.exposure * alpha, alpha);
}
