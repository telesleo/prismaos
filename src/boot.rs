//! The x86-64 UEFI table prefixes needed for the firmware handoff.
use core::ffi::c_void;

const MAP_CAPACITY: usize = 64 * 1024;
const MIN_DESCRIPTOR_SIZE: usize = 40; // UEFI memory descriptor prefix.
const EFI_ERROR: usize = 1 << (usize::BITS - 1);
const INVALID_PARAMETER: usize = EFI_ERROR | 2;
const BUFFER_TOO_SMALL: usize = EFI_ERROR | 5;

#[repr(C)]
struct TableHeader {
    signature: u64,
    revision: u32,
    header_size: u32,
    crc32: u32,
    reserved: u32,
}

#[repr(C)]
pub(crate) struct SystemTable {
    header: TableHeader,
    firmware_vendor: *const u16,
    firmware_revision: u32,
    console_fields: [usize; 6],
    runtime_services: *const c_void,
    boot_services: *const BootServices,
}

#[repr(C)]
struct BootServices {
    header: TableHeader,
    raise_tpl: usize,
    restore_tpl: usize,
    allocate_pages: usize,
    free_pages: usize,
    get_memory_map: unsafe extern "efiapi" fn(
        size: *mut usize,
        buffer: *mut u8,
        key: *mut usize,
        descriptor_size: *mut usize,
        descriptor_version: *mut u32,
    ) -> usize,
    // UEFI 2.11, section 7.1: AllocatePool through UnloadImage.
    intervening_services: [usize; 21],
    exit_boot_services: unsafe extern "efiapi" fn(image: *mut c_void, key: usize) -> usize,
}

#[repr(align(8))]
struct MapBuffer {
    bytes: [u8; MAP_CAPACITY],
}

// Keep the map in the loaded image and avoid a large firmware-stack allocation.
static mut MEMORY_MAP: MapBuffer = MapBuffer {
    bytes: [0; MAP_CAPACITY],
};

pub(crate) enum HandoffError {
    MapTooLarge { required: usize },
    GetMemoryMap(usize),
    InvalidDescriptorLayout,
    ExitBootServices(usize),
    MapKeyChangedAgain,
}

pub(crate) struct MemoryMap {
    pub bytes: &'static [u8],
    pub descriptor_size: usize,
    pub descriptor_version: u32,
}

/// The arguments must come from the current UEFI entry point. Call only once,
/// on the boot CPU, while boot services are active.
pub(crate) unsafe fn handoff(
    image: *mut c_void,
    system_table: *const SystemTable,
) -> Result<MemoryMap, HandoffError> {
    // Copy both function pointers before the firmware invalidates its table.
    let (get_memory_map, exit_boot_services) = unsafe {
        let table = (*system_table).boot_services;
        ((*table).get_memory_map, (*table).exit_boot_services)
    };
    let buffer = unsafe { &raw mut MEMORY_MAP.bytes }.cast::<u8>();

    // A firmware callback can invalidate the first key during ExitBootServices.
    // Fetch a fresh map and retry once, with no other firmware calls in between.
    for _ in 0..2 {
        let mut size = MAP_CAPACITY;
        let mut key = 0;
        let mut descriptor_size = 0;
        let mut descriptor_version = 0;
        let status = unsafe {
            get_memory_map(
                &mut size,
                buffer,
                &mut key,
                &mut descriptor_size,
                &mut descriptor_version,
            )
        };
        match status {
            0 => {}
            BUFFER_TOO_SMALL => return Err(HandoffError::MapTooLarge { required: size }),
            error => return Err(HandoffError::GetMemoryMap(error)),
        }
        if size == 0
            || size > MAP_CAPACITY
            || descriptor_size < MIN_DESCRIPTOR_SIZE
            || !size.is_multiple_of(descriptor_size)
        {
            return Err(HandoffError::InvalidDescriptorLayout);
        }

        match unsafe { exit_boot_services(image, key) } {
            0 => {
                return Ok(MemoryMap {
                    // Firmware initialized this range, and handoff is single-use.
                    bytes: unsafe { core::slice::from_raw_parts(buffer, size) },
                    descriptor_size,
                    descriptor_version,
                });
            }
            INVALID_PARAMETER => {}
            error => return Err(HandoffError::ExitBootServices(error)),
        }
    }
    Err(HandoffError::MapKeyChangedAgain)
}
