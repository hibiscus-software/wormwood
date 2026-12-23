/*
 * Copyright (C), 2026 Hibiscus Software. Some rights reserved. This work is
 * licensed under the terms of the MIT license which can be found in the
 * root directory of this project.
 */

//! Quick Use: ten keys, each a link to something the holder carries. A
//! link stores nothing; it clears when the item leaves the holder.

use crate::inventory::instance::{Holder, ItemId, Items};

/// Keys `1` to `0`, as slots 0 to 9.
pub const QUICK_SLOTS: u8 = 10;

/// The order in which free keys are handed out: `1`, `2` and `3` are kept
/// for the holster, the sling and the back, so assignment starts at `4`.
const HAND_OUT: [u8; 10] = [3, 4, 5, 6, 7, 8, 9, 0, 1, 2];

/// The character on a slot's key.
pub fn key_label(slot: u8) -> char {
    char::from(b'0' + (slot + 1) % 10)
}

impl Items {
    pub fn quick(&self, holder: Holder, slot: u8) -> Option<ItemId> {
        self.quick.get(&(holder, slot)).copied()
    }

    /// The slot that links to an instance.
    pub fn quick_slot_of(&self, holder: Holder, id: ItemId) -> Option<u8> {
        self.quick
            .iter()
            .find(|((by, _), linked)| *by == holder && **linked == id)
            .map(|((_, slot), _)| *slot)
    }

    pub fn first_free_quick(&self, holder: Holder) -> Option<u8> {
        HAND_OUT
            .into_iter()
            .find(|slot| !self.quick.contains_key(&(holder, *slot)))
    }

    /// Links a slot to an instance, which leaves any slot it had.
    pub(in crate::inventory) fn link(&mut self, holder: Holder, slot: u8, id: ItemId) {
        self.unlink(holder, id);
        self.quick.insert((holder, slot), id);
    }

    pub(in crate::inventory) fn unlink(&mut self, holder: Holder, id: ItemId) {
        self.quick
            .retain(|(by, _), linked| !(*by == holder && *linked == id));
    }

    /// Clears every link whose item its holder no longer carries.
    pub(in crate::inventory) fn clean_quick(&mut self) {
        let stale: Vec<_> = self
            .quick
            .iter()
            .filter(|((holder, _), id)| !self.carried(**id, *holder))
            .map(|(key, _)| *key)
            .collect();
        for key in stale {
            self.quick.remove(&key);
        }
    }
}
