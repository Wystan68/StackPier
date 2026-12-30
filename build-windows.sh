#!/bin/sh
# Cross-build with cargo-xwin (MSVC), LLVM-MinGW windres and NSIS 3.
# For a native Windows build use build-windows.ps1.
set -eu
cd "$(dirname "$0")"
if [ -x .tools/cargo/bin/cargo ]; then
    export CARGO_HOME="$PWD/.tools/cargo" RUSTUP_HOME="$PWD/.tools/rustup"
    export PATH="$CARGO_HOME/bin:$PATH"
fi
export PATH="${LLVM_MINGW:-$PWD/.tools/llvm-mingw}/bin:$PATH"
target=x86_64-pc-windows-msvc
work="$PWD/target/windows-resources"
mkdir -p "$work" dist
(cd packaging && x86_64-w64-mingw32-windres --codepage=65001 -i StackPier.rc -O res -o "$work/StackPier.res")
digest=$(shasum -a 256 "$work/StackPier.res" | cut -d' ' -f1)
cp "$work/StackPier.res" "$work/$digest.res"
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-C target-feature=+crt-static -C link-arg=$work/$digest.res"
cargo xwin build --release --locked --target "$target" "$@"
cp "target/$target/release/stackpier.exe" dist/StackPier-Windows-x64.exe
version=$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)
makensis -V2 -WX "-DVERSION=$version" packaging/StackPier.nsi
file dist/StackPier-Windows-x64*.exe
