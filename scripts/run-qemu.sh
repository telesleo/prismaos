#!/usr/bin/env bash
set -euo pipefail

cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."

# Keep the boot volume and writable firmware state isolated per run.
ovmf_code=${OVMF_CODE:-/usr/share/OVMF/OVMF_CODE.fd}
ovmf_vars=${OVMF_VARS:-/usr/share/OVMF/OVMF_VARS.fd}
if [[ ! -r "$ovmf_code" || ! -r "$ovmf_vars" ]]; then
    echo "Set OVMF_CODE and OVMF_VARS to a matching pair of OVMF firmware images." >&2
    exit 1
fi

cargo build --target x86_64-unknown-uefi --target-dir target
vm_dir=$(mktemp -d)
trap 'rm -rf -- "$vm_dir"' EXIT
truncate -s 32M "$vm_dir/esp.img"
mkfs.fat "$vm_dir/esp.img" >/dev/null
mmd -i "$vm_dir/esp.img" ::/EFI ::/EFI/BOOT
mcopy -i "$vm_dir/esp.img" target/x86_64-unknown-uefi/debug/prismaos.efi ::/EFI/BOOT/BOOTX64.EFI
cp "$ovmf_vars" "$vm_dir/vars.fd"

qemu-system-x86_64 \
    -machine q35 -m 128M -nic none \
    -drive "if=pflash,format=raw,readonly=on,file=$ovmf_code" \
    -drive "if=pflash,format=raw,file=$vm_dir/vars.fd" \
    -drive "format=raw,file=$vm_dir/esp.img" \
    -display none -serial mon:stdio
