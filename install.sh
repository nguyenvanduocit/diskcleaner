#!/bin/sh
# Build and install "Disk Cleaner.app". Signed with the same identity every time, so Full Disk Access stays granted.
set -e
cd "$(dirname "$0")"
cargo build --release
app="$HOME/Applications/Disk Cleaner.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$HOME/.cargo/bin"
cp Info.plist "$app/Contents/Info.plist"
cp assets/DiskCleaner.icns "$app/Contents/Resources/"
# Opened from Finder, the app records pointer events and frames locally (read them with ./events.py).
/usr/libexec/PlistBuddy -c "Add :LSEnvironment dict" \
    -c "Add :LSEnvironment:GUI_RECORD_INPUT string $HOME/Library/Logs/diskcleaner/input.log" "$app/Contents/Info.plist"
pkill -x diskcleaner || true
cp target/release/diskcleaner "$app/Contents/MacOS/diskcleaner"
cp target/release/diskcleaner "$HOME/.cargo/bin/diskcleaner"
identity=$(security find-identity -v -p codesigning | awk 'NR==1 && $2 ~ /^[0-9A-F]+$/ {print $2}')
if [ -z "$identity" ] || ! codesign --force --sign "$identity" "$app"; then
    echo "Signing ad-hoc: Full Disk Access has to be granted again after each install."
    echo "Run ./install.sh from Terminal and allow the keychain prompt to keep it."
    codesign --force --sign - "$app"
fi
/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$app"
open "$app"
