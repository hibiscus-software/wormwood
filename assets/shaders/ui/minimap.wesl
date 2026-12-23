/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

// Minimap face: a north-up map texture, panned to the player, optionally
// turned to the player's heading, cut to a circle. With no map it draws a
// bare grid instead. Rim, ticks, arrow and labels are ordinary UI nodes on
// top.

import bevy_ui_render::ui_vertex_output::UiVertexOutput;

// xy: player position in map UV. zw: map UV covered by one minimap radius.
@group(1) @binding(0) var<uniform> view: vec4<f32>;
// x, y: cos and sin of the map turn. z: map opacity. w: 1 if a map is bound.
@group(1) @binding(1) var<uniform> turn: vec4<f32>;
// Tint under the map (linear rgb, alpha).
@group(1) @binding(2) var<uniform> base: vec4<f32>;
// Grid lines of the empty state (linear rgb, alpha).
@group(1) @binding(3) var<uniform> grid: vec4<f32>;
@group(1) @binding(4) var map_texture: texture_2d<f32>;
@group(1) @binding(5) var map_sampler: sampler;
// x: strength of the whole face, 0 to 1 (the HUD's fades and opacity).
@group(1) @binding(6) var<uniform> fade: vec4<f32>;

// `top` over `under`, both straight alpha.
fn over(top: vec4<f32>, under: vec4<f32>) -> vec4<f32> {
    let a = top.a + under.a * (1.0 - top.a);
    let rgb = (top.rgb * top.a + under.rgb * under.a * (1.0 - top.a)) / max(a, 0.0001);
    return vec4<f32>(rgb, a);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let p = in.uv * 2.0 - 1.0;              // -1..1, y down, centre at the player
    let r = length(p);
    let px = 2.0 / max(in.size.x, 1.0);     // one pixel in p units
    let inside = 1.0 - smoothstep(1.0 - 1.5 * px, 1.0, r);

    // Turn screen space into map space, then pan to the player.
    let q = vec2<f32>(p.x * turn.x - p.y * turn.y, p.x * turn.y + p.y * turn.x);
    let map_uv = view.xy + q * view.zw;
    let on_sheet = step(0.0, map_uv.x) * step(map_uv.x, 1.0) * step(0.0, map_uv.y) * step(map_uv.y, 1.0);
    // The sheet has a mip chain: zoomed out, its one-texel lines would
    // otherwise crawl as the map turns.
    let texel = textureSample(map_texture, map_sampler, map_uv);
    let has_map = turn.w;

    var color = base;
    color = over(vec4<f32>(texel.rgb, texel.a * turn.z * on_sheet * has_map), color);

    // Darken toward the rim so the ring and ticks stay readable over the map.
    let rim = pow(clamp((r - 0.72) / 0.28, 0.0, 1.0), 2.0) * 0.47 * has_map;
    color = over(vec4<f32>(base.rgb, rim), color);

    // Empty state: lines at 0.4 and 0.8 of the radius, both axes.
    let d = min(
        min(abs(abs(p.x) - 0.4), abs(abs(p.x) - 0.8)),
        min(abs(abs(p.y) - 0.4), abs(abs(p.y) - 0.8)),
    );
    let line = (1.0 - smoothstep(0.5 * px, 1.5 * px, d)) * (1.0 - has_map);
    color = over(vec4<f32>(grid.rgb, grid.a * line), color);

    return vec4<f32>(color.rgb, color.a * inside * fade.x);
}
