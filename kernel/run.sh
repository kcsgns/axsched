#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../arceos-lab"
for policy in fifo rr dynamic; do
    image="target/$policy.bin"
    if command -v qemu-system-riscv64 >/dev/null; then
        qemu-system-riscv64 -machine virt -bios default -smp 1 -m 128M -nographic -no-reboot -kernel "$image" </dev/null
    else
        ../ucore-env exec sh -ec '
            kernel=$(mktemp)
            trap "rm -f $kernel" EXIT
            cat > "$kernel"
            timeout 15 qemu-system-riscv64 -machine virt -bios default -smp 1 -m 128M -nographic -no-reboot -kernel "$kernel" </dev/null
        ' < "$image"
    fi | tr -d '\000\r' | sed -E $'s/\033\\[[0-9;]*m//g' | tee "target/$policy.log"
    grep -q 'LAB PASS' "target/$policy.log"
done
python3 ../axsched/kernel/check.py target
