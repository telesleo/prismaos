//! Early allocation of physical frames from the firmware memory map.
use core::{ops::Range, slice::ChunksExact};

use crate::boot::MemoryMap;

const PAGE_SIZE: u64 = 4096;
const CONVENTIONAL_MEMORY: u32 = 7; // UEFI EfiConventionalMemory.
const DESCRIPTOR_VERSION: u32 = 1;

pub(crate) struct FrameAllocator {
    descriptors: ChunksExact<'static, u8>,
    available: Range<u64>,
}

impl FrameAllocator {
    pub(crate) fn new(map: MemoryMap) -> Option<Self> {
        if map.descriptor_version != DESCRIPTOR_VERSION {
            return None;
        }
        Some(Self {
            descriptors: map.bytes.chunks_exact(map.descriptor_size),
            available: 0..0,
        })
    }

    /// Reserve one 4 KiB frame and return its physical start address.
    pub(crate) fn allocate(&mut self) -> Option<u64> {
        if self.available.is_empty() {
            self.available = self.descriptors.find_map(conventional_range)?;
        }

        let address = self.available.start;
        self.available.start += PAGE_SIZE;
        Some(address)
    }
}

fn conventional_range(descriptor: &[u8]) -> Option<Range<u64>> {
    // UEFI descriptor version 1. The map gives us the stride between records,
    // which can be larger than the fields defined by this version.
    let kind = u32::from_le_bytes(descriptor[0..4].try_into().ok()?);
    if kind != CONVENTIONAL_MEMORY {
        return None;
    }
    let start = u64::from_le_bytes(descriptor[8..16].try_into().ok()?);
    let pages = u64::from_le_bytes(descriptor[24..32].try_into().ok()?);
    let end = start.checked_add(pages.checked_mul(PAGE_SIZE)?)?;

    // Keep physical address zero out of the allocator.
    let start = start.max(PAGE_SIZE);
    (start.is_multiple_of(PAGE_SIZE) && start < end).then_some(start..end)
}
