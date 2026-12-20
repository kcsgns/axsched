#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../arceos-lab"
export RUSTUP_TOOLCHAIN=nightly-2025-05-20
export AX_TARGET=riscv64gc-unknown-none-elf AX_ARCH=riscv64 AX_PLATFORM=riscv64-qemu-virt
export AX_MODE=release AX_LOG=info AX_CONFIG_PATH="$PWD/.axconfig.toml"
out="$PWD/target/$AX_TARGET/release"
export RUSTFLAGS="-A unsafe_op_in_unsafe_fn -C link-arg=-T$out/linker_$AX_PLATFORM.lds -C link-arg=-no-pie -C link-arg=-znostart-stop-gc"
cargo fetch --locked
plat=("${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/axplat-riscv64-qemu-virt-0.4.1/axconfig.toml)
cat configs/defconfig.toml "${plat[0]}" > "$AX_CONFIG_PATH"
objcopy="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | awk '/^host:/ {print $2}')/bin/llvm-objcopy"
for policy in fifo rr dynamic; do
    cargo build --locked -p schedlab --release --target "$AX_TARGET" --features "$policy"
    "$objcopy" "$out/schedlab" --strip-all -O binary "target/$policy.bin"
done
