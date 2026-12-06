//! UEFI entry point and early kernel diagnostics.
#![no_main]
#![no_std]

mod boot;
mod exceptions;
mod memory;

use core::{
    arch::asm,
    ffi::c_void,
    fmt::{self, Write},
    hint::spin_loop,
    panic::PanicInfo,
};

const COM1: u16 = 0x3f8;

#[unsafe(no_mangle)]
extern "efiapi" fn efi_main(image: *mut c_void, system_table: *const boot::SystemTable) -> usize {
    init_serial();
    write_serial(b"\x1b[97;40m\x1b[2J\x1b[HPrismaOS\r\n");
    write_serial(b"\x1b[31m===\x1b[33m===\x1b[32m===\x1b[36m===\x1b[34m===\x1b[35m===\x1b[97m\r\n");
    write_serial(b"PrismaOS: UEFI entry reached\r\n");
    // These arguments are supplied by UEFI, and this is the only handoff call.
    match unsafe { boot::handoff(image, system_table) } {
        Ok(map) => {
            // The kernel will install its own interrupt handlers in a later milestone.
            unsafe { asm!("cli", options(nomem, nostack)) };
            write_serial(b"PrismaOS: UEFI boot services exited\r\n");
            let _ = write!(
                Serial,
                "Memory map: {} descriptors ({} bytes each, version {})\r\n",
                map.bytes.len() / map.descriptor_size,
                map.descriptor_size,
                map.descriptor_version
            );

            let mut frames = memory::FrameAllocator::new(map)
                .expect("unsupported UEFI memory descriptor version");
            let first = frames.allocate().expect("no free physical frame");
            let second = frames.allocate().expect("no second free physical frame");
            assert_ne!(first, second, "physical frame allocated twice");
            let _ = write!(
                Serial,
                "Physical frames allocated: {first:#x}, {second:#x} (4 KiB each)\r\n"
            );

            // This CPU still has maskable interrupts disabled.
            let saved_rip = unsafe { exceptions::breakpoint_round_trip() };
            let _ = write!(
                Serial,
                "CPU breakpoint handled and resumed (RIP {saved_rip:#x})\r\n"
            );
        }
        Err(error) => {
            use boot::HandoffError::*;
            let _ = match error {
                MapTooLarge { required } => write!(Serial, "Memory map needs {required} bytes\r\n"),
                GetMemoryMap(status) => write!(Serial, "GetMemoryMap failed: {status:#x}\r\n"),
                InvalidDescriptorLayout => Serial.write_str("Invalid memory-map layout\r\n"),
                ExitBootServices(status) => {
                    write!(Serial, "ExitBootServices failed: {status:#x}\r\n")
                }
                MapKeyChangedAgain => Serial.write_str("Memory map key changed again\r\n"),
            };
        }
    }
    halt();
}

struct Serial;

impl Write for Serial {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        write_serial(text.as_bytes());
        Ok(())
    }
}

fn init_serial() {
    write_port(COM1 + 1, 0x00); // Disable UART interrupts.
    write_port(COM1 + 3, 0x80); // Expose the baud-rate divisor.
    write_port(COM1, 0x01); // Divisor 1 selects 115200 baud.
    write_port(COM1 + 1, 0x00);
    write_port(COM1 + 3, 0x03); // Eight data bits, no parity, one stop bit.
    write_port(COM1 + 2, 0x07); // Enable and clear the FIFOs.
    write_port(COM1 + 4, 0x03); // Assert DTR and RTS.
}

fn write_serial(bytes: &[u8]) {
    for &byte in bytes {
        while read_port(COM1 + 5) & 0x20 == 0 {
            spin_loop();
        }
        write_port(COM1, byte);
    }
}

fn write_port(port: u16, byte: u8) {
    // OVMF runs this code with I/O privileges, and QEMU maps a UART at COM1.
    unsafe {
        asm!("out dx, al", in("dx") port, in("al") byte, options(nomem, nostack, preserves_flags))
    };
}

fn read_port(port: u16) -> u8 {
    let byte: u8;
    // The caller reads the line status register of the emulated COM1 UART.
    unsafe {
        asm!("in al, dx", in("dx") port, out("al") byte, options(nomem, nostack, preserves_flags))
    };
    byte
}

fn halt() -> ! {
    loop {
        // Firmware enters at a privilege level that permits HLT.
        unsafe { asm!("hlt", options(nomem, nostack, preserves_flags)) };
    }
}

#[panic_handler]
fn panic(info: &PanicInfo<'_>) -> ! {
    let _ = write!(Serial, "PrismaOS panic: {info}\r\n");
    halt()
}
