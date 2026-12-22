#!/usr/bin/env bash
# ── BalonixOS VM-Smoke-Test ──────────────────────────────────────────────
# Bootet das BalonixOS-ISO in QEMU (UEFI + emuliertes TPM2) mit einer
# qcow2-Platte zum Installieren. Zweck: Installer und Grundsystem testen,
# ohne die echte Hardware anzufassen.
#
# Nutzung:
#   ./scripts/dev/vm-test.sh /pfad/zu/balonixos.iso
#   ./scripts/dev/vm-test.sh --fresh /pfad/zu/balonixos.iso   # neue Platte
#
# Umgebungsvariablen:
#   VM_DIR   (default: ~/vm-test/balonixos)
#   VM_RAM   (default: 8192 MB)
#   VM_CPUS  (default: 4)
#
# Voraussetzung: qemu, swtpm im PATH (z. B. via
#   nix shell nixpkgs#qemu_full nixpkgs#swtpm -c ./scripts/dev/vm-test.sh <iso>)
# ────────────────────────────────────────────────────────────────────────
set -euo pipefail

VM_DIR="${VM_DIR:-$HOME/vm-test/balonixos}"
DISK="$VM_DIR/disk.qcow2"
SWTPM_STATE="$VM_DIR/swtpm"
VARS="$VM_DIR/OVMF_VARS.fd"
RAM="${VM_RAM:-8192}"
CPUS="${VM_CPUS:-4}"
VM_DISPLAY="${VM_DISPLAY:-gtk}"   # "none" für Headless-/CI-Tests

FRESH=0
if [ "${1:-}" = "--fresh" ]; then FRESH=1; shift; fi
ISO="${1:?Nutzung: $0 [--fresh] /pfad/zu/balonixos.iso}"
[ -f "$ISO" ] || { echo "ISO nicht gefunden: $ISO" >&2; exit 1; }

for t in qemu-system-x86_64 qemu-img swtpm; do
  command -v "$t" >/dev/null 2>&1 || {
    echo "Fehlt: $t  →  nix shell nixpkgs#qemu_full nixpkgs#swtpm -c $0 $ISO" >&2
    exit 1
  }
done

mkdir -p "$VM_DIR" "$SWTPM_STATE"

if [ "$FRESH" = 1 ] || [ ! -f "$DISK" ]; then
  rm -f "$DISK"
  qemu-img create -f qcow2 "$DISK" 60G >/dev/null
  echo "Neue VM-Platte: $DISK (60G, wächst bei Bedarf)"
fi

# UEFI-Firmware (OVMF) aus dem QEMU-Datenverzeichnis
QEMU_BIN=$(command -v qemu-system-x86_64)
QEMU_DATA="$(dirname "$(readlink -f "$QEMU_BIN")")/../share/qemu"
CODE_FD="$QEMU_DATA/edk2-x86_64-code.fd"
VARS_TEMPLATE="$QEMU_DATA/edk2-i386-vars.fd"
[ -f "$CODE_FD" ] || { echo "OVMF-Firmware nicht gefunden unter $QEMU_DATA" >&2; exit 1; }
[ -f "$VARS" ] || cp "$VARS_TEMPLATE" "$VARS"

# TPM2-Emulator (swtpm) starten – nötig für LUKS+TPM2-Enrollment-Tests
rm -f "$SWTPM_STATE/sock" "$SWTPM_STATE/ctrl" "$SWTPM_STATE/pid"
swtpm socket --tpm2 --tpmstate dir="$SWTPM_STATE" \
  --ctrl type=unixio,path="$SWTPM_STATE/ctrl" \
  --server type=unixio,path="$SWTPM_STATE/sock" \
  --log level=1 --daemon --pid file="$SWTPM_STATE/pid"
cleanup() { [ -f "$SWTPM_STATE/pid" ] && kill "$(cat "$SWTPM_STATE/pid")" 2>/dev/null || true; }
trap cleanup EXIT

echo "Starte BalonixOS-VM: RAM=${RAM}MB, CPUs=$CPUS"
echo "  ISO:  $ISO"
echo "  Disk: $DISK"
echo "  TPM2: swtpm ($SWTPM_STATE)"
echo ""
echo "Nach der Installation rebootet die VM automatisch von der Platte"
echo "(CD ist als Fallback konfiguriert). Fenster schließen = VM aus."

qemu-system-x86_64 \
  -machine q35,accel=kvm \
  -cpu host -smp "$CPUS" -m "$RAM" \
  -name BalonixOS-VM \
  -drive if=pflash,format=raw,readonly=on,file="$CODE_FD" \
  -drive if=pflash,format=raw,file="$VARS" \
  -chardev socket,id=chrtpm,path="$SWTPM_STATE/sock" \
  -tpmdev emulator,id=tpm0,chardev=chrtpm \
  -device tpm-crb,tpmdev=tpm0 \
  -boot order=dc,menu=on \
  -drive file="$DISK",if=virtio,format=qcow2 \
  -drive file="$ISO",media=cdrom,readonly=on \
  -device virtio-vga \
  -device qemu-xhci -device usb-tablet \
  -device virtio-net-pci,netdev=n0 \
  -netdev user,id=n0 \
  -display "$VM_DISPLAY"
