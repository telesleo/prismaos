//! A controlled x86-64 breakpoint round trip through an interrupt gate.
use core::{
    arch::{asm, naked_asm},
    mem::size_of,
};

const BREAKPOINT_VECTOR: usize = 3;

#[repr(C)]
#[derive(Clone, Copy)]
struct Gate {
    offset_low: u16,
    selector: u16,
    ist: u8,
    attributes: u8,
    offset_middle: u16,
    offset_high: u32,
    reserved: u32,
}

impl Gate {
    const MISSING: Self = Self {
        offset_low: 0,
        selector: 0,
        ist: 0,
        attributes: 0,
        offset_middle: 0,
        offset_high: 0,
        reserved: 0,
    };

    fn interrupt(selector: u16, address: u64) -> Self {
        Self {
            offset_low: address as u16,
            selector,
            ist: 0,           // Use the current stack.
            attributes: 0x8e, // Present, ring 0, 64-bit interrupt gate.
            offset_middle: (address >> 16) as u16,
            offset_high: (address >> 32) as u32,
            reserved: 0,
        }
    }
}

#[repr(C, packed)]
struct IdtRegister {
    limit: u16,
    base: u64,
}

/// Run after firmware handoff on the boot CPU with maskable interrupts disabled.
/// The temporary IDT handles only the deliberate breakpoint.
pub(crate) unsafe fn breakpoint_round_trip() -> u64 {
    let code_selector: u16;
    unsafe {
        asm!("mov {0:x}, cs", out(reg) code_selector, options(nomem, nostack, preserves_flags));
    }

    let mut gates = [Gate::MISSING; 32];
    gates[BREAKPOINT_VECTOR] =
        Gate::interrupt(code_selector, breakpoint_handler as *const () as u64);
    let temporary = IdtRegister {
        limit: (size_of::<[Gate; 32]>() - 1) as u16,
        base: gates.as_ptr() as u64,
    };
    let mut previous = IdtRegister { limit: 0, base: 0 };

    let saved_rip: u64;
    // Keep the temporary table installed only during the breakpoint. The
    // handler returns with IRETQ and uses RAX to pass the saved RIP back.
    unsafe {
        asm!(
            "// Gate table at {gates}",
            "sidt [{previous}]",
            "lidt [{temporary}]",
            "int3",
            "lidt [{previous}]",
            gates = in(reg) gates.as_ptr(),
            previous = in(reg) &raw mut previous,
            temporary = in(reg) &raw const temporary,
            out("rax") saved_rip,
        );
    }
    saved_rip
}

#[unsafe(naked)]
unsafe extern "efiapi" fn breakpoint_handler() {
    // INT3 pushes no error code, so the saved RIP is at the top of the stack.
    naked_asm!("mov rax, [rsp]", "iretq");
}
