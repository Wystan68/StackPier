#!/bin/sh
set -eu
cd "$(dirname "$0")"
if [ -x .tools/cargo/bin/cargo ]; then
    export CARGO_HOME="$PWD/.tools/cargo" RUSTUP_HOME="$PWD/.tools/rustup"
    export PATH="$CARGO_HOME/bin:$PATH"
fi
cargo build --release --locked "$@"
app="dist/栈桥-StackPier.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/Licenses"
cp target/release/stackpier "$app/Contents/MacOS/stackpier.new"
mv -f "$app/Contents/MacOS/stackpier.new" "$app/Contents/MacOS/stackpier"
cp packaging/Info.plist "$app/Contents/"
cp packaging/StackPier.icns "$app/Contents/Resources/"
cp ui/vendor/*-LICENSE "$app/Contents/Resources/Licenses/"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
python3 packaging/archive.py "$app" "dist/栈桥-StackPier-macOS-$(uname -m).zip"
printf 'Built %s/%s\n' "$PWD" "$app"
