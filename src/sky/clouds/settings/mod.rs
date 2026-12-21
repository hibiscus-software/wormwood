/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Cloud budgets per quality tier (`core::CloudQuality`).

use crate::core::GraphicsQuality;

/// What one tier spends on clouds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CloudBudget {
    /// The trace runs at the view size divided by this (rounded up).
    pub trace_divisor: u32,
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
            steps: 40,
            light_steps: 4,
            shadow_map_size: 256,
            history_blend: 0.1,
        },
        GraphicsQuality::Medium => CloudBudget {
            trace_divisor: 3,
            steps: 56,
            light_steps: 5,
            shadow_map_size: 512,
            history_blend: 0.1,
        },
        GraphicsQuality::High => CloudBudget {
            trace_divisor: 2,
            steps: 72,
            light_steps: 6,
            shadow_map_size: 512,
            history_blend: 0.1,
        },
        GraphicsQuality::Ultra => CloudBudget {
            trace_divisor: 2,
            steps: 112,
            light_steps: 6,
            shadow_map_size: 1024,
            history_blend: 0.1,
        },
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
        }
    }
}
