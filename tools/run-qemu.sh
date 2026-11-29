#!/bin/sh
# HYWOS 1.2.9 QEMU 运行脚本（UEFI / OVMF）
set -e
cd "$(dirname "$0")/.."

EFI=target/x86_64-unknown-uefi/release/hywos.efi
IMG=build/hywos-esp.img
VARS=build/ovmf_vars.fd

QEMU_BIN=${QEMU_BIN:-qemu-system-x86_64}
OVMF_CODE=${OVMF_CODE:-}
OVMF_VARS=${OVMF_VARS:-}

if [ ! -f "$EFI" ]; then
  echo "缺少 $EFI，请先运行：" >&2
  echo "  cargo build --release --target x86_64-unknown-uefi" >&2
  exit 1
fi

if [ -z "$OVMF_CODE" ]; then
  for p in \
    /usr/share/OVMF/OVMF_CODE_4M.fd \
    /usr/share/OVMF/OVMF_CODE.fd \
    /usr/share/edk2/x86_64/OVMF_CODE.fd \
    /usr/share/edk2/ovmf/OVMF_CODE.fd \
    /usr/share/qemu/edk2-x86_64-code.fd; do
    if [ -f "$p" ]; then OVMF_CODE=$p; break; fi
  done
fi

if [ -z "$OVMF_CODE" ] || [ ! -f "$OVMF_CODE" ]; then
  echo "未找到 OVMF_CODE，请设置 OVMF_CODE=/path/to/OVMF_CODE_4M.fd" >&2
  exit 1
fi

if [ -z "$OVMF_VARS" ] || [ ! -f "$OVMF_VARS" ]; then
  for p in \
    /usr/share/OVMF/OVMF_VARS_4M.fd \
    /usr/share/OVMF/OVMF_VARS.fd \
    /usr/share/edk2/x86_64/OVMF_VARS.fd \
    /usr/share/edk2/ovmf/OVMF_VARS.fd; do
    if [ -f "$p" ]; then OVMF_VARS=$p; break; fi
  done
fi

if [ -z "$OVMF_VARS" ] || [ ! -f "$OVMF_VARS" ]; then
  echo "未找到 OVMF_VARS，请设置 OVMF_VARS=/path/to/OVMF_VARS_4M.fd" >&2
  exit 1
fi

command -v mkfs.fat >/dev/null 2>&1 || { echo "缺少 mkfs.fat（dosfstools）" >&2; exit 1; }
command -v mmd >/dev/null 2>&1 || { echo "缺少 mmd（mtools）" >&2; exit 1; }
command -v mcopy >/dev/null 2>&1 || { echo "缺少 mcopy（mtools）" >&2; exit 1; }
command -v "$QEMU_BIN" >/dev/null 2>&1 || { echo "缺少 $QEMU_BIN" >&2; exit 1; }

mkdir -p build
rm -f "$IMG"
dd if=/dev/zero of="$IMG" bs=1M count=64 status=none
mkfs.fat -F 32 "$IMG" >/dev/null
mmd -i "$IMG" ::/EFI
mmd -i "$IMG" ::/EFI/BOOT
mcopy -i "$IMG" "$EFI" ::/EFI/BOOT/BOOTX64.EFI
mmd -i "$IMG" ::/HYWOS
mcopy -i "$IMG" tools/welcome.txt ::/HYWOS/WELCOME.TXT

if [ ! -f "$VARS" ]; then
  cp "$OVMF_VARS" "$VARS"
fi

echo "启动 HYWOS 1.2.9（$QEMU_BIN）：$IMG"
exec "$QEMU_BIN" \
  -M q35 -m 512 -smp 2 -vga std \
  -netdev user,id=n0 -device e1000,netdev=n0 \
  -drive if=pflash,format=raw,readonly=on,file="$OVMF_CODE" \
  -drive if=pflash,format=raw,file="$VARS" \
  -drive file="$IMG",format=raw \
  -boot menu=on ${QEMU_EXTRA:-}