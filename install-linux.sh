#!/bin/bash
# Builds Skylived for Linux and installs it for the current user. Needs Rust and a C compiler; no root.
#   ./install-linux.sh            install to ~/.local
#   ./install-linux.sh remove     take it away again (settings and your own wallpapers stay)
set -e
cd "$(dirname "$0")"
P=${PREFIX:-$HOME/.local}; APP=$P/share/applications/skylived.desktop
if [ "$1" = "remove" ]; then
  [ -x "$P/bin/skylived" ] && "$P/bin/skylived" quit || true
  rm -f "$P/bin/skylived" "$APP" "$P/share/skylived/shared.sky" "${XDG_CONFIG_HOME:-$HOME/.config}/autostart/skylived.desktop"
  for f in assets/Wallpapers/*.sky assets/linux/*.sky; do rm -f "$P/share/skylived/bundled/$(basename "$f")"; done
  rmdir "$P/share/skylived/bundled" 2>/dev/null || true
  echo "Removed"; exit
fi
export PATH=$HOME/.cargo/bin:$PATH
command -v cargo >/dev/null || { echo "Rust is missing. Get it from https://rustup.rs"; exit 1; }
# leave one processor thread free and link lightly, so small laptops stay usable
N=$(( $(nproc) > 1 ? $(nproc) - 1 : 1 ))
CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4 nice -n 15 cargo build --release --bin skylived --jobs "${JOBS:-$N}"
install -Dm755 "${CARGO_TARGET_DIR:-target}/release/skylived" "$P/bin/skylived"
install -Dm644 assets/shared.sky "$P/share/skylived/shared.sky"
install -d "$P/share/skylived/bundled"; install -m644 assets/Wallpapers/*.sky assets/linux/*.sky "$P/share/skylived/bundled/"
install -d "$(dirname "$APP")"
cat > "$APP" <<D
[Desktop Entry]
Type=Application
Name=Skylived
Comment=A living wallpaper that follows the real sky
Exec="$P/bin/skylived" %u
Icon=weather-few-clouds
Categories=Utility;
MimeType=x-scheme-handler/skylived;
NoDisplay=false
D
command -v update-desktop-database >/dev/null && update-desktop-database "$(dirname "$APP")" 2>/dev/null || true
echo "Installed $P/bin/skylived"
if [ -S "${XDG_RUNTIME_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}}/skylived.sock" ]; then echo "If Skylived is running, it is still the old version. To change over: $P/bin/skylived quit, then start it again"; fi
