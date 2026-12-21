/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Packed material maps: three greyscale sources in the R, G and B channels
//! of one linear texture (for example roughness, occlusion, height).

use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::{filter::LinearImage, source};

/// The green and blue sources; the job's `source` is the red one.
#[derive(Deserialize, Clone, Debug)]
pub struct Pack {
    pub green: PathBuf,
    pub blue: PathBuf,
}

impl Pack {
    pub fn missing(&self) -> Option<&Path> {
        [&self.green, &self.blue]
            .into_iter()
            .find(|path| !path.exists())
            .map(PathBuf::as_path)
    }
}

/// Loads channel 0 of each source at `width × height` and interleaves them.
pub fn load(red: &Path, pack: &Pack, width: usize, height: usize) -> Result<LinearImage, String> {
    let channels = [
        source::load_channel(red, width, height)?,
        source::load_channel(&pack.green, width, height)?,
        source::load_channel(&pack.blue, width, height)?,
    ];
    Ok(interleave(&channels))
}

fn interleave(channels: &[LinearImage; 3]) -> LinearImage {
    let (width, height) = (channels[0].width, channels[0].height);
    let mut data = Vec::with_capacity(width * height * 3);
    for i in 0..width * height {
        for channel in channels {
            data.push(channel.data[i]);
        }
    }
    LinearImage {
        width,
        height,
        channels: 3,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_interleave_in_order() {
        let plane = |v: f32| LinearImage {
            width: 2,
            height: 1,
            channels: 1,
            data: vec![v, v + 0.5],
        };
        let out = interleave(&[plane(0.1), plane(0.2), plane(0.3)]);
        assert_eq!(out.channels, 3);
        assert_eq!(out.data, vec![0.1, 0.2, 0.3, 0.6, 0.7, 0.8]);
    }
}
