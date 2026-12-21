/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! What the cloud march writes instead of the lit result, for judging the
//! medium and its lighting (docs/decisions/0014-sky-realism.md). Off in
//! normal play; `debug` selects it from `WORMWOOD_CLOUD_VIEW`.

use bevy::prelude::*;

/// The cloud march's debug view. The codes match `shaders/clouds/march.wesl`.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CloudDebugView {
    /// The lit clouds.
    #[default]
    Off,
    /// Transmittance along the view ray, white where clear.
    Transmittance,
    /// Optical depth towards the brightest light, weighted by where the
    /// light comes from along the ray (log scale, white at 64).
    SunDepth,
    /// Light from the sun and moon only (direct and diffused).
    Direct,
    /// Light from the sky and the ground only.
    Ambient,
    /// Iterations of the march, white at the tier's cap.
    Steps,
    /// Optical depth along the view ray (log scale, white at 64).
    ViewDepth,
}

impl CloudDebugView {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::Transmittance,
        Self::SunDepth,
        Self::Direct,
        Self::Ambient,
        Self::Steps,
        Self::ViewDepth,
    ];

    /// The name used in `WORMWOOD_CLOUD_VIEW`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Transmittance => "transmittance",
            Self::SunDepth => "sun-depth",
            Self::Direct => "direct",
            Self::Ambient => "ambient",
            Self::Steps => "steps",
            Self::ViewDepth => "view-depth",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim().to_ascii_lowercase().replace('_', "-");
        Self::ALL.into_iter().find(|view| view.name() == name)
    }

    /// The shader's code for this view.
    pub fn code(self) -> u32 {
        Self::ALL
            .iter()
            .position(|view| *view == self)
            .expect("listed") as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for view in CloudDebugView::ALL {
            assert_eq!(CloudDebugView::from_name(view.name()), Some(view));
        }
        assert_eq!(
            CloudDebugView::from_name("Sun_Depth"),
            Some(CloudDebugView::SunDepth)
        );
        assert_eq!(CloudDebugView::Off.code(), 0);
    }
}
