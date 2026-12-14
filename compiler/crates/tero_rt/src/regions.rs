//! The `run()` regions that are still open, one bit for each epoch.
//!
//! An address holds the epoch of the region that started its machine. The epoch of a region
//! is never used again, so an address of a machine whose region ended is told apart from any
//! machine that later takes the same memory ([machines.capability.other_region]).

use crate::scheduler::Slots;
use crate::{Platform, Runtime, Stop};
use core::cell::Cell;

pub(crate) struct Regions {
    words: Slots<4>,
    /// The number of the first epoch word that the table holds.
    base: Cell<u32>,
    /// The words in use, counted from `base`.
    len: Cell<u32>,
    open: Cell<u32>,
}

impl Regions {
    pub const fn new() -> Self {
        Self {
            words: Slots::new(),
            base: Cell::new(0),
            len: Cell::new(0),
            open: Cell::new(0),
        }
    }

    pub fn reset(&self) {
        self.words.reset();
        self.base.set(0);
        self.len.set(0);
        self.open.set(0);
    }
}

impl<P: Platform> Runtime<P> {
    pub(crate) fn region_opened(&self, epoch: u32, site: i32) -> Result<(), Stop> {
        let regions = &self.regions;
        if regions.open.get() == 0 {
            regions.base.set(epoch / 32);
            regions.len.set(0);
        }
        let index = epoch / 32 - regions.base.get();
        regions.words.reserve(self, index, site)?;
        for word in regions.len.get()..=index {
            self.platform.store(regions.words.at(word), 0);
        }
        regions.len.set(regions.len.get().max(index + 1));
        let at = regions.words.at(index);
        self.platform
            .store(at, self.platform.load(at) | 1 << (epoch % 32));
        regions.open.set(regions.open.get() + 1);
        Ok(())
    }

    pub(crate) fn region_closed(&self, epoch: u32) {
        if !self.region_is_open(epoch) {
            return;
        }
        let regions = &self.regions;
        let at = regions.words.at(epoch / 32 - regions.base.get());
        self.platform
            .store(at, self.platform.load(at) & !(1 << (epoch % 32)));
        regions.open.set(regions.open.get() - 1);
    }

    pub(crate) fn region_is_open(&self, epoch: u32) -> bool {
        let regions = &self.regions;
        let word = epoch / 32;
        let Some(index) = word.checked_sub(regions.base.get()) else {
            return false;
        };
        index < regions.len.get()
            && self.platform.load(regions.words.at(index)) & (1 << (epoch % 32)) != 0
    }
}
