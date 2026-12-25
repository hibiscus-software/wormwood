/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The surface of the river and the brook (`world::water`).
//
// It is drawn after the opaque scene, in Bevy's transmissive pass, which
// hands it a copy of the scene so far and the depth of the prepass. From
// the two it knows what lies behind every pixel of the surface and how
// much water the eye looks through to see it.
//
// - Colour by depth: the bed shows through water that takes blue out of
//   the light fastest, then green (peat), and sends a little olive-brown
//   back from its own depth. The numbers are in `assets/data/water.ron`.
// - The surface itself is lit by Bevy's PBR functions as water (F0 0.02):
//   the sun's glitter and the sky under the clouds, from the same lights
//   as everything else.
// - At the water's edge the surface fades in over the last centimetres of
//   depth, so no line shows where water meets sand.
// - Refraction: the bed is looked up where the ripples have shifted it,
//   further the deeper it lies, so the shallows shimmer and the edge does
//   not tear. A shifted place that turns out to be in front of the water
//   (a bank, a reed, a pier) is not used.
// - Reflection: the mirrored ray is marched across the screen against
//   the prepass's depth. Where it strikes something that is on screen (the
//   far bank, its trees, the bridge) that is what the water shows; where
//   it does not, the sky under the clouds, from the environment map.
//   Bevy's own screen space reflections need deferred rendering, which
//   this game does not use.

import bevy_pbr::render::forward_io::VertexOutput;
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_view_bindings::{view, globals, view_transmission_texture, view_transmission_sampler, depth_prepass_texture};
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::view_transformations::{depth_ndc_to_view_z, frag_coord_to_uv, position_ndc_to_world, ndc_to_uv, uv_to_ndc};

struct WaterParams {
    // xyz: absorption per metre of depth looking straight down. w: the
    // refraction's shift, metres per metre of depth for a slope of one.
    absorption: vec4<f32>,
    // xyz: the water's own colour (albedo). w: depth over which the
    // surface fades in at the edge, metres.
    scatter: vec4<f32>,
    // x: roughness of the still surface.
    surface: vec4<f32>,
    // xy: the edges of the two tiles the small waves are laid in, metres.
    // z: their steepness in a calm (root mean square of the slope).
    ripples: vec4<f32>,
    // x: steps of the reflection's march, 0 for the sky alone. y: 1 where
    // the bed is refracted.
    quality: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> water: WaterParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var ripple_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var ripple_sampler: sampler;

// Water's index of refraction, and its reflectance head on.
const WATER_INDEX: f32 = 1.33;
const WATER_F0: f32 = 0.02;
// Bevy's `reflectance` that gives that F0 (0.16 r^2).
const WATER_REFLECTANCE: f32 = 0.354;
// The ripple texture holds slopes of unit root mean square, this many of
// them to either end of its range (`world::water::ripples::RANGE`).
const RIPPLE_RANGE: f32 = 3.5;
// The reflection's march: its first step, metres, and how far it reaches.
const MARCH_FIRST: f32 = 0.4;
const MARCH_REACH: f32 = 700.0;
// A strike counts if the ray is no further behind what it struck than this
// share of its distance from the eye, and this many metres.
const MARCH_THICKNESS: vec2<f32> = vec2<f32>(0.03, 0.3);

// The slope of the small waves at a place of a tile, unit root mean square.
fn ripple(uv: vec2<f32>) -> vec2<f32> {
    return (textureSample(ripple_map, ripple_sampler, uv).rg * 2.0 - 1.0) * RIPPLE_RANGE;
}

// The scene behind the surface at a place on the screen: where it is in
// the world, and whether anything is there at all (not the sky).
struct Scene {
    world: vec3<f32>,
    solid: bool,
}

fn texel_of(uv: vec2<f32>) -> vec2<i32> {
    return vec2<i32>(view.viewport.xy + clamp(uv, vec2(0.0), vec2(0.9999)) * view.viewport.zw);
}

fn scene_at(uv: vec2<f32>) -> Scene {
    let depth = textureLoad(depth_prepass_texture, texel_of(uv), 0);
    if depth <= 0.0 {
        return Scene(vec3<f32>(0.0, -1.0e4, 0.0), false);
    }
    return Scene(position_ndc_to_world(vec3<f32>(uv_to_ndc(uv), depth)), true);
}

// Interleaved gradient noise, a new pattern every frame for TAA to settle.
fn dither(frag: vec2<f32>) -> f32 {
    let p = frag + 5.588238 * f32(globals.frame_count % 64u);
    return fract(52.9829189 * fract(0.06711056 * p.x + 0.00583715 * p.y));
}

// How far in front of the ray's point at `t` the scene lies, in view
// depth, metres: positive once the ray has gone behind what is drawn.
// `uv` is where the point falls on the screen; off it, `on` is false.
struct Probe {
    behind: f32,
    uv: vec2<f32>,
    z: f32,
    on: bool,
}

fn probe(origin: vec3<f32>, dir: vec3<f32>, t: f32) -> Probe {
    let clip = view.clip_from_world * vec4<f32>(origin + dir * t, 1.0);
    if clip.w <= 0.0 {
        return Probe(0.0, vec2<f32>(0.0), 0.0, false);
    }
    let uv = ndc_to_uv(clip.xy / clip.w);
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
        return Probe(0.0, uv, clip.w, false);
    }
    let depth = textureLoad(depth_prepass_texture, texel_of(uv), 0);
    // The sky is behind everything.
    if depth <= 0.0 {
        return Probe(-1.0e6, uv, clip.w, true);
    }
    return Probe(clip.w + depth_ndc_to_view_z(depth), uv, clip.w, true);
}

// What the mirrored ray strikes on screen: its colour, and in `a` how far
// to trust it, 0 (nothing struck: the sky) to 1.
fn reflected_scene(origin: vec3<f32>, dir: vec3<f32>, steps: f32, noise: f32) -> vec4<f32> {
    // Steps that grow by a constant factor reach `MARCH_REACH` in `steps`.
    let growth = pow(MARCH_REACH / MARCH_FIRST, 1.0 / steps);
    var before = 0.0;
    var t = MARCH_FIRST * mix(1.0, growth, noise);
    for (var i = 0; i < i32(steps); i += 1) {
        let at = probe(origin, dir, t);
        if !at.on {
            return vec4<f32>(0.0);
        }
        if at.behind > 0.0 {
            // Somewhere between the last step and this one the ray went
            // behind something: close in on where.
            var near = before;
            var far = t;
            var struck = at;
            for (var j = 0; j < 5; j += 1) {
                let middle = 0.5 * (near + far);
                let m = probe(origin, dir, middle);
                if m.on && m.behind > 0.0 {
                    far = middle;
                    struck = m;
                } else {
                    near = middle;
                }
            }
            // Still far behind it there: the ray passed behind something
            // nearer the eye, and what it really strikes cannot be seen.
            if struck.behind > MARCH_THICKNESS.x * struck.z + MARCH_THICKNESS.y {
                return vec4<f32>(0.0);
            }
            let colour = textureSampleLevel(view_transmission_texture, view_transmission_sampler, struck.uv, 0.0).rgb;
            // Fade out towards the screen's edges, where the next frame
            // may have nothing to show.
            let edge = min(struck.uv, 1.0 - struck.uv);
            let trust = smoothstep(0.0, 0.06, edge.x) * smoothstep(0.0, 0.06, edge.y);
            return vec4<f32>(colour, trust);
        }
        before = t;
        t *= growth;
    }
    return vec4<f32>(0.0);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> @location(0) vec4<f32> {
    let world = in.world_position.xyz;
    let V = pbr_functions::calculate_view(in.world_position, false);
    let uv = frag_coord_to_uv(in.position.xy);

    // The small waves: two tiles of different size, turned against each
    // other so their repeats never line up.
    let turned = vec2<f32>(0.8 * world.x - 0.6 * world.z, 0.6 * world.x + 0.8 * world.z);
    let fine = ripple(world.xz / water.ripples.x);
    let broad_turned = ripple(turned / water.ripples.y);
    let broad = vec2<f32>(0.8 * broad_turned.x + 0.6 * broad_turned.y, -0.6 * broad_turned.x + 0.8 * broad_turned.y);
    let slope = water.ripples.z * (0.75 * fine + 0.65 * broad);
    let N = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));

    // What lies straight behind the pixel, and how far under the surface.
    let straight = scene_at(uv);
    let below_straight = world.y - straight.world.y;
    // The ray bends down as it enters the water, so it meets the bed near
    // the place it went in: no deeper than the water is there (the mesh's
    // own depth), however far away the straight ray would have struck.
    let local = in.color.a;
    let limit = local * 1.3 + 0.15;

    // The bed where the ripples have shifted it.
    var seen_uv = uv;
    var below = below_straight;
    if water.quality.y > 0.0 && straight.solid && below_straight > 0.0 {
        let shift = water.absorption.w * min(below_straight, limit);
        let moved = straight.world + vec3<f32>(slope.x, 0.0, slope.y) * shift;
        let clip = view.clip_from_world * vec4<f32>(moved, 1.0);
        let moved_uv = ndc_to_uv(clip.xy / clip.w);
        let there = scene_at(moved_uv);
        // Only if what is there is under the water too.
        if there.solid && world.y - there.world.y > 0.0 {
            seen_uv = moved_uv;
            below = world.y - there.world.y;
        }
    }
    let scene = textureSampleLevel(view_transmission_texture, view_transmission_sampler, seen_uv, 0.0).rgb;
    let straight_scene = textureSampleLevel(view_transmission_texture, view_transmission_sampler, uv, 0.0).rgb;

    // The water the light passes, against the straight way down.
    let depth = clamp(below, 0.0, limit);
    let cos_in = clamp(dot(N, V), 0.0, 1.0);
    let sin_out = sqrt(1.0 - cos_in * cos_in) / WATER_INDEX;
    let path = depth / sqrt(1.0 - sin_out * sin_out);
    let through = exp(-water.absorption.xyz * path);

    // The mirrored ray across the screen.
    var mirrored = vec4<f32>(0.0);
    if water.quality.x > 0.0 {
        var R = reflect(-V, N);
        // A ripple may tip the ray under the surface: bring it back up.
        R.y = max(R.y, 0.005);
        mirrored = reflected_scene(world, normalize(R), water.quality.x, dither(in.position.xy));
    }

    // The surface: water, lit like everything else.
    let fresnel = WATER_F0 + (1.0 - WATER_F0) * pow(1.0 - cos_in, 5.0);
    var pbr = pbr_types::pbr_input_new();
    // The water's own colour comes up as the bed goes.
    pbr.material.base_color = vec4<f32>(water.scatter.xyz * (1.0 - through), 1.0);
    pbr.material.perceptual_roughness = water.surface.x;
    pbr.material.metallic = 0.0;
    pbr.material.reflectance = vec3<f32>(WATER_REFLECTANCE);
    // Where the ray struck the scene, that takes the sky's place.
    pbr.specular_occlusion = 1.0 - mirrored.a;
    pbr.frag_coord = in.position;
    pbr.world_position = in.world_position;
    pbr.world_normal = vec3<f32>(0.0, 1.0, 0.0);
    pbr.N = N;
    pbr.V = V;
    pbr.is_orthographic = false;
    pbr.flags = mesh[in.instance_index].flags;
    var color = pbr_functions::apply_pbr_lighting(pbr);

    // The far bank in the water, and what is behind the surface, through
    // the water.
    let lit = color.rgb + mirrored.rgb * mirrored.a * fresnel + scene * through * (1.0 - fresnel);
    color = pbr_functions::main_pass_post_lighting_processing(pbr, vec4<f32>(lit, 1.0));

    // The edge: nothing of the surface where there is no depth.
    let edge = smoothstep(0.0, water.scatter.w, below_straight);
    return vec4<f32>(mix(straight_scene, color.rgb, edge), 1.0);
}
