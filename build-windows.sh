#!/bin/bash
# Builds the Windows app and its installer on Linux. Needs Rust, gcc-mingw-w64-x86-64 and nsis.
#   ./build-windows.sh            makes dist/Skylived-<version>-Setup.exe
# On Windows itself, "cargo build --release" makes the program without the installer.
set -e
cd "$(dirname "$0")"; ROOT=$PWD
export PATH=$HOME/.cargo/bin:$PATH; T=x86_64-pc-windows-gnu; V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1); O=$ROOT/target/windows; mkdir -p "$O" dist
for p in cargo x86_64-w64-mingw32-gcc x86_64-w64-mingw32-windres makensis; do command -v $p >/dev/null || { echo "$p is missing. On Ubuntu: sudo apt install gcc-mingw-w64-x86-64 nsis, and Rust from https://rustup.rs"; exit 1; }; done
rustup target add $T 2>/dev/null || true
(cd windows && x86_64-w64-mingw32-windres "-DVERSION_COMMAS=${V//./,},0" "-DVERSION_TEXT=\\\"$V\\\"" skylived.rc -O coff -o "$O/skylived.res.o")
# no folder names from this computer in the program
export RUSTFLAGS="-C link-arg=$O/skylived.res.o --remap-path-prefix=$HOME/.cargo=/cargo --remap-path-prefix=$HOME/.rustup=/rustup --remap-path-prefix=$ROOT=/skylived"
N=$(( $(nproc) > 1 ? $(nproc) - 1 : 1 ))
CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=4 CARGO_TARGET_DIR=$O nice -n 15 cargo build --locked --release --target $T --bin skylived --jobs "${JOBS:-$N}"
{ echo '!macro Wallpapers'; for f in assets/Wallpapers/*.sky; do echo "  Delete \"\$INSTDIR\\Wallpapers\\$(basename "$f")\""; done; echo '!macroend'; } > "$O/list.nsh"
(cd windows && nice makensis -V2 "-DVERSION=$V" "-DEXE=$O/$T/release/skylived.exe" "-DLIST=$O/list.nsh" "-DOUT=$ROOT/dist/Skylived-$V-Setup.exe" installer.nsi)
echo "Built dist/Skylived-$V-Setup.exe"
