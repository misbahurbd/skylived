#!/bin/bash
# Rebuilds the shared textures and the hand-made first wallpaper from art/.
set -e; cd "$(dirname "$0")"; A=${ART:-art}; P=packer/target/release/packer; [ -x $P ] || (cd packer && cargo build --release); mkdir -p assets/Wallpapers
$P assets/shared.sky $A/shared.json $A/noise.bin:noise $A/moon.png:srgb
$P assets/Wallpapers/ancient-lake.sky $A/ancient-lake.json $A/p_alb.png:srgb $A/p_map.png:map $A/p_rel.png:data $A/ancient-lake.jpg:thumb
