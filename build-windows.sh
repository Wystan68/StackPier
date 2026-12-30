#!/bin/sh
# Cross-compile the x64 Windows distribution on macOS using LLVM-MinGW (UCRT).
set -eu
cd "$(dirname "$0")"
if [ -x .tools/cargo/bin/cargo ]; then
    export CARGO_HOME="$PWD/.tools/cargo" RUSTUP_HOME="$PWD/.tools/rustup"
    export PATH="$CARGO_HOME/bin:$PATH"
fi
toolchain=${LLVM_MINGW:-"$PWD/.tools/llvm-mingw"}
toolchain=$(cd "$toolchain" && pwd)
export PATH="$toolchain/bin:$PATH"
export CC_x86_64_pc_windows_gnu=x86_64-w64-mingw32-clang
export AR_x86_64_pc_windows_gnu=x86_64-w64-mingw32-ar
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
target=x86_64-pc-windows-gnu
work="$PWD/target/windows-resources"
mkdir -p "$work"
# rustc's GNU target requests GCC library names. LLVM-MinGW ships compiler-rt and libunwind.
builtins=$("$CC_x86_64_pc_windows_gnu" -print-libgcc-file-name)
test -f "$builtins"
ln -sf "$builtins" "$work/libgcc.a"
ln -sf "$toolchain/x86_64-w64-mingw32/lib/libunwind.a" "$work/libgcc_eh.a"
(cd packaging && x86_64-w64-mingw32-windres --codepage=65001 -i StackPier.rc -O coff -o "$work/StackPier.o")
# Include the resource digest in the link flags so icon and version changes trigger a relink.
digest=$(shasum -a 256 "$work/StackPier.o" | cut -d' ' -f1)
cp "$work/StackPier.o" "$work/$digest.o"
cargo rustc --release --locked --target "$target" "$@" -- -L "native=$work" -C "link-arg=$work/$digest.o"
out=dist/栈桥-StackPier-Windows-x64
mkdir -p "$out/Licenses"
cp "target/$target/release/stackpier.exe" "$out/栈桥-StackPier.exe"
loader=$(find "target/$target/release/build" -path '*/webview2-com-sys*/out/x64/WebView2Loader.dll' -o -path '*/webview2-com-sys*/**/out/x64/WebView2Loader.dll' | head -1)
test -s "$loader"
cp "$loader" "$out/WebView2Loader.dll"
cp ui/vendor/*-LICENSE "$out/Licenses/"
cp packaging/Windows.txt "$out/README.txt"
python3 packaging/archive.py "$out" "$out.zip"
file "$out/栈桥-StackPier.exe" "$out/WebView2Loader.dll"

# NSIS 3 (Homebrew: makensis) also produces a per-user Windows installer.
if command -v makensis >/dev/null 2>&1; then
    version=$(awk -F '"' '/^version = / {print $2; exit}' Cargo.toml)
    makensis -V2 -WX "-DVERSION=$version" packaging/StackPier.nsi
    file dist/StackPier-Windows-x64-Setup.exe
else
    echo 'ZIP only. Install makensis (NSIS 3) to also build the Windows installer.' >&2
fi
