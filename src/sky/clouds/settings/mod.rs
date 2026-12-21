/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Cloud budgets per quality tier (`core::CloudQuality`).

use bevy::math::UVec2;

use crate::core::GraphicsQuality;

/// The window size the trace budgets are set at: above it a tier traces no
/// more pixels, so the cost stops growing with the window.
const BUDGET_WINDOW: UVec2 = UVec2::new(2560, 1440);

/// What one tier spends on clouds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CloudBudget {
    /// The trace runs at the view size divided by this (rounded up), or
    /// smaller when that would exceed [`CloudBudget::trace_pixels`].
    pub trace_divisor: u32,
    /// Most pixels traced per frame: what the divisor gives at
    /// [`BUDGET_WINDOW`].
    pub trace_pixels: u32,
    /// Most samples along a view ray through the layer.
    pub steps: u32,
    /// Samples towards the light from each view sample.
    pub light_steps: u32,
    /// Edge of each cloud shadow map, texels.
    pub shadow_map_size: u32,
    /// Weight of the new frame in the temporal accumulation (the rest is
    /// history). Lower is smoother and slower to follow change.
    pub history_blend: f32,
}

/// The budget of a tier.
pub fn budget(tier: GraphicsQuality) -> CloudBudget {
    match tier {
        GraphicsQuality::Low => CloudBudget {
            trace_divisor: 4,
            trace_pixels: pixels_at(4),
            steps: 40,
            light_steps: 4,
            shadow_map_size: 256,
            history_blend: 0.1,
        },
        GraphicsQuality::Medium => CloudBudget {
            trace_divisor: 3,
            trace_pixels: pixels_at(3),
            steps: 56,
            light_steps: 5,
            shadow_map_size: 512,
            history_blend: 0.1,
        },
        GraphicsQuality::High => CloudBudget {
            trace_divisor: 2,
            trace_pixels: pixels_at(2),
            steps: 60,
            light_steps: 6,
            shadow_map_size: 512,
            history_blend: 0.1,
        },
        GraphicsQuality::Ultra => CloudBudget {
            trace_divisor: 2,
            trace_pixels: pixels_at(2),
            steps: 112,
            light_steps: 6,
            shadow_map_size: 1024,
            history_blend: 0.1,
        },
    }
}

/// Pixels traced at [`BUDGET_WINDOW`] with a divisor.
const fn pixels_at(divisor: u32) -> u32 {
    BUDGET_WINDOW.x.div_ceil(divisor) * BUDGET_WINDOW.y.div_ceil(divisor)
}

impl CloudBudget {
    /// The trace size for a view: the view divided by `trace_divisor`,
    /// scaled down further (by area, keeping the aspect ratio) to at most
    /// `trace_pixels`. The ratio need not be whole; the passes work in
    /// normalised coordinates.
    pub fn trace_size(&self, view: UVec2) -> UVec2 {
        let view = view.max(UVec2::ONE);
        let pixels = view.x as f32 * view.y as f32;
        let scale = (1.0 / self.trace_divisor.max(1) as f32)
            .min((self.trace_pixels as f32 / pixels).sqrt());
        (view.as_vec2() * scale).ceil().as_uvec2().max(UVec2::ONE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_grow() {
        for pair in GraphicsQuality::ALL.windows(2) {
            let (lower, higher) = (budget(pair[0]), budget(pair[1]));
            assert!(higher.steps >= lower.steps);
            assert!(higher.trace_divisor <= lower.trace_divisor);
            assert!(higher.shadow_map_size >= lower.shadow_map_size);
            assert!(higher.trace_pixels >= lower.trace_pixels);
        }
    }

    #[test]
    fn trace_stops_growing_at_the_budget() {
        for tier in GraphicsQuality::ALL {
            let budget = budget(tier);
            let d = budget.trace_divisor;
            // At or below the budget window: the divisor alone.
            for view in [UVec2::new(1920, 1080), BUDGET_WINDOW] {
                assert_eq!(budget.trace_size(view), view.map(|v| v.div_ceil(d)));
            }
            // Above it, 4K and ultrawide: within a row and a column of the
            // budget, aspect ratio kept.
            for view in [UVec2::new(3840, 2160), UVec2::new(5120, 1440)] {
                let trace = budget.trace_size(view);
                let area = trace.x * trace.y;
                assert!(
                    area <= budget.trace_pixels + trace.x + trace.y + 1,
                    "{tier:?} {view}"
                );
                assert!(area >= budget.trace_pixels * 99 / 100, "{tier:?} {view}");
                let aspect = |v: UVec2| v.x as f32 / v.y as f32;
                assert!((aspect(trace) - aspect(view)).abs() < 0.01);
            }
        }
    }
}
