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
// - Movement. The small waves ride the current (the mesh carries the flow
//   at every vertex): two copies half a cycle apart, each fading out as
//   the current has pulled it out of shape and in again from rest. The
//   wind lays its own ripples over them where it blows, in the gusts'
//   patches (`wind/field.wesl`), and none in a calm: the water is glass
//   then. Rain puts its rings on (`weather/ripples.wesl`).
// - Broken water (the mesh says where: the ford, behind the piers, the
//   brook's mouth): standing riffles that stay where the bed makes them,
//   quick small waves running through them, thin streaks of white drawn
//   out along the current, and near the camera a low swell in the mesh.
// - Far off, where the waves are smaller than a pixel, their steepness
//   goes into the surface's roughness, so the sun's glitter widens
//   instead of vanishing.
// - From below the surface is a ceiling: overhead, what is above the water
//   shows through it, bright; further out, past the angle beyond which no
//   light leaves water (48.6 degrees), it is a mirror of the murk below.
//   The murk itself is the camera's fog (`world::water::under`).

import bevy_pbr::render::forward_io::{Vertex, VertexOutput, decompress_vertex};
import bevy_pbr::render::mesh_bindings::mesh;
import bevy_pbr::render::mesh_functions;
import super::super::wind::field::{WindField, gust_noise, gust_speed};
import super::super::weather::ripples::ripple_slope;
import bevy_pbr::render::mesh_view_bindings::{view, globals, view_transmission_texture, view_transmission_sampler, depth_prepass_texture};
import bevy_pbr::render::pbr_types;
import bevy_pbr::render::pbr_functions;
import bevy_pbr::render::view_transformations::{depth_ndc_to_view_z, frag_coord_to_uv, position_ndc_to_world, position_world_to_clip, ndc_to_uv, uv_to_ndc};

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
    // the bed is refracted. z: 1 for every layer of small waves, 0 for
    // the one that rides the current standing in for the rest.
    quality: vec4<f32>,
    // x: the current's clock, seconds. y: how long a copy of the small
    // waves rides the current, seconds. z: how thickly rain falls, 0 to 1.
    // w: the steepness the wind adds at 10 m/s.
    motion: vec4<f32>,
    // How far the wind has carried its ripples, metres: xy the smaller
    // tile's, zw the larger's.
    drift: vec4<f32>,
    // x: steepness of the standing riffles. y, z: height and length of
    // the swell of broken water, metres. w: where the mesh's swell has
    // died out, metres from the eye.
    riffles: vec4<f32>,
    // xyz: what the water looks like from inside it, as the screen shows
    // it. w: the murk's density, per metre.
    murk: vec4<f32>,
    // The window of moving water: xy its corner in the world, z its
    // edge, metres; w 1 while it is awake.
    waves: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> water: WaterParams;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var ripple_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(2) var ripple_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(3) var<uniform> wind: WindField;
@group(constants::MATERIAL_BIND_GROUP) @binding(4) var gusts: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(5) var gust_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(6) var wave_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(7) var wave_sampler: sampler;

// The moving water at world XZ (`world::water::waves`): x how far the
// surface is raised, metres; y its foam; zw its slope. Nothing outside
// the window, and less towards its edge, so no line shows there.
fn waves_at(xz: vec2<f32>) -> vec4<f32> {
    if water.waves.w == 0.0 {
        return vec4<f32>(0.0);
    }
    let uv = (xz - water.waves.xy) / water.waves.z;
    let inside = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    if inside <= 0.0 {
        return vec4<f32>(0.0);
    }
    return textureSampleLevel(wave_map, wave_sampler, uv, 0.0) * smoothstep(0.0, 0.1, inside);
}

// From under the water: the share of the murk's loss that the light of
// the ceiling suffers, and how much brighter the water is looking up.
const CEILING_LOSS: f32 = 0.25;
const CEILING_GLOW: f32 = 5.0;
// How strongly the waves' slopes show as light and dark from below.
const CEILING_LENS: f32 = 9.0;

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

// Texels along an edge of the ripple texture, and the shortest and longest
// of its waves as shares of that edge (`world::water::ripples`).
const RIPPLE_TEXELS: f32 = 256.0;
const RIPPLE_WAVES: vec2<f32> = vec2<f32>(0.045, 0.5);
// The wind's smaller ripples lie in a tile this many times the edge of
// the current's (`world::water::surface::WIND_FINE`).
const WIND_FINE: f32 = 1.7;
// The tiles of broken water, metres: its standing riffles, the quick
// waves that run through them, and the white.
const RIFFLE_TILES: vec3<f32> = vec3<f32>(2.3, 1.3, 1.9);
// The white is drawn out along the current over this length, metres.
const STREAK: f32 = 0.9;
// Rain's rings are drawn to here, metres from the eye; beyond, they are
// too small to see and only roughen the water.
const RING_RANGE: vec2<f32> = vec2<f32>(25.0, 45.0);
const PI: f32 = 3.14159265358979;

// The slope of the small waves at a place of a tile, unit root mean square.
fn ripple(uv: vec2<f32>) -> vec2<f32> {
    return (textureSample(ripple_map, ripple_sampler, uv).rg * 2.0 - 1.0) * RIPPLE_RANGE;
}

fn ripple_level(uv: vec2<f32>, level: f32) -> vec2<f32> {
    return (textureSampleLevel(ripple_map, ripple_sampler, uv, level).rg * 2.0 - 1.0) * RIPPLE_RANGE;
}

// The share of a tile's waves that are too small for a pixel `footprint`
// metres across to show, 0 to 1: what the texture's mips have smoothed
// away.
fn smoothed(tile: f32, footprint: f32) -> f32 {
    return smoothstep(0.5 * RIPPLE_WAVES.x * tile, RIPPLE_WAVES.y * tile, footprint);
}

// Where a copy of the waves that rides the current `flow` lies in its
// tile, `ride` seconds after (or before) it was at rest.
fn carried(xz: vec2<f32>, flow: vec2<f32>, ride: f32, tile: f32, shift: f32) -> vec2<f32> {
    return (xz - flow * ride) / tile + shift;
}

// The swell of broken water at a place, for a height of one: x the height,
// yz its slope along world X and Z. It stands still, as the waves below a
// ford do.
fn swell(xz: vec2<f32>, length: f32) -> vec3<f32> {
    let k = 2.0 * PI / length;
    let a = vec2<f32>(0.92, 0.39) * k;
    let b = vec2<f32>(-0.31, 0.95) * (1.7 * k);
    let c = vec2<f32>(0.71, -0.71) * (2.9 * k);
    let pa = dot(a, xz);
    let pb = dot(b, xz) + 1.3;
    let pc = dot(c, xz) + 4.1;
    let height = 0.5 * sin(pa) + 0.3 * sin(pb) + 0.2 * sin(pc);
    let slope = 0.5 * cos(pa) * a + 0.3 * cos(pb) * b + 0.2 * cos(pc) * c;
    return vec3<f32>(height, slope);
}

// How much of the swell a place has: all of it where the water is broken,
// none at the water's edge (the surface must meet the bank where the mesh
// was cut) or far from the eye (the far mesh is too coarse to carry it).
fn swell_share(broken: f32, depth: f32, distance: f32) -> f32 {
    return broken * smoothstep(0.03, 0.25, depth) * (1.0 - smoothstep(0.5 * water.riffles.w, water.riffles.w, distance));
}

@vertex
fn vertex(vertex_in: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(vertex_in, vertex_in.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(vertex_in.instance_index);
    var world = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
    let share = swell_share(vertex.color.b, vertex.color.a, distance(world.xyz, view.world_position));
    world.y += share * water.riffles.y * swell(world.xz, water.riffles.z).x;
    world.y += waves_at(world.xz).x;
    out.world_position = world;
    out.position = position_world_to_clip(world.xyz);
    out.world_normal = vec3<f32>(0.0, 1.0, 0.0);
    out.color = vertex.color;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = vertex_in.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(
        vertex_in.instance_index, world_from_local[3]);
    return out;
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

    let flow = in.color.rg;
    let speed = length(flow);
    let broken = in.color.b;
    let away = distance(world, view.world_position);
    // How much of the water a pixel covers, metres.
    let footprint = length(fwidth(world.xz));

    // The small waves that ride the current: two copies half a cycle
    // apart, each strongest when it is at rest and gone when it is pulled
    // furthest. Their tile is turned against the wind's, so the repeats
    // never line up.
    let period = water.motion.y;
    let phase = fract(vec2<f32>(0.0, 0.5) + water.motion.x / period);
    let ride = (phase - 0.5) * period;
    let weight = 1.0 - abs(2.0 * phase - 1.0);
    let both = 1.0 / length(weight);
    let turned = vec2<f32>(0.8 * world.x - 0.6 * world.z, 0.6 * world.x + 0.8 * world.z);
    let turned_flow = vec2<f32>(0.8 * flow.x - 0.6 * flow.y, 0.6 * flow.x + 0.8 * flow.y);
    let riding_turned = both * (weight.x * ripple(carried(turned, turned_flow, ride.x, water.ripples.x, 0.0))
        + weight.y * ripple(carried(turned, turned_flow, ride.y, water.ripples.x, 0.37)));
    let riding = vec2<f32>(0.8 * riding_turned.x + 0.6 * riding_turned.y, -0.6 * riding_turned.x + 0.8 * riding_turned.y);
    let riding_steep = water.ripples.z * (0.6 + 2.5 * speed);

    // The wind's: none in a calm, more as it rises, in the gusts' patches.
    let local_wind = gust_speed(wind, gust_noise(gusts, gust_sampler, wind, world.xz, wind.gust_offset));
    let wind_steep = water.motion.w * 0.1 * local_wind * smoothstep(0.6, 2.5, local_wind);
    let wind_tiles = vec2<f32>(water.ripples.x * WIND_FINE, water.ripples.y);
    // (On the lowest tier the waves that ride the current stand in for
    // the wind's and the riffles' own.)
    var blown = riding;
    var standing = riding;
    var quick = vec2<f32>(0.0);
    if water.quality.z > 0.0 {
        blown = 0.8 * ripple((world.xz - water.drift.xy) / wind_tiles.x)
            + 0.6 * ripple((world.xz - water.drift.zw) / wind_tiles.y);
        standing = ripple(world.xz / RIFFLE_TILES.x);
        quick = both * (weight.x * ripple(carried(world.xz, flow, ride.x, RIFFLE_TILES.y, 0.0))
            + weight.y * ripple(carried(world.xz, flow, ride.y, RIFFLE_TILES.y, 0.53)));
    }

    // Broken water: riffles that stand, quick waves through them, and the
    // swell the mesh was raised by.
    let riffle_steep = water.riffles.x * broken;
    let raised = swell_share(broken, in.color.a, away) * water.riffles.y * swell(world.xz, water.riffles.z).yz;

    var slope = riding_steep * riding + wind_steep * blown + riffle_steep * 0.7 * (standing + quick) + raised;

    // The wakes and splashes of the moving water.
    let wave = waves_at(world.xz);
    slope += wave.zw;

    // Rain's rings, near the eye.
    let rain = water.motion.z;
    let rings = 1.0 - smoothstep(RING_RANGE.x, RING_RANGE.y, away);
    if rain > 0.0 && rings > 0.0 {
        slope += rings * ripple_slope(world.xz, globals.time, rain);
    }

    // What the pixel is too big to show of all that roughens the surface
    // instead (the variance of the slopes that the mips took away).
    let lost = riding_steep * riding_steep * smoothed(water.ripples.x, footprint)
        + wind_steep * wind_steep * (0.64 * smoothed(wind_tiles.x, footprint) + 0.36 * smoothed(wind_tiles.y, footprint))
        + riffle_steep * riffle_steep * 0.49 * (smoothed(RIFFLE_TILES.x, footprint) + smoothed(RIFFLE_TILES.y, footprint))
        + 0.0012 * rain * (1.0 - rings);
    let still = water.surface.x * water.surface.x;
    let roughness = sqrt(sqrt(still * still + 2.0 * lost));

    // The white of broken water: thin, drawn out along the current, riding
    // it. Only where the water is well broken, and only near.
    var white = 0.0;
    let whitened = smoothstep(0.35, 0.85, broken) * smoothstep(0.02, 0.1, in.color.a);
    if whitened > 0.0 && speed > 0.01 {
        let level = max(log2(footprint * RIPPLE_TEXELS / RIFFLE_TILES.z), 0.0);
        let along = flow / speed;
        var drawn = 0.0;
        for (var i = 0; i < 4; i += 1) {
            let at = world.xz + along * (STREAK * (f32(i) - 1.5) / 3.0);
            drawn += weight.x * ripple_level(carried(at, flow, ride.x, RIFFLE_TILES.z, 0.21), level).x
                + weight.y * ripple_level(carried(at, flow, ride.y, RIFFLE_TILES.z, 0.67), level).x;
        }
        // Four along the streak, two copies: about unit spread across it.
        drawn *= 0.25 * both * 1.6;
        white = whitened * smoothstep(1.1 - 0.5 * whitened, 1.9, drawn + 0.25 * standing.y);
        // Too small to see as streaks: a little of their white, evenly.
        white = mix(white, 0.06 * whitened, smoothed(RIFFLE_TILES.z, footprint));
    }

    // The foam of water that has run together and broken.
    white = max(white, smoothstep(0.15, 0.9, wave.y));

    let N = normalize(vec3<f32>(-slope.x, 1.0, -slope.y));

    if !is_front {
        // The ceiling, from under the water. The light that comes down
        // through it is bent towards the straight way down, so all of the
        // world above is seen within a cone overhead; outside it the
        // surface throws back what is under it.
        let cos_in = clamp(dot(-N, V), 0.0, 1.0);
        let sin_out = WATER_INDEX * sqrt(1.0 - cos_in * cos_in);
        var ceiling = pbr_types::pbr_input_new();
        ceiling.frag_coord = in.position;
        ceiling.world_position = in.world_position;
        ceiling.flags = mesh[in.instance_index].flags;
        // The murk between the eye and the ceiling is reckoned here, not
        // by the camera's fog.
        ceiling.material.flags &= ~pbr_types::STANDARD_MATERIAL_FLAGS_FOG_ENABLED_BIT;
        var mirror = 1.0;
        var seen = vec3<f32>(0.0);
        if sin_out < 1.0 {
            mirror = WATER_F0 + (1.0 - WATER_F0) * pow(1.0 - sqrt(1.0 - sin_out * sin_out), 5.0);
            // The way the sight line goes on in the air, and the sky that
            // lies that way: the lights and the sky's own map, as a
            // mirror facing along the line would show them (the sky is
            // drawn after the water, so no copy of it is to hand).
            let out = normalize(refract(-V, -N, WATER_INDEX));
            ceiling.material.base_color = vec4<f32>(1.0);
            ceiling.material.metallic = 1.0;
            ceiling.material.perceptual_roughness = 0.25;
            ceiling.world_normal = out;
            ceiling.N = out;
            ceiling.V = out;
            seen = pbr_functions::apply_pbr_lighting(ceiling).rgb;
            // Whatever stands over the water there (a bank, a bridge, a
            // tree) is in the copy of the scene.
            let shifted = clamp(uv + slope * 0.08, vec2<f32>(0.001), vec2<f32>(0.999));
            let there = scene_at(shifted);
            if there.solid && there.world.y > world.y {
                seen = textureSampleLevel(view_transmission_texture, view_transmission_sampler, shifted, 0.0).rgb;
            }
        }
        // Light from above is scattered forward far more than it is lost,
        // so the bright ceiling carries much further than a thing in the
        // water is seen, and the water glows under it.
        // Each wave is a lens: its crest gathers the light that comes
        // down and its trough spreads it, so the ceiling is a moving
        // pattern of light and dark, not a flat sheet.
        let lens = clamp(1.0 + CEILING_LENS * (slope.x * 0.8 + slope.y * 0.6), 0.45, 1.9);
        // Outside the cone the surface is a mirror of the water under
        // it: dark, and darker the deeper the water it throws back.
        let thrown = water.murk.xyz * (0.35 + 1.3 * exp(-0.5 * in.color.a)) * lens;
        let carried = exp(-CEILING_LOSS * water.murk.w * away);
        let glow = water.murk.xyz * (1.0 + CEILING_GLOW * clamp(-V.y, 0.0, 1.0));
        let shown = mix(glow, mix(seen * lens, thrown, mirror), carried);
        return pbr_functions::main_pass_post_lighting_processing(ceiling, vec4<f32>(shown, 1.0));
    }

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
    // The white is froth: it scatters all colours and is not a mirror.
    let body = water.scatter.xyz * (1.0 - through);
    pbr.material.base_color = vec4<f32>(mix(body, vec3<f32>(0.72, 0.74, 0.72), white), 1.0);
    pbr.material.perceptual_roughness = mix(roughness, 0.7, white);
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
    let lit = color.rgb + (mirrored.rgb * mirrored.a * fresnel + scene * through * (1.0 - fresnel)) * (1.0 - white);
    color = pbr_functions::main_pass_post_lighting_processing(pbr, vec4<f32>(lit, 1.0));

    // The edge: nothing of the surface where there is no depth.
    let edge = smoothstep(0.0, water.scatter.w, below_straight);
    return vec4<f32>(mix(straight_scene, color.rgb, edge), 1.0);
}
