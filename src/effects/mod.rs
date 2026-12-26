/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! The pooled quads every effect is made of (handoff V10, step 0): one
//! name for the pieces the weapons' effects built (record 0051), so that
//! what else throws dust and smoke is written against `crate::effects`
//! and not against the weapons.
//!
//! The files are still under `src/weapon/effects/`; moving them here is
//! for after handoff W6. Nothing here is a plugin: whoever uses the
//! pieces has pools, sheets and meshes of its own, with its own upper
//! counts, so that a burst of rifle fire and a convoy cannot take each
//! other's quads.
//!
//! - [`pool`]: the quads. Each has a life, a velocity, a size at each
//!   end of its life, a tint, a weight and frames on a sheet; it can lie
//!   along the way it flies ([`pool::Facing::Flying`]) and can be fixed
//!   to a body that moves (`anchor`). A full pool gives the place of the
//!   quad nearest its end to a new one.
//! - [`sheet`]: a sheet is a grid of cells; [`sheet::image_from`] makes
//!   one of whatever is to be in each cell.
//! - [`draw`]: a sheet's quads as one mesh, turned to the eye on the
//!   CPU ([`draw::fill`], [`draw::mesh`], [`draw::put`]).

pub(crate) use crate::weapon::effects::rgb;
pub use crate::weapon::effects::{Rgb, draw, pool, sheet};
