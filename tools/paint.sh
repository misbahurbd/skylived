#!/bin/bash
# Paints the Linux wallpaper Pine Lake and packs it.   tools/paint.sh [width] [out.sky] [seed]
# Needs only Rust. Smaller widths (multiples of 8) are quick, for trying things.
set -e; cd "$(dirname "$0")/.."; W=${1:-3360}; OUT=${2:-assets/linux/pine-lake.sky}; D=$(mktemp -d); trap 'rm -rf "$D"' EXIT
export PATH=$HOME/.cargo/bin:$PATH; (cd packer && nice -n 15 cargo build --release --jobs "${JOBS:-2}" 2>&1 | grep -E '^(error|warning)' -A9 || true); B=packer/target/release
mkdir -p "$(dirname "$OUT")"; nice -n 15 $B/paint "$D" "$W" ${3:-7}; [ -f art/pine-lake.jpg ] || cp art/ancient-lake.jpg art/pine-lake.jpg
nice -n 15 $B/packer "$OUT" art/pine-lake.json "$D/alb.png:srgb" "$D/map.png:map" "$D/rel.png:map" art/pine-lake.jpg:thumb
[ -z "$KEEP" ] || cp "$D"/*.png "$KEEP/"
