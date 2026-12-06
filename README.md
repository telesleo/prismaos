# PrismaOS

PrismaOS is a Unix-inspired operating system written in Rust, with small amounts of inline assembly where we need CPU instructions such as port I/O. Its visual identity is a black background, white text and details, and spectral accents inspired by white light splitting through a prism. The first serial banner uses that palette. A future framebuffer splash can render the prism itself.

## Boot it in QEMU

Start with an emulated x86-64 PC and OVMF, its UEFI firmware. On Linux, install QEMU for x86-64, OVMF, dosfstools and mtools. On Fedora, these are available as `qemu-system-x86`, `edk2-ovmf`, `dosfstools` and `mtools`.

From the repository root, run:

```sh
rustup target add x86_64-unknown-uefi
bash scripts/run-qemu.sh
```

Cargo defaults to the UEFI target in this repository, so you can run `cargo check` directly after installing that target.

The runner builds the Rust binary, places it at `EFI/BOOT/BOOTX64.EFI` on a temporary FAT disk image, and starts QEMU with a private copy of the firmware variables. If your firmware files live elsewhere, set `OVMF_CODE` and `OVMF_VARS` to paths for a matching non-Secure-Boot pair.

Below the colored banner, look for `PrismaOS: UEFI entry reached`, then `PrismaOS: UEFI boot services exited` and summaries of the memory map and the first two physical frame allocations. The guest also triggers a CPU breakpoint and prints `CPU breakpoint handled and resumed` before idling. Press **Ctrl+A**, release both keys, then press **X** to quit QEMU.

QEMU supplies the guest's virtual CPU, RAM, disk and serial port. OVMF finds the boot executable on the disk and calls its Rust entry point. The guest writes bytes directly to the emulated COM1 UART, and QEMU forwards them to your terminal. The runner gives the guest only temporary disk images and disables networking. PrismaOS starts under UEFI boot services, retrieves the firmware memory map, and calls `ExitBootServices`. The second marker confirms that the guest can still write to the UART after taking control from firmware. The memory map describes the guest’s physical address ranges. The early frame allocator reserves 4 KiB blocks from ranges that UEFI marks as conventional (available) memory. It returns physical addresses and keeps an allocation cursor. Frame reuse and virtual mappings are later steps. The breakpoint check briefly installs an interrupt descriptor table (IDT), a table the CPU uses to find exception handlers. The handler returns to the instruction after the breakpoint, and PrismaOS restores the prior table. The current boot code reserves 64 KiB for that map and reports the required size if firmware supplies a larger one.

## Roadmap

| Milestone | What we learn and build | How we know it works |
| --- | --- | --- |
| 0. Boot and observe | Cross-compile Rust with `no_std`, load it with UEFI, and use the UART for serial logs. | QEMU prints the PrismaOS banner and entry marker. |
| 1. Take control | Read the UEFI memory map and exit boot services. Keep the serial logger working across the handoff and add a panic diagnostic. | QEMU prints a second marker from code running after a successful handoff. |
| 2. Own memory and handle faults | Allocate physical page frames, manage virtual mappings, and install CPU exception handlers. | Allocate and reuse a frame, then deliberately trigger a page fault and report its address. |
| 3. Run and schedule code | Handle a timer interrupt, switch between tasks, then run an isolated user program. Add `write` and `exit` system calls. | Two tasks get CPU time and a user program prints and exits through the kernel. |
| 4. Compose Unix-style tools | Add file descriptors, an in-memory filesystem, pipes, and process launch and wait. Run a small shell in user space. | The shell can redirect output to a file and connect two programs with a pipe. |
| 5. Keep files across boots | Add a virtio block driver and a disk-backed filesystem. | Create a file in the VM and read it back after rebooting with the same test disk. |

The first Unix-style target is a shell that composes small programs through standard input, standard output, and pipes. Use file descriptors for uniform access to files, serial devices, and pipes where the semantics fit. Start with a small syscall interface and follow POSIX conventions where they help the shell and tools work together.

Keep hardware-dependent code behind small Rust interfaces. Use host-side tests for pure logic such as allocators and path parsing, and use QEMU for firmware handoff, CPU faults, interrupts and boot integration. As the kernel grows, give each VM test a serial success marker and a timeout so a hung guest fails visibly.
