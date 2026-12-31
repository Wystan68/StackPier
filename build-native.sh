#!/bin/sh
# Separate output name and bundle identifier; leave the WebView build in place.
set -eu
cd "$(dirname "$0")"
if [ -x .tools/cargo/bin/cargo ]; then
    export CARGO_HOME="$PWD/.tools/cargo" RUSTUP_HOME="$PWD/.tools/rustup"
    export PATH="$CARGO_HOME/bin:$PATH"
fi
mkdir -p dist
if [ "${1:-}" = "--windows" ]; then
    shift
    export PATH="${LLVM_MINGW:-$PWD/.tools/llvm-mingw}/bin:$PATH"
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-clang
    work="$PWD/target/native-win"
    mkdir -p "$work"
    (cd packaging && x86_64-w64-mingw32-windres --codepage=65001 -i StackPier.rc -O coff -o "$work/icon.o")
    lib=$(x86_64-w64-mingw32-clang -print-resource-dir)
    ln -sf "$lib/lib/windows/libclang_rt.builtins-x86_64.a" "$work/libgcc.a"
    ln -sf "$(x86_64-w64-mingw32-clang -print-file-name=libunwind.a)" "$work/libgcc_eh.a"
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-Lnative=$work -Clink-arg=$work/icon.o"
    cargo build --release --locked --no-default-features --features native --target x86_64-pc-windows-gnu "$@"
    cp target/x86_64-pc-windows-gnu/release/stackpier.exe dist/StackPier-Native-Windows-x64.exe
    file dist/StackPier-Native-Windows-x64.exe
    exit
fi
cargo build --release --locked --no-default-features --features native "$@"
app="dist/StackPier Native.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp target/release/stackpier "$app/Contents/MacOS/stackpier.new"
mv -f "$app/Contents/MacOS/stackpier.new" "$app/Contents/MacOS/stackpier"
cp packaging/StackPier.icns "$app/Contents/Resources/"
cp packaging/Info.plist "$app/Contents/"
for key in CFBundleDisplayName CFBundleName; do
    plutil -replace "$key" -string "StackPier Native" "$app/Contents/Info.plist"
done
plutil -replace CFBundleIdentifier -string local.stackpier.native "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
python3 packaging/macos_pkg.py "$app"
