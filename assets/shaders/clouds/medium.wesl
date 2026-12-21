/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// The cloud medium: layer geometry, density (Schneider 2015) and the
// lighting terms shared by the ray march and the shadow maps.
//
// Heights are measured on the planet to second order:
// h = y + r^2 / 2R, with r the horizontal distance from the planet's axis.
// That is the sphere within 0.1 m out to 100 km, and unlike
// |p - centre| - R it never subtracts two 6.36e6 m numbers in f32. Layer
// boundaries are then quadratics in the ray parameter, solved exactly.

import super::bindings::{clouds, shape_noise, detail_noise, noise_sampler, weather_map};
import super::storm::storm_shape;

const PI: f32 = 3.14159265358979;
const FRAC_1_4PI: f32 = 0.0795774715459477;
const FAR: f32 = 1e30;

// Half width of the coverage ramp in the weather map's (uniform) values.
// Wide on purpose: the ramp hands the edge to the shape noise, which erodes
// it, instead of the map cutting vertical walls.
const COVER_RAMP: f32 = 0.18;
// How far the weather map's type channel moves the preset's type.
const TYPE_SPREAD: f32 = 0.35;
// Detail erosion strength (Schneider: 0.2 to 0.4).
const DETAIL_STRENGTH: f32 = 0.5;
// Share of the erosion a fully filled deck is spared.
const FILL_SPARES: f32 = 0.6;
// Curl distortion of the detail lookup, in detail tiles: most at the base
// (wisps torn by the turbulence below the deck), some at the top so billows
// do not line up.
const CURL_BASE: f32 = 0.12;
const CURL_TOP: f32 = 0.04;
const CURL_FOOTPRINT: f32 = 10.0;
// The near octave: the detail volume again at FINE_FREQUENCY times its
// frequency, weighted FINE_WEIGHT, faded in as the footprint falls from
// FINE_FAR to FINE_NEAR metres (about 3 km to 1.5 km away on High).
const FINE_FREQUENCY: f32 = 4.0;
const FINE_WEIGHT: f32 = 0.3;
const FINE_FAR: f32 = 5.0;
const FINE_NEAR: f32 = 2.5;
// Column thickness (weather map B: cells, A: a smooth field). A thin column
// keeps MIN_THICKNESS of the layer, its base raised by BASE_SHARE of what
// it loses and its top lowered by the rest.
const MIN_THICKNESS: f32 = 0.2;
const BASE_SHARE: f32 = 0.1;
// Weight of the cells against the smooth field, and the contrast of their
// sum (above 1 favours thin lanes and thick cores).
const CELL_WEIGHT: f32 = 0.5;
const THICKNESS_CONTRAST: f32 = 1.4;
// Where a field ends its columns pinch towards this height in them, so a
// break is lens-shaped instead of a flat slit.
const PINCH_HEIGHT: f32 = 0.45;
// Liquid water grows with height above the local base (adiabatic ascent),
// so bases are soft, and a column's optical depth grows with the square of
// its thickness: thick cores are dense, thin lanes translucent. BASE_DENSITY
// is the density at the base relative to the top of a full-depth column,
// and COLUMN_GAIN keeps the deck's mean optical depth where it was.
const BASE_DENSITY: f32 = 0.35;
const COLUMN_GAIN: f32 = 2.5;
// A cloud's boundary is sharp (droplets form at the condensation surface),
// but a threshold of smooth noise ramps up over a hundred metres or more.
// Density steps up by EDGE_DENSITY within EDGE_WIDTH of zero, so the rim
// turns opaque within a few metres and the detail erosion carves crisp
// billows out of it instead of haze. The noise's own variation rides on top
// of the step.
const EDGE_WIDTH: f32 = 0.06;
const EDGE_DENSITY: f32 = 0.35;
// Height in the column (0 to 1) by which the sharpening is full.
const EDGE_FROM: f32 = 0.35;
// Voxel sizes, metres, for choosing noise mips from the step length.
const SHAPE_VOXEL: f32 = 25.0;
const DETAIL_VOXEL: f32 = 12.5;
// Storm clouds (`storm.wesl`). Their billows are the shape noise at this
// share of its frequency (kilometre-sized turrets), with the noise at its
// own frequency on them.
const STORM_BILLOWS: f32 = 0.4;
const STORM_BILLOW_WEIGHT: f32 = 0.65;
// Contrast of the noise that swells a tower into turrets.
const STORM_TURRETS: f32 = 3.0;
// Density deep inside a tower, before the noise's variation.
const STORM_CORE: f32 = 0.55;
// The anvil is ice: fewer, larger particles, a fraction of the extinction
// of the water cloud below, and no sharp rim.
const ICE_DENSITY: f32 = 0.22;
// Share of the detail erosion a storm cloud is spared.
const STORM_FILL: f32 = 0.5;

// Diffusion constant of a conservative slab, 0.75 (1 - g) with the droplet
// asymmetry g = 0.85: a slab of optical depth tau passes 1 / (1 + K tau).
const DIFFUSION_K: f32 = 0.1125;
// Dual-lobe Henyey-Greenstein: forward and back lobes and their mix.
const PHASE_FORWARD: f32 = 0.8;
const PHASE_BACK: f32 = -0.3;
const PHASE_MIX: f32 = 0.8;
// Schneider's powder, applied more when looking away from the light.
const POWDER_STRENGTH: f32 = 0.5;

fn remap(value: f32, low: f32, high: f32, new_low: f32, new_high: f32) -> f32 {
    return new_low + (value - low) / (high - low) * (new_high - new_low);
}

// Height above the ground (the sphere to second order).
fn height_at(p: vec3<f32>) -> f32 {
    let r = p.xz - clouds.planet_center.xz;
    return p.y + dot(r, r) / (2.0 * clouds.planet_radius);
}

// Normalised height in the layer, 0 at the base and 1 at the top.
fn layer_fraction(h: f32) -> f32 {
    return (h - clouds.base) / (clouds.top - clouds.base);
}

// The interval of t along origin + t * dir where the height is at most
// `height`. Height along a ray is a convex quadratic, so this is a single
// interval (possibly empty: x > y).
fn below(origin: vec3<f32>, dir: vec3<f32>, height: f32) -> vec2<f32> {
    let r = origin.xz - clouds.planet_center.xz;
    let inv_2r = 0.5 / clouds.planet_radius;
    let a = dot(dir.xz, dir.xz) * inv_2r;
    let b = dir.y + 2.0 * dot(r, dir.xz) * inv_2r;
    let c = height_at(origin) - height;
    if (a < 1e-12) {
        if (abs(b) < 1e-12) {
            return select(vec2(FAR, -FAR), vec2(-FAR, FAR), c <= 0.0);
        }
        let t = -c / b;
        return select(vec2(t, FAR), vec2(-FAR, t), b > 0.0);
    }
    let disc = b * b - 4.0 * a * c;
    if (disc < 0.0) {
        return vec2(FAR, -FAR);
    }
    // Numerically stable roots.
    let q = -0.5 * (b + select(-1.0, 1.0, b >= 0.0) * sqrt(disc));
    let t0 = q / a;
    let t1 = c / q;
    return vec2(min(t0, t1), max(t0, t1));
}

// The first stretch of the ray inside the layer, within [0, limit].
// x > y when the ray misses the layer.
fn layer_segment(origin: vec3<f32>, dir: vec3<f32>, limit: f32) -> vec2<f32> {
    let under_top = below(origin, dir, clouds.top);
    let under_base = below(origin, dir, clouds.base);
    let under_ground = below(origin, dir, 0.0);
    var end = limit;
    if (under_ground.x <= under_ground.y && under_ground.x > 0.0) {
        end = min(end, under_ground.x);
    }
    // Before the ray first drops below the base...
    var segment = vec2(max(under_top.x, 0.0), min(under_top.y, end));
    if (under_base.x <= under_base.y) {
        let first = vec2(segment.x, min(segment.y, under_base.x));
        if (first.x < first.y) {
            return first;
        }
        // ...or after it rises above it again.
        segment.x = max(segment.x, under_base.y);
    }
    return segment;
}

// Coverage at a point, from the weather map: `edge` is the map's ramp
// (0 outside a cloud field, 1 well inside), `coverage` what the density
// remap uses, `kind` the cloud type, and `column` the local base and top
// (heights above the ground).
struct Weather {
    edge: f32,
    coverage: f32,
    kind: f32,
    column: vec2<f32>,
}

fn weather_at(p: vec3<f32>) -> Weather {
    let uv = (p.xz - clouds.weather_offset) / clouds.weather_tile;
    let w = textureSampleLevel(weather_map, noise_sampler, uv, 0.0);
    // The map's R is uniform on [0, 1], so 1 - cover is the threshold that
    // covers a share `cover` of the map.
    let threshold = 1.0 - clouds.cover;
    let edge = smoothstep(threshold - COVER_RAMP, threshold + COVER_RAMP, w.r)
        * clamp(clouds.cover * 20.0, 0.0, 1.0);
    // Inside covered areas a broken or scattered sky keeps gaps between its
    // cells; only near-full cover closes the deck.
    let coverage = edge * mix(0.62, 1.0, smoothstep(0.75, 1.0, clouds.cover));
    let kind = clamp(clouds.kind + (w.g - 0.5) * TYPE_SPREAD, 0.0, 1.0);
    return Weather(edge, coverage, kind, column(w.b, w.a, edge));
}

// How thick a column of the deck is, 0 a thin lane to 1 a full cell, from
// the cell field and the smooth field (both uniform on 0..1).
fn column_thickness(cells: f32, field: f32) -> f32 {
    let sum = mix(field, cells, CELL_WEIGHT);
    return clamp(0.5 + (sum - 0.5) * THICKNESS_CONTRAST, 0.0, 1.0);
}

// Showers fall from the thick cells of the deepest parts of a cloud field
// (the smooth thickness field over SHAFT_FIELD, about a fifth of the
// sky, and in it the cell field over SHAFT_CELLS): single shafts some
// kilometres apart, 0 outside them and 1 in the middle of one.
const SHAFT_FIELD: vec2<f32> = vec2<f32>(0.78, 0.86);
const SHAFT_CELLS: vec2<f32> = vec2<f32>(0.15, 0.5);
// The shower around the eye reaches this far, metres: even to the first
// distance, handing over to the shafts under the cells by the second.
const SHAFT_NEAR: vec2<f32> = vec2<f32>(800.0, 3000.0);

// Length of the path through the shower around the eye, for a ray that
// ends at distance `t`: the integral of 1 - smoothstep(SHAFT_NEAR, t).
fn local_shower_path(t: f32) -> f32 {
    let span = SHAFT_NEAR.y - SHAFT_NEAR.x;
    let x = clamp((t - SHAFT_NEAR.x) / span, 0.0, 1.0);
    return min(t, SHAFT_NEAR.x) + span * (x - x * x * x + 0.5 * x * x * x * x);
}

// The share of a shaft's core at a point below the cloud base. The rain
// trails behind its cloud as it falls into slower air (a parabola: the
// wind falls off evenly to the ground), so the map is read that far ahead.
fn rain_shaft(p: vec3<f32>) -> f32 {
    let fallen = clamp(1.0 - height_at(p) / clouds.base, 0.0, 1.0);
    let source = p.xz + clouds.rain_trail * fallen * fallen;
    let uv = (source - clouds.weather_offset) / clouds.weather_tile;
    let w = textureSampleLevel(weather_map, noise_sampler, uv, 0.0);
    let threshold = 1.0 - clouds.cover;
    let covered = smoothstep(threshold, threshold + COVER_RAMP, w.r);
    return covered * smoothstep(SHAFT_FIELD.x, SHAFT_FIELD.y, w.a)
        * smoothstep(SHAFT_CELLS.x, SHAFT_CELLS.y, w.b);
}

// The local base and top of the deck over a column, from the cell field
// `cells`, the smooth field `field` (both uniform on 0..1) and the field
// edge ramp `edge`. Thick cells reach the layer's base and top; thin lanes
// between them keep MIN_THICKNESS of it; at a field's edge base and top
// meet at PINCH_HEIGHT.
fn column(cells: f32, field: f32, edge: f32) -> vec2<f32> {
    let depth = clouds.top - clouds.base;
    let thick = column_thickness(cells, field);
    let lost = (1.0 - mix(MIN_THICKNESS, 1.0, thick)) * depth;
    let base = clouds.base + lost * BASE_SHARE;
    let top = clouds.top - lost * (1.0 - BASE_SHARE);
    let pinch = base + (top - base) * PINCH_HEIGHT;
    let open = sqrt(edge);
    return vec2(mix(pinch, base, open), mix(pinch, top, open));
}

// Density profile in the layer by cloud type: rises from the base, holds,
// then thins to the top. Stratus is flat and low in its layer,
// stratocumulus rounded, cumulus tall with a long top.
fn height_gradient(fraction: f32, kind: f32) -> f32 {
    let stratus = vec4(0.0, 0.12, 0.40, 0.70);
    let stratocumulus = vec4(0.0, 0.18, 0.45, 0.90);
    let cumulus = vec4(0.0, 0.10, 0.30, 1.00);
    var g: vec4<f32>;
    if (kind < 0.5) {
        g = mix(stratus, stratocumulus, kind * 2.0);
    } else {
        g = mix(stratocumulus, cumulus, kind * 2.0 - 1.0);
    }
    return smoothstep(g.x, g.y, fraction) * (1.0 - smoothstep(g.z, g.w, fraction));
}

struct Sample {
    // Density 0 to COLUMN_GAIN (times `clouds.extinction` gives 1/m).
    density: f32,
    // Height in the local column, 0 at its base and 1 at its top.
    fraction: f32,
    // The local column's base and top, heights above the ground.
    column: vec2<f32>,
    // 1 in a storm cell's cloud, 0 in the layer.
    storm: f32,
    // In a storm cloud: cloud between the sample and the open sky, metres,
    // and the share of ice cloud (the anvil).
    open: f32,
    ice: f32,
}

// Density from the weather map and the shape noise only (light march,
// empty-space skipping). `footprint` is the size the sample stands for,
// metres (the pixel's width across the view ray, or the light step), and
// picks the noise mips.
fn coarse_density(p: vec3<f32>, footprint: f32) -> Sample {
    let h = height_at(p);
    var sample = layer_density(p, h, footprint);
    if (clouds.storm_count > 0u && h > clouds.base && h < clouds.storm_top) {
        let storm = storm_density(p, h, footprint);
        if (storm.density > sample.density) {
            sample = storm;
        }
    }
    return sample;
}

// A storm cell's cloud: its shape (`storm.wesl`) filled with the shape
// noise, solid inside and broken into billows towards its surface.
fn storm_density(p: vec3<f32>, h: f32, footprint: f32) -> Sample {
    let bound = storm_shape(p.xz, h, 1.0);
    if (bound.cover <= 0.0) {
        return Sample(0.0, bound.fraction, bound.column, 1.0, 0.0, 0.0);
    }
    let coords = vec3(p.x - clouds.shape_offset.x, h, p.z - clouds.shape_offset.y) / clouds.shape_tile;
    let lod = max(log2(footprint / SHAPE_VOXEL), 0.0);
    let big = textureSampleLevel(shape_noise, noise_sampler, coords * STORM_BILLOWS, lod);
    // Turrets: the low Worley octave has round cells, bright in the middle.
    let shape = storm_shape(p.xz, h, clamp((big.g - 0.5) * STORM_TURRETS, -1.0, 1.0));
    if (shape.cover <= 0.0) {
        return Sample(0.0, shape.fraction, shape.column, 1.0, 0.0, 0.0);
    }
    let s = textureSampleLevel(shape_noise, noise_sampler, coords, lod);
    let fbm = s.g * 0.625 + s.b * 0.25 + s.a * 0.125;
    let billows = clamp(remap(mix(s.r, big.r, STORM_BILLOW_WEIGHT), fbm - 1.0, 1.0, 0.0, 1.0), 0.0, 1.0);
    // Ice cloud has no cells: the anvil takes the large billows only.
    let noise = mix(billows, big.r, shape.ice);
    var density = clamp(remap(noise, 1.0 - shape.cover, 1.0, 0.0, 1.0), 0.0, 1.0);
    density = mix(density, STORM_CORE + (1.0 - STORM_CORE) * noise, shape.cover * shape.cover);
    // Water cloud has a sharp surface; the anvil's ice thins out.
    density += EDGE_DENSITY * smoothstep(0.0, EDGE_WIDTH, density) * (1.0 - shape.ice);
    density = min(density, 1.0) * mix(1.0, ICE_DENSITY, shape.ice);
    return Sample(density * COLUMN_GAIN, shape.fraction, shape.column, 1.0, shape.open, shape.ice);
}

// The layer's density at a point at height `h`.
fn layer_density(p: vec3<f32>, h: f32, footprint: f32) -> Sample {
    let empty = Sample(0.0, layer_fraction(h), vec2(clouds.base, clouds.top), 0.0, 0.0, 0.0);
    if (h <= clouds.base || h >= clouds.top) {
        return empty;
    }
    let weather = weather_at(p);
    let column = weather.column;
    let fraction = (h - column.x) / max(column.y - column.x, 1.0);
    if (fraction <= 0.0 || fraction >= 1.0) {
        return Sample(0.0, fraction, column, 0.0, 0.0, 0.0);
    }
    let gradient = height_gradient(fraction, weather.kind);
    let coverage = weather.coverage;
    if (coverage * gradient <= 1e-3) {
        return Sample(0.0, fraction, column, 0.0, 0.0, 0.0);
    }
    let coords = vec3(p.x - clouds.shape_offset.x, h, p.z - clouds.shape_offset.y) / clouds.shape_tile;
    let lod = max(log2(footprint / SHAPE_VOXEL), 0.0);
    let s = textureSampleLevel(shape_noise, noise_sampler, coords, lod);
    let fbm = s.g * 0.625 + s.b * 0.25 + s.a * 0.125;
    let shape = clamp(remap(s.r, fbm - 1.0, 1.0, 0.0, 1.0), 0.0, 1.0) * gradient;
    var density = clamp(remap(shape, 1.0 - coverage, 1.0, 0.0, 1.0), 0.0, 1.0) * coverage;
    // Fill closes the holes inside covered areas: a closed deck keeps its
    // structure as density variation. Outside coverage it adds nothing.
    density = mix(density, gradient * (0.3 + 0.7 * s.r) * coverage, clouds.fill);
    // Sharp sides and tops; bases stay soft and ragged.
    density += EDGE_DENSITY * smoothstep(0.0, EDGE_WIDTH, density)
        * smoothstep(0.0, EDGE_FROM, fraction);
    density = min(density, 1.0);
    // Soft bases, denser tops, denser thick columns.
    let above_base = (h - column.x) / (clouds.top - clouds.base);
    density *= mix(BASE_DENSITY, 1.0, above_base);
    return Sample(density * COLUMN_GAIN, fraction, column, 0.0, 0.0, 0.0);
}

// Full density: the coarse density eroded by the detail noise at its edges
// (wispy near the base, billowy higher up).
fn density_at(p: vec3<f32>, footprint: f32) -> Sample {
    var sample = coarse_density(p, footprint);
    // Ice cloud is smooth: the anvil has no billows to carve.
    if (sample.density <= 0.0 || sample.ice >= 1.0) {
        return sample;
    }
    let h = height_at(p);
    let coords = vec3(
        p.x - clouds.detail_offset.x,
        h - clouds.detail_offset.y,
        p.z - clouds.detail_offset.z,
    ) / clouds.detail_tile;
    let lod = max(log2(footprint / DETAIL_VOXEL), 0.0);
    // The curl field (swirls of about a hundred metres), then the
    // distorted lookup. The distortion is tens of metres, so it fades out
    // as the sample's footprint nears CURL_FOOTPRINT (far clouds, the light
    // march's steps) and the lookup is skipped.
    var warped = coords;
    let curl_fade = 1.0 - smoothstep(0.6 * CURL_FOOTPRINT, CURL_FOOTPRINT, footprint);
    if (curl_fade > 0.0) {
        let curl = textureSampleLevel(detail_noise, noise_sampler, coords, lod).gba * 2.0 - 1.0;
        warped += curl * mix(CURL_BASE, CURL_TOP, sample.fraction) * curl_fade;
    }
    var fbm = textureSampleLevel(detail_noise, noise_sampler, warped, lod).r;
    let fine = smoothstep(FINE_FAR, FINE_NEAR, footprint);
    if (fine > 0.0) {
        let fine_lod = max(log2(footprint * FINE_FREQUENCY / DETAIL_VOXEL), 0.0);
        let near = textureSampleLevel(detail_noise, noise_sampler, warped * FINE_FREQUENCY, fine_lod).r;
        fbm = mix(fbm, mix(fbm, near, FINE_WEIGHT), fine);
    }
    let modifier = mix(fbm, 1.0 - fbm, clamp(sample.fraction * 4.0, 0.0, 1.0));
    // A closed deck (fill) is eroded less, so the thin lanes between its
    // cells do not open.
    let coarse = sample.density / COLUMN_GAIN;
    let fill = mix(clouds.fill, STORM_FILL, sample.storm);
    let erosion = modifier * DETAIL_STRENGTH * (1.0 - FILL_SPARES * fill);
    sample.density = clamp(remap(coarse, erosion, 1.0, 0.0, 1.0), 0.0, 1.0)
        * COLUMN_GAIN;
    return sample;
}

fn henyey_greenstein(cos_theta: f32, g: f32) -> f32 {
    let denom = 1.0 + g * g - 2.0 * g * cos_theta;
    return FRAC_1_4PI * (1.0 - g * g) / (denom * sqrt(denom));
}

// Dual-lobe phase function: a strong forward lobe (silver lining) and a
// weak back lobe.
fn cloud_phase(cos_theta: f32) -> f32 {
    return mix(
        henyey_greenstein(cos_theta, PHASE_BACK),
        henyey_greenstein(cos_theta, PHASE_FORWARD),
        PHASE_MIX,
    );
}

// Beer-Powder (Schneider 2015): Beer-Lambert towards the light, darkened
// where little cloud lies towards the light, more so when the viewer looks
// away from it.
fn beer_powder(depth_to_light: f32, cos_theta: f32) -> f32 {
    let beer = exp(-depth_to_light);
    let powder = 1.0 - exp(-2.0 * depth_to_light);
    return beer * mix(1.0, powder, POWDER_STRENGTH * 0.5 * (1.0 - cos_theta));
}

// Mean diffuse radiance inside a conservative slab lit by an irradiance E
// on one face (two-stream diffusion), per unit E: E / pi at the lit face,
// E T / pi at the far face with T = 1 / (1 + K tau), linear in between.
// `towards` is the optical depth to the lit face, `away` to the far face.
// The last factor is the share of light the slab scatters at all, so thin
// wisps stay translucent instead of glowing.
fn diffusion(towards: f32, away: f32) -> f32 {
    let total = towards + away;
    return (1.0 + DIFFUSION_K * away) / (1.0 + DIFFUSION_K * total) * (1.0 - exp(-total)) / PI;
}
