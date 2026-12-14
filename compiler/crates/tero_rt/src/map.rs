use tero_abi::{CollectionKind, KeyKind, MAP_HEADER_SIZE, STORAGE_HEADER_SIZE, VIEW_MAX_LEN, View};

use crate::platform::Platform;
use crate::runtime::{Runtime, Stop};
use crate::storage::{amortised_capacity, round_up_eight};

const LINEAR_SCAN_ENTRIES: u32 = 8;
const INDEX_CAPACITY_BACK: u32 = MAP_HEADER_SIZE;
const INDEX_OFFSET_BACK: u32 = MAP_HEADER_SIZE - 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Callbacks {
    pub equal: u32,
    pub hash: u32,
}

fn mix(mut value: u64) -> u64 {
    value ^= value >> 30;
    value = value.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value ^= value >> 27;
    value = value.wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn hash_bytes(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    mix(hash)
}

impl<P: Platform> Runtime<P> {
    #[cfg(any(test, target_arch = "wasm32"))]
    pub(crate) fn collection_kind(&self, address: u32) -> CollectionKind {
        let word = |index: u32| self.platform.load(address + index * 4);
        CollectionKind {
            stride: word(0),
            key_size: word(1),
            value_offset: word(2),
            value_size: word(3),
            key_kind: word(4),
            entry_block_size: word(5),
            entry_key_offset: word(6),
            entry_value_offset: word(7),
        }
    }

    fn index_capacity(&self, view: View) -> u32 {
        self.platform.load(view.address - INDEX_CAPACITY_BACK)
    }

    fn index_address(&self, view: View) -> u32 {
        view.address + self.platform.load(view.address - INDEX_OFFSET_BACK)
    }

    fn keys_equal(
        &self,
        kind: &CollectionKind,
        callbacks: Callbacks,
        left: u32,
        right: u32,
    ) -> bool {
        match kind.key_kind {
            key if key == KeyKind::Bitwise as u32 => {
                self.platform.bytes(left, kind.key_size)
                    == self.platform.bytes(right, kind.key_size)
            }
            key if key == KeyKind::String as u32 => {
                let text = |address: u32| {
                    let view = View::unpack(self.platform.load_wide(address) as i64);
                    if view.len == 0 {
                        &[][..]
                    } else {
                        self.platform.bytes(view.address, view.len)
                    }
                };
                text(left) == text(right)
            }
            _ => self.platform.call_equal(callbacks.equal, left, right),
        }
    }

    fn key_hash(&self, kind: &CollectionKind, callbacks: Callbacks, key: u32) -> u64 {
        match kind.key_kind {
            key_kind if key_kind == KeyKind::Bitwise as u32 => {
                hash_bytes(self.platform.bytes(key, kind.key_size))
            }
            key_kind if key_kind == KeyKind::String as u32 => {
                let view = View::unpack(self.platform.load_wide(key) as i64);
                if view.len == 0 {
                    hash_bytes(&[])
                } else {
                    hash_bytes(self.platform.bytes(view.address, view.len))
                }
            }
            _ => mix(self.platform.call_hash(callbacks.hash, key)),
        }
    }

    pub(crate) fn map_find(
        &self,
        view: View,
        kind: &CollectionKind,
        callbacks: Callbacks,
        key: u32,
    ) -> Option<u32> {
        if view.len == 0 {
            return None;
        }
        let capacity = self.index_capacity(view);
        if capacity == 0 {
            return (0..view.len).find(|&entry| {
                self.keys_equal(kind, callbacks, view.address + entry * kind.stride, key)
            });
        }
        let index = self.index_address(view);
        let mask = u64::from(capacity - 1);
        let mut slot = self.key_hash(kind, callbacks, key) & mask;
        loop {
            let recorded = self.platform.load(index + slot as u32 * 4);
            if recorded == 0 {
                return None;
            }
            let entry = recorded - 1;
            if entry < view.len
                && self.keys_equal(kind, callbacks, view.address + entry * kind.stride, key)
            {
                return Some(entry);
            }
            slot = (slot + 1) & mask;
        }
    }

    #[cfg(any(test, target_arch = "wasm32"))]
    pub fn map_rehash(&self, view: View, kind_address: u32, callbacks: Callbacks) {
        let kind = self.collection_kind(kind_address);
        self.rehash(view, &kind, callbacks);
    }

    fn record_in_index(&self, index: u32, capacity: u32, hash: u64, entry: u32) {
        let mask = u64::from(capacity - 1);
        let mut slot = hash & mask;
        while self.platform.load(index + slot as u32 * 4) != 0 {
            slot = (slot + 1) & mask;
        }
        self.platform.store(index + slot as u32 * 4, entry + 1);
    }

    fn allocate_map(
        &self,
        kind: &CollectionKind,
        capacity: u32,
        used: u32,
        site: i32,
    ) -> Result<View, Stop> {
        if capacity > VIEW_MAX_LEN {
            return Err(Stop::out_of_memory(site));
        }
        let index_capacity = if capacity > LINEAR_SCAN_ENTRIES {
            (capacity.saturating_mul(2)).next_power_of_two()
        } else {
            0
        };
        let entries = u64::from(capacity) * u64::from(kind.stride);
        let index_offset = (entries + 3) & !3;
        let total = u64::from(MAP_HEADER_SIZE) + index_offset + u64::from(index_capacity) * 4;
        let total = u32::try_from(total).map_err(|_| Stop::out_of_memory(site))?;
        let block = self.allocate_block(total, site)?;
        let view = View {
            address: block + MAP_HEADER_SIZE,
            len: used,
            at_storage_start: true,
        };
        self.platform.store(block, index_capacity);
        self.platform.store(block + 4, index_offset as u32);
        self.write_storage_header(block + 8, capacity, used);
        let index = view.address + index_offset as u32;
        for slot in 0..index_capacity {
            self.platform.store(index + slot * 4, 0);
        }
        Ok(view)
    }

    fn capacity_for(&self, entries: u32) -> u32 {
        if entries <= LINEAR_SCAN_ENTRIES {
            LINEAR_SCAN_ENTRIES
        } else {
            amortised_capacity(entries)
        }
    }

    fn rehash(&self, view: View, kind: &CollectionKind, callbacks: Callbacks) {
        let capacity = self.index_capacity(view);
        if capacity == 0 {
            return;
        }
        let index = self.index_address(view);
        for entry in 0..view.len {
            let hash = self.key_hash(kind, callbacks, view.address + entry * kind.stride);
            self.record_in_index(index, capacity, hash, entry);
        }
    }

    fn rebuild(
        &self,
        view: View,
        kind: &CollectionKind,
        callbacks: Callbacks,
        skip: Option<u32>,
        append: Option<u32>,
        site: i32,
    ) -> Result<View, Stop> {
        let count = view.len - u32::from(skip.is_some()) + u32::from(append.is_some());
        let rebuilt = self.allocate_map(kind, self.capacity_for(count), count, site)?;
        let stride = kind.stride;
        let mut cursor = rebuilt.address;
        let mut copy = |from: u32, entries: u32| {
            if entries > 0 {
                self.platform
                    .copy_within(view.address + from * stride, cursor, entries * stride);
                cursor += entries * stride;
            }
        };
        match skip {
            Some(entry) => {
                copy(0, entry);
                copy(entry + 1, view.len - entry - 1);
            }
            None => copy(0, view.len),
        }
        if let Some(image) = append {
            self.platform.copy_within(image, cursor, stride);
        }
        self.rehash(rebuilt, kind, callbacks);
        Ok(rebuilt)
    }

    fn clone_map(
        &self,
        view: View,
        kind: &CollectionKind,
        callbacks: Callbacks,
        site: i32,
    ) -> Result<View, Stop> {
        if self.storage_used(view) != view.len {
            return self.rebuild(view, kind, callbacks, None, None, site);
        }
        let capacity = self.storage_capacity(view);
        let cloned = self.allocate_map(kind, capacity, view.len, site)?;
        self.platform
            .copy_within(view.address, cloned.address, view.len * kind.stride);
        let index_capacity = self.index_capacity(view);
        if index_capacity > 0 {
            self.platform.copy_within(
                self.index_address(view),
                self.index_address(cloned),
                index_capacity * 4,
            );
        }
        Ok(cloned)
    }

    pub fn map_insert(
        &self,
        view: View,
        kind: &CollectionKind,
        callbacks: Callbacks,
        entry: u32,
        floor: u32,
        site: i32,
    ) -> Result<View, Stop> {
        let stride = kind.stride;
        if view.len == 0 {
            return self.rebuild(view, kind, callbacks, None, Some(entry), site);
        }
        let consuming = floor != 0 && view.address >= self.pool.base();
        if let Some(found) = self.map_find(view, kind, callbacks, entry) {
            if kind.value_size == 0 && consuming {
                return Ok(view);
            }
            let replaced = if consuming {
                view
            } else {
                self.clone_map(view, kind, callbacks, site)?
            };
            self.platform.copy_within(
                entry + kind.value_offset,
                replaced.address + found * stride + kind.value_offset,
                kind.value_size,
            );
            return Ok(replaced);
        }
        let used = self.storage_used(view);
        if consuming && used == view.len && used < self.storage_capacity(view) {
            self.platform
                .copy_within(entry, view.address + view.len * stride, stride);
            self.set_storage_used(view, used + 1);
            let capacity = self.index_capacity(view);
            if capacity > 0 {
                let hash = self.key_hash(kind, callbacks, entry);
                self.record_in_index(self.index_address(view), capacity, hash, view.len);
            }
            return Ok(View {
                len: view.len + 1,
                ..view
            });
        }
        self.rebuild(view, kind, callbacks, None, Some(entry), site)
    }

    pub fn map_remove(
        &self,
        view: View,
        kind: &CollectionKind,
        callbacks: Callbacks,
        key: u32,
        site: i32,
    ) -> Result<View, Stop> {
        let Some(found) = self.map_find(view, kind, callbacks, key) else {
            if view.len == 0 {
                return Ok(view);
            }
            return self.clone_map(view, kind, callbacks, site);
        };
        if view.len == 1 {
            return Ok(View::EMPTY);
        }
        self.rebuild(view, kind, callbacks, Some(found), None, site)
    }

    pub fn map_entries(&self, view: View, kind: &CollectionKind, site: i32) -> Result<View, Stop> {
        if view.len == 0 {
            return Ok(View::EMPTY);
        }
        let block_size = round_up_eight(kind.entry_block_size).ok_or(Stop::out_of_memory(site))?;
        let pointers = u64::from(view.len) * 4;
        let pointers_end = u64::from(STORAGE_HEADER_SIZE) + pointers;
        let blocks_start = (pointers_end + 7) & !7;
        let total = blocks_start + u64::from(view.len) * u64::from(block_size);
        let total = u32::try_from(total).map_err(|_| Stop::out_of_memory(site))?;
        if view.len > VIEW_MAX_LEN {
            return Err(Stop::out_of_memory(site));
        }
        let storage = self.allocate_block(total, site)?;
        self.write_storage_header(storage, view.len, view.len);
        let items = storage + STORAGE_HEADER_SIZE;
        let blocks = storage + blocks_start as u32;
        for entry in 0..view.len {
            let block = blocks + entry * block_size;
            let source = view.address + entry * kind.stride;
            self.platform.store(items + entry * 4, block);
            self.platform
                .copy_within(source, block + kind.entry_key_offset, kind.key_size);
            self.platform.copy_within(
                source + kind.value_offset,
                block + kind.entry_value_offset,
                kind.value_size,
            );
        }
        Ok(View {
            address: items,
            len: view.len,
            at_storage_start: true,
        })
    }

    pub fn set_to_array(&self, view: View, kind: &CollectionKind, site: i32) -> Result<View, Stop> {
        let items = self.storage_allocate(kind.stride, view.len, site)?;
        if view.len > 0 {
            self.platform
                .copy_within(view.address, items.address, view.len * kind.stride);
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests {
    use tero_abi::NO_SITE;

    use super::*;
    use crate::testing::{EQUAL_WORDS, HASH_COLLIDING, HASH_WORD, TestPlatform, runtime};

    const PAIR: CollectionKind = CollectionKind {
        stride: 16,
        key_size: 8,
        value_offset: 8,
        value_size: 8,
        key_kind: KeyKind::Bitwise as u32,
        entry_block_size: 16,
        entry_key_offset: 0,
        entry_value_offset: 8,
    };

    const TEXT_KEYS: CollectionKind = CollectionKind {
        stride: 16,
        key_size: 8,
        value_offset: 8,
        value_size: 8,
        key_kind: KeyKind::String as u32,
        entry_block_size: 16,
        entry_key_offset: 0,
        entry_value_offset: 8,
    };

    const ITEMS: CollectionKind = CollectionKind {
        stride: 8,
        key_size: 8,
        value_offset: 8,
        value_size: 0,
        key_kind: KeyKind::Bitwise as u32,
        entry_block_size: 0,
        entry_key_offset: 0,
        entry_value_offset: 0,
    };

    const NO_CALLBACKS: Callbacks = Callbacks { equal: 0, hash: 0 };

    fn started() -> Runtime<TestPlatform> {
        let runtime = runtime(2, 512);
        runtime.start_main_task().expect("task started");
        let saved = runtime.main_task_block() + crate::task::REGISTERS;
        runtime.copy_registers(saved, runtime.registers_address());
        runtime
    }

    fn insert(
        runtime: &Runtime<TestPlatform>,
        kind: &CollectionKind,
        callbacks: Callbacks,
        view: View,
        key: u64,
        value: u64,
    ) -> View {
        insert_with(runtime, kind, callbacks, view, key, value, 1)
    }

    fn insert_with(
        runtime: &Runtime<TestPlatform>,
        kind: &CollectionKind,
        callbacks: Callbacks,
        view: View,
        key: u64,
        value: u64,
        floor: u32,
    ) -> View {
        let image = runtime.allocate_block(kind.stride, NO_SITE).expect("image");
        runtime.platform.store_wide(image, key);
        if kind.value_size > 0 {
            runtime
                .platform
                .store_wide(image + kind.value_offset, value);
        }
        runtime
            .map_insert(view, kind, callbacks, image, floor, NO_SITE)
            .expect("inserted")
    }

    fn key_slot(runtime: &Runtime<TestPlatform>, key: u64) -> u32 {
        let slot = runtime.allocate_block(8, NO_SITE).expect("slot");
        runtime.platform.store_wide(slot, key);
        slot
    }

    fn get(
        runtime: &Runtime<TestPlatform>,
        kind: &CollectionKind,
        callbacks: Callbacks,
        view: View,
        key: u64,
    ) -> Option<u64> {
        let slot = key_slot(runtime, key);
        runtime.map_find(view, kind, callbacks, slot).map(|entry| {
            runtime
                .platform
                .load_wide(view.address + entry * kind.stride + kind.value_offset)
        })
    }

    fn keys(runtime: &Runtime<TestPlatform>, kind: &CollectionKind, view: View) -> Vec<u64> {
        (0..view.len)
            .map(|entry| {
                runtime
                    .platform
                    .load_wide(view.address + entry * kind.stride)
            })
            .collect()
    }

    fn filled(runtime: &Runtime<TestPlatform>, count: u64) -> View {
        let mut view = View::EMPTY;
        for key in 0..count {
            view = insert(runtime, &PAIR, NO_CALLBACKS, view, key * 3, key * 10);
        }
        view
    }

    #[test]
    fn a_collection_kind_is_read_back_from_memory_as_the_emitter_writes_it() {
        let runtime = started();
        let address = runtime.allocate_block(32, NO_SITE).expect("block");
        for (index, word) in [16, 8, 8, 8, 1, 16, 0, 8].into_iter().enumerate() {
            runtime.platform.store(address + index as u32 * 4, word);
        }
        assert_eq!(runtime.collection_kind(address), PAIR);
    }

    #[test]
    fn rehashing_a_map_whose_index_was_zeroed_makes_every_key_findable_again() {
        let runtime = started();
        let view = filled(&runtime, 40);
        let address = runtime.allocate_block(32, NO_SITE).expect("block");
        for (index, word) in [16, 8, 8, 8, 1, 16, 0, 8].into_iter().enumerate() {
            runtime.platform.store(address + index as u32 * 4, word);
        }
        let index = runtime.index_address(view);
        for slot in 0..runtime.index_capacity(view) {
            runtime.platform.store(index + slot * 4, 0);
        }
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, view, 3), None);
        runtime.map_rehash(view, address, NO_CALLBACKS);
        for key in 0..40 {
            assert_eq!(
                get(&runtime, &PAIR, NO_CALLBACKS, view, key * 3),
                Some(key * 10)
            );
        }
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, view, 1), None);
    }

    #[test]
    fn every_inserted_key_is_found_with_its_value_in_insertion_order() {
        let runtime = started();
        let view = filled(&runtime, 100);
        assert_eq!(view.len, 100);
        for key in 0..100 {
            assert_eq!(
                get(&runtime, &PAIR, NO_CALLBACKS, view, key * 3),
                Some(key * 10)
            );
            assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, view, key * 3 + 1), None);
        }
        assert_eq!(
            keys(&runtime, &PAIR, view),
            (0..100).map(|key| key * 3).collect::<Vec<_>>()
        );
    }

    #[test]
    fn small_maps_have_no_index_and_large_maps_have_one() {
        let runtime = started();
        assert_eq!(runtime.index_capacity(filled(&runtime, 8)), 0);
        assert!(runtime.index_capacity(filled(&runtime, 9)) > 0);
    }

    #[test]
    fn a_consuming_insert_never_writes_into_a_map_in_static_data() {
        let runtime = started();
        let source = filled(&runtime, 20);
        let header = source.address - MAP_HEADER_SIZE;
        let size = MAP_HEADER_SIZE
            + runtime.platform.load(source.address - INDEX_OFFSET_BACK)
            + runtime.index_capacity(source) * 4;
        let image = runtime.platform.read(header, size as usize);
        let static_address = 0x400;
        runtime.platform.store_bytes(static_address, &image);
        let fixed = View {
            address: static_address + MAP_HEADER_SIZE,
            ..source
        };
        let replaced = insert_with(&runtime, &PAIR, NO_CALLBACKS, fixed, 9, 999, 1);
        assert_ne!(replaced.address, fixed.address);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, fixed, 9), Some(30));
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, replaced, 9), Some(999));
        let in_place = insert_with(&runtime, &PAIR, NO_CALLBACKS, source, 9, 777, 1);
        assert_eq!(in_place.address, source.address);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, source, 9), Some(777));
    }

    #[test]
    fn replacing_a_value_keeps_the_position_and_leaves_the_old_map_alone() {
        let runtime = started();
        let view = filled(&runtime, 20);
        let replaced = insert_with(&runtime, &PAIR, NO_CALLBACKS, view, 9, 999, 0);
        assert_eq!(replaced.len, 20);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, replaced, 9), Some(999));
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, view, 9), Some(30));
        assert_eq!(keys(&runtime, &PAIR, replaced), keys(&runtime, &PAIR, view));
        for key in (0..20).filter(|&key| key != 3) {
            assert_eq!(
                get(&runtime, &PAIR, NO_CALLBACKS, replaced, key * 3),
                Some(key * 10)
            );
        }
    }

    #[test]
    fn two_maps_that_grow_from_one_base_do_not_see_each_others_entries() {
        let runtime = started();
        let base = filled(&runtime, 3);
        let first = insert(&runtime, &PAIR, NO_CALLBACKS, base, 100, 1);
        let second = insert(&runtime, &PAIR, NO_CALLBACKS, base, 200, 2);
        assert_eq!(first.address, base.address);
        assert_ne!(second.address, base.address);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, base, 100), None);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, first, 100), Some(1));
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, first, 200), None);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, second, 200), Some(2));
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, second, 100), None);
    }

    #[test]
    fn a_stale_index_record_never_gives_a_wrong_entry() {
        let runtime = started();
        let base = filled(&runtime, 10);
        let grown = insert(&runtime, &PAIR, NO_CALLBACKS, base, 1000, 5);
        assert_eq!(grown.address, base.address);
        let other = insert(&runtime, &PAIR, NO_CALLBACKS, base, 2000, 6);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, base, 1000), None);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, other, 1000), None);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, other, 2000), Some(6));
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, grown, 1000), Some(5));
    }

    #[test]
    fn removing_a_key_keeps_the_order_of_the_others_and_sends_a_reinserted_key_to_the_end() {
        let runtime = started();
        let view = filled(&runtime, 12);
        let slot = key_slot(&runtime, 9);
        let removed = runtime
            .map_remove(view, &PAIR, NO_CALLBACKS, slot, NO_SITE)
            .expect("removed");
        assert_eq!(removed.len, 11);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, removed, 9), None);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, view, 9), Some(30));
        let expected: Vec<u64> = (0..12).filter(|&key| key != 3).map(|key| key * 3).collect();
        assert_eq!(keys(&runtime, &PAIR, removed), expected);
        for key in &expected {
            assert!(get(&runtime, &PAIR, NO_CALLBACKS, removed, *key).is_some());
        }
        let again = insert(&runtime, &PAIR, NO_CALLBACKS, removed, 9, 1);
        assert_eq!(keys(&runtime, &PAIR, again).last(), Some(&9));
    }

    #[test]
    fn removing_a_missing_key_gives_the_same_map_and_the_last_key_gives_the_empty_map() {
        let runtime = started();
        let view = filled(&runtime, 2);
        let missing = key_slot(&runtime, 77);
        let same = runtime
            .map_remove(view, &PAIR, NO_CALLBACKS, missing, NO_SITE)
            .expect("copy");
        assert_ne!(same.address, view.address);
        assert_eq!(keys(&runtime, &PAIR, same), keys(&runtime, &PAIR, view));
        assert_eq!(
            runtime.map_remove(View::EMPTY, &PAIR, NO_CALLBACKS, missing, NO_SITE),
            Ok(View::EMPTY)
        );
        let single = filled(&runtime, 1);
        let only = key_slot(&runtime, 0);
        assert_eq!(
            runtime.map_remove(single, &PAIR, NO_CALLBACKS, only, NO_SITE),
            Ok(View::EMPTY)
        );
    }

    #[test]
    fn a_set_keeps_the_first_item_when_an_item_is_inserted_twice() {
        let runtime = started();
        let mut view = View::EMPTY;
        for item in [5, 6, 5, 7, 6] {
            view = insert(&runtime, &ITEMS, NO_CALLBACKS, view, item, 0);
        }
        assert_eq!(keys(&runtime, &ITEMS, view), vec![5, 6, 7]);
        let array = runtime.set_to_array(view, &ITEMS, NO_SITE).expect("array");
        assert_eq!(array.len, 3);
        assert_eq!(runtime.platform.load_wide(array.address + 8), 6);
    }

    #[test]
    fn callbacks_decide_equality_and_every_key_may_collide() {
        let runtime = started();
        let kind = CollectionKind {
            key_kind: KeyKind::Callbacks as u32,
            ..PAIR
        };
        let callbacks = Callbacks {
            equal: EQUAL_WORDS,
            hash: HASH_COLLIDING,
        };
        let mut view = View::EMPTY;
        for key in 0..60 {
            view = insert(&runtime, &kind, callbacks, view, key, key + 1);
        }
        for key in 0..60 {
            assert_eq!(get(&runtime, &kind, callbacks, view, key), Some(key + 1));
        }
        assert_eq!(get(&runtime, &kind, callbacks, view, 60), None);
        let spread = Callbacks {
            equal: EQUAL_WORDS,
            hash: HASH_WORD,
        };
        let mut view = View::EMPTY;
        for key in 0..60 {
            view = insert(&runtime, &kind, spread, view, key, key);
        }
        assert_eq!(get(&runtime, &kind, spread, view, 59), Some(59));
    }

    fn text(runtime: &Runtime<TestPlatform>, text: &str) -> u64 {
        let view = runtime
            .storage_allocate(1, text.len() as u32, NO_SITE)
            .expect("storage");
        runtime.platform.store_bytes(view.address, text.as_bytes());
        view.pack() as u64
    }

    #[test]
    fn string_keys_compare_by_content_not_by_address() {
        let runtime = started();
        let mut view = View::EMPTY;
        for (index, name) in ["ada", "grace", "edsger", "alan", "ada"].iter().enumerate() {
            let key = text(&runtime, name);
            view = insert(&runtime, &TEXT_KEYS, NO_CALLBACKS, view, key, index as u64);
        }
        assert_eq!(view.len, 4);
        let probe = text(&runtime, "ada");
        assert_eq!(
            get(&runtime, &TEXT_KEYS, NO_CALLBACKS, view, probe),
            Some(4)
        );
        let missing = text(&runtime, "adb");
        assert_eq!(get(&runtime, &TEXT_KEYS, NO_CALLBACKS, view, missing), None);
    }

    #[test]
    fn entries_are_blocks_of_the_entry_record_in_insertion_order() {
        let runtime = started();
        let view = filled(&runtime, 3);
        let entries = runtime.map_entries(view, &PAIR, NO_SITE).expect("entries");
        assert_eq!(entries.len, 3);
        for entry in 0..3u32 {
            let block = runtime.platform.load(entries.address + entry * 4);
            assert_eq!(runtime.platform.load_wide(block), u64::from(entry) * 3);
            assert_eq!(runtime.platform.load_wide(block + 8), u64::from(entry) * 10);
        }
        assert_eq!(
            runtime.map_entries(View::EMPTY, &PAIR, NO_SITE),
            Ok(View::EMPTY)
        );
    }

    #[test]
    fn inserting_n_entries_allocates_a_number_of_bytes_linear_in_n() {
        let runtime = started();
        let mut allocated: u64 = 0;
        let mut view = View::EMPTY;
        let count = 5_000u64;
        for key in 0..count {
            let before = runtime.stack_top().sp;
            view = insert(&runtime, &PAIR, NO_CALLBACKS, view, key, key);
            allocated += u64::from(runtime.stack_top().sp.saturating_sub(before));
        }
        assert_eq!(view.len, count as u32);
        assert!(
            allocated < count * 16 * 40,
            "{allocated} bytes for {count} entries"
        );
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, view, 4_321), Some(4_321));
    }

    #[test]
    fn inserting_an_item_a_set_already_holds_gives_new_storage() {
        let runtime = started();
        let mut set = View::EMPTY;
        for item in [1, 2, 3] {
            set = insert(&runtime, &ITEMS, NO_CALLBACKS, set, item, 0);
        }
        let again = insert_with(&runtime, &ITEMS, NO_CALLBACKS, set, 2, 0, 0);
        assert_ne!(again.address, set.address);
        assert_eq!(keys(&runtime, &ITEMS, again), vec![1, 2, 3]);
        let kept = insert(&runtime, &ITEMS, NO_CALLBACKS, set, 2, 0);
        assert_eq!(kept, set);
    }

    #[test]
    fn a_map_insert_that_does_not_consume_never_extends_the_storage_of_its_base() {
        let runtime = started();
        let base = filled(&runtime, 3);
        let grown = insert_with(&runtime, &PAIR, NO_CALLBACKS, base, 100, 1, 0);
        assert_ne!(grown.address, base.address);
        runtime.platform.store_wide(grown.address, 77);
        assert_eq!(keys(&runtime, &PAIR, base), vec![0, 3, 6]);
        let consumed = insert(&runtime, &PAIR, NO_CALLBACKS, base, 100, 1);
        assert_eq!(consumed.address, base.address);
    }

    #[test]
    fn a_replacement_that_does_not_consume_leaves_the_value_in_the_base_and_one_that_consumes_overwrites_it()
     {
        let runtime = started();
        let base = filled(&runtime, 3);
        let fresh = insert_with(&runtime, &PAIR, NO_CALLBACKS, base, 3, 500, 0);
        assert_ne!(fresh.address, base.address);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, base, 3), Some(10));
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, fresh, 3), Some(500));
        let consumed = insert(&runtime, &PAIR, NO_CALLBACKS, base, 3, 600);
        assert_eq!(consumed.address, base.address);
        assert_eq!(get(&runtime, &PAIR, NO_CALLBACKS, consumed, 3), Some(600));
    }

    #[test]
    fn removing_a_key_that_is_not_there_gives_new_storage() {
        let runtime = started();
        let base = filled(&runtime, 3);
        let slot = key_slot(&runtime, 99);
        let same = runtime
            .map_remove(base, &PAIR, NO_CALLBACKS, slot, NO_SITE)
            .expect("copy");
        assert_ne!(same.address, base.address);
        assert_eq!(keys(&runtime, &PAIR, same), keys(&runtime, &PAIR, base));
    }
}
