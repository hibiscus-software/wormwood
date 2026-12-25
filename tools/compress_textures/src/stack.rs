/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Texture arrays stacked from textures this tool has already written: one
//! tier of every output of an `each` job becomes the layers of one array,
//! in the order of the entries' names. Nothing is encoded again: the levels
//! of the layers are laid one after another.
//!
//! The far wood reads the plant impostors this way: every plant's views in
//! one binding, a layer per plant (docs/decisions/0018-performance.md).

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::Deserialize;

use crate::{
    format::Format,
    job::{Job, JobFile},
    ktx_file,
};

/// One array, `stacks` in the job file.
#[derive(Deserialize, Clone)]
pub struct Stack {
    /// Name used with `--job`.
    pub name: String,
    /// Name of the `each` job whose outputs are stacked, as the job file
    /// has it (with its `{}`).
    pub of: String,
    /// The tier of that job that is stacked.
    pub tier: String,
    /// Output path without the tier suffix: `<output>.<tier>.ktx2`.
    pub output: String,
}

/// A texture as `ktx_file::write` laid it out: its levels, full size first.
struct Texture {
    vk_format: u32,
    width: usize,
    height: usize,
    levels: Vec<Vec<u8>>,
}

/// Where the level index starts: identifier, header and index.
const LEVEL_INDEX: usize = 80;

fn read(bytes: &[u8]) -> Result<Texture, String> {
    let word = |at: usize| -> Result<usize, String> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes(b.try_into().expect("four bytes")) as usize)
            .ok_or_else(|| "file too short".to_owned())
    };
    let long = |at: usize| -> Result<usize, String> {
        bytes
            .get(at..at + 8)
            .map(|b| u64::from_le_bytes(b.try_into().expect("eight bytes")) as usize)
            .ok_or_else(|| "file too short".to_owned())
    };
    if bytes.get(1..7) != Some(b"KTX 20") {
        return Err("not a KTX2 file".to_owned());
    }
    // pixelDepth, layerCount, faceCount, supercompressionScheme.
    if word(28)? != 0 || word(32)? != 0 || word(36)? != 1 || word(44)? != 0 {
        return Err("not a plain 2D texture without supercompression".to_owned());
    }
    let levels = (0..word(40)?)
        .map(|level| {
            let entry = LEVEL_INDEX + 24 * level;
            let (offset, length) = (long(entry)?, long(entry + 8)?);
            bytes
                .get(offset..offset + length)
                .map(<[u8]>::to_vec)
                .ok_or_else(|| format!("level {level} lies outside the file"))
        })
        .collect::<Result<_, _>>()?;
    Ok(Texture {
        vk_format: word(12)? as u32,
        width: word(20)?,
        height: word(24)?,
        levels,
    })
}

/// The array of `textures`, in their order, as a KTX2 file.
fn stacked(format: Format, textures: &[Texture]) -> Result<Vec<u8>, String> {
    let first = textures.first().ok_or("nothing to stack")?;
    for (layer, texture) in textures.iter().enumerate() {
        if texture.vk_format != format.vk_format() {
            return Err(format!("layer {layer} is not {format:?}"));
        }
        if (texture.width, texture.height, texture.levels.len())
            != (first.width, first.height, first.levels.len())
        {
            return Err(format!(
                "layer {layer} is {}x{}, layer 0 is {}x{}",
                texture.width, texture.height, first.width, first.height
            ));
        }
    }
    let levels: Vec<Vec<u8>> = (0..first.levels.len())
        .map(|level| {
            textures
                .iter()
                .flat_map(|texture| texture.levels[level].iter().copied())
                .collect()
        })
        .collect();
    let refs: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
    let mut file = Vec::new();
    ktx_file::write(
        &mut file,
        format,
        first.width,
        first.height,
        textures.len(),
        &refs,
    )
    .map_err(|e| e.to_string())?;
    Ok(file)
}

impl Stack {
    pub fn output_path(&self) -> PathBuf {
        PathBuf::from(format!("{}.{}.ktx2", self.output, self.tier))
    }

    /// The job whose outputs are stacked and the files of the layers, in
    /// the order of the entries' names.
    pub fn layers<'a>(&self, jobs: &'a [Job]) -> Result<(&'a Job, Vec<PathBuf>), String> {
        let job = jobs
            .iter()
            .find(|job| job.name == self.of)
            .ok_or_else(|| format!("stack {}: no job named {}", self.name, self.of))?;
        let mut entries = job
            .each
            .clone()
            .ok_or_else(|| format!("stack {}: job {} has no `each`", self.name, self.of))?;
        if !job.tiers.iter().any(|tier| tier.name == self.tier) {
            return Err(format!(
                "stack {}: job {} has no tier {}",
                self.name, self.of, self.tier
            ));
        }
        entries.sort();
        let files = entries
            .iter()
            .map(|entry| {
                PathBuf::from(format!(
                    "{}.{}.ktx2",
                    job.output.replace("{}", entry),
                    self.tier
                ))
            })
            .collect();
        Ok((job, files))
    }

    /// Writes the array, unless it is newer than every layer's file.
    pub fn run(&self, file: &JobFile, force: bool) -> Result<(), String> {
        let (job, files) = self.layers(&file.jobs)?;
        println!("{} [{:?}] {} layers", self.name, job.format, files.len());
        let output = self.output_path();
        if let Some(missing) = files.iter().find(|path| !path.exists()) {
            println!(
                "  {} is missing, skipping (run the {} jobs first)",
                missing.display(),
                self.of
            );
            return Ok(());
        }
        let modified = |path: &Path| fs::metadata(path).and_then(|meta| meta.modified()).ok();
        let newest = files.iter().filter_map(|path| modified(path)).max();
        if !force && modified(&output).is_some_and(|written| newest.is_none_or(|n| n <= written)) {
            println!(
                "  {} is up to date, skipping (--force to rebuild)",
                output.display()
            );
            return Ok(());
        }
        let textures = files
            .iter()
            .map(|path| {
                fs::read(path)
                    .map_err(|e| e.to_string())
                    .and_then(|bytes| read(&bytes))
                    .map_err(|e| format!("{}: {e}", path.display()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let bytes = stacked(job.format, &textures).map_err(|e| format!("{}: {e}", self.name))?;
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let partial = PathBuf::from(format!("{}.part", output.display()));
        fs::write(&partial, &bytes)
            .and_then(|()| fs::rename(&partial, &output))
            .map_err(|e| format!("{}: {e}", output.display()))?;
        println!(
            "  {} {}x{} x {} layers, {:.1} MiB",
            output.display(),
            textures[0].width,
            textures[0].height,
            textures.len(),
            bytes.len() as f64 / 1_048_576.0,
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use bevy_asset::RenderAssetUsages;
    use bevy_image::{CompressedImageFormats, Image, ImageSampler, ImageType};
    use wgpu_types::TextureViewDimension;

    use super::*;

    /// A texture twice as wide as high, every byte of it `fill`.
    fn plain(format: Format, fill: u8) -> Vec<u8> {
        let (width, height) = (16, 8);
        let levels: Vec<Vec<u8>> = (0..crate::filter::mip_count(width, height))
            .map(|level| {
                let (w, h) = crate::filter::mip_size(width, height, level);
                vec![fill; format.level_bytes(w, h)]
            })
            .collect();
        let refs: Vec<&[u8]> = levels.iter().map(Vec::as_slice).collect();
        let mut file = Vec::new();
        ktx_file::write(&mut file, format, width, height, 0, &refs).unwrap();
        file
    }

    #[test]
    fn layers_keep_their_order_and_bevy_reads_an_array() {
        let format = Format::Bc7Unorm;
        let textures: Vec<Texture> = [7u8, 8, 9]
            .iter()
            .map(|fill| read(&plain(format, *fill)).unwrap())
            .collect();
        assert_eq!((textures[0].width, textures[0].height), (16, 8));
        let file = stacked(format, &textures).unwrap();

        let reader = ktx2::Reader::new(file.as_slice()).unwrap();
        assert_eq!(reader.header().layer_count, 3);
        assert_eq!(reader.header().level_count, 5);
        let block = format.level_bytes(16, 8);
        let top = reader.levels().next().unwrap().data;
        assert_eq!(top.len(), 3 * block);
        for (layer, fill) in [7u8, 8, 9].iter().enumerate() {
            assert!(
                top[layer * block..][..block].iter().all(|b| b == fill),
                "layer {layer}"
            );
        }

        let image = Image::from_buffer(
            &file,
            ImageType::Extension("ktx2"),
            CompressedImageFormats::BC,
            false,
            ImageSampler::Default,
            RenderAssetUsages::default(),
        )
        .unwrap();
        let descriptor = &image.texture_descriptor;
        assert_eq!((descriptor.size.width, descriptor.size.height), (16, 8));
        assert_eq!(descriptor.size.depth_or_array_layers, 3);
        assert_eq!(descriptor.mip_level_count, 5);
        let view = image.texture_view_descriptor.as_ref().unwrap();
        assert_eq!(view.dimension, Some(TextureViewDimension::D2Array));
    }

    #[test]
    fn unlike_layers_are_refused() {
        let a = read(&plain(Format::Bc7Unorm, 1)).unwrap();
        let mut b = read(&plain(Format::Bc7Unorm, 2)).unwrap();
        b.width = 32;
        assert!(stacked(Format::Bc7Unorm, &[a, b]).is_err());
        let c = read(&plain(Format::Bc5Unorm, 1)).unwrap();
        assert!(stacked(Format::Bc7Unorm, &[c]).is_err());
        assert!(read(b"not a texture").is_err());
    }

    #[test]
    fn the_repo_stacks_name_jobs_and_sort_their_layers() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../assets/textures/compress.ron"
        );
        let file: JobFile = ron::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(file.stacks.len(), 3);
        for stack in &file.stacks {
            let (_, files) = stack.layers(&file.jobs).unwrap();
            assert!(files.len() >= 30, "{}", stack.name);
            assert!(files.is_sorted(), "{}", stack.name);
        }
        let albedo = &file.stacks[0];
        assert_eq!(
            albedo.output_path(),
            PathBuf::from("assets/textures/vegetation/far/albedo.high.ktx2")
        );
        assert_eq!(
            albedo.layers(&file.jobs).unwrap().1[0],
            PathBuf::from("assets/textures/vegetation/impostors/aspen_mature_00_albedo.high.ktx2")
        );
    }
}
