#!/bin/bash
# Builds Skylived.app on your Mac. Needs Rust and Apple's command line tools.
set -e
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=14.0
cargo build --release --bin skylived
A=Skylived.app; mkdir -p $A/Contents/MacOS $A/Contents/Resources
cp target/release/skylived $A/Contents/MacOS/
cp bundle/Info.plist $A/Contents/
cp bundle/AppIcon.icns assets/shared.sky $A/Contents/Resources/; rm -rf $A/Contents/Resources/Wallpapers; cp -R assets/Wallpapers $A/Contents/Resources/
codesign --force --sign - $A
echo "Built $PWD/$A"
[ "$1" = "run" ] && { pkill -x skylived || true; open $A; } || true
