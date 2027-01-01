# Skylived (working name)

Living wallpapers for macOS. Every scene follows your real weather, Sun and Moon.
Rust and Metal. Needs an Apple Silicon Mac with macOS 14 or later.

![Ali Amjad Clock at noon, sunset, night and in rain](docs/ali-amjad-clock.jpg)
![Sreemangal Morning: clear, sunset, night and rain](docs/sreemangal-morning.jpg)
![Haor, tea hills and Bichnakandi](docs/sylhet.jpg)

## Build and run

    ./build.sh run

You need Rust and Apple's command line tools (`xcode-select --install`). The app appears as a cloud in the menu bar.

## Linux (experimental)

    ./install-linux.sh        # builds, then installs to ~/.local
    skylived city Sylhet      # starts it and follows a city; skylived --help shows the rest

Needs Rust, a C compiler and a graphics driver with Vulkan or OpenGL. It uses the layer shell on Wayland desktops that have it, and an X11 desktop window elsewhere, GNOME included.
Tested on GNOME 50 and Sway 1.11 so far. `cargo run --release --bin gpu_check` shows which graphics drivers work and how fast.

## One engine, many wallpapers

A wallpaper is one `.sky` file: a small JSON card (name, horizon, where the open sky is, an optional clock)
and three compressed textures (colour, map, relief). There is no code in a wallpaper, so a bad file can only be refused.

- Bundled: `assets/Wallpapers/*.sky`, and `assets/linux/*.sky` for Linux only (painted by `tools/paint.sh`)
- A card with `"os": ["linux"]` or `["macos"]` shows only on that system; without it, everywhere
- The user's own: `~/Library/Application Support/Skylived/Wallpapers`, by double-click or Wallpaper > Add Wallpaper

Make a new one from any landscape picture with soft light and an open sky:

    python3 tools/make_wallpaper.py picture.png --id my-place --name "My Place" --out assets/Wallpapers --view check.jpg

It finds sky, water, plants and distance by itself. Look at `check.jpg`, and use `--open`, `--dehaze` and `--gain` to adjust.
The first wallpaper, Ancient Lake, was made by hand from `art/`; `./pack.sh` rebuilds it.

## Scenes built in 3D

Ali Amjad Clock and Sreemangal Morning start as Blender scenes in `scenes/`, so every object has its own place, size and light.
They run with Blender's Python module (`pip install bpy OpenImageIO opencv-python scipy`):

    python3 scenes/render.py day 2016 40     # width, samples; pictures go to /tmp
    python3 scenes/sree.py 2016 40

The renders then got a photo finish with an image model guided by the scene's own depth, so people, city buildings and leaves are generated detail.
The places are recreations, not survey-accurate copies.

## Signals: how the world hears about things

Everything from outside becomes one `Signal` (`src/signals.rs`) and passes through one place, `App::signal`.
Today: weather, charger, low battery, and links. To add a source (calendar, music, your own server), make a `Signal` and push it to the inbox.

Any app, script or Shortcut can send one:

    open "skylived://ping?color=ff8020&strength=1"
    open "skylived://wallpaper?name=haor-boat"
    open "skylived://weather?set=Rain"     # or Live
    open "skylived://time?set=Night"       # or Now

macOS gives apps no public way to read other apps' notifications, so a Shortcut or a script has to send the link.

## How it stays light

| Work | When |
|---|---|
| Relight the scene | only when light, wetness or snow changed enough to see |
| Clouds and sun shafts | once a second, small, blended in between |
| Full-screen pass | 20 to 30 frames a second, 12 to 20 on battery, 2 to 12 when windows hide most of it, 8 after five idle minutes |
| Everything | stops when the desktop is fully covered or the screen sleeps |

Only one wallpaper is in graphics memory at a time. Files are memory-mapped, textures stay compressed on the GPU.

## Layout

- `src/scene.rs` the wallpaper file format and its checks
- `src/signals.rs` events from outside and the light that answers them
- `src/astro.rs` Sun and Moon position, phase and tilt
- `src/weather.rs` live weather, transitions, lightning, pointer effects
- `src/render.rs`, `src/glass.rs`, `src/shaders/` drawing; `src/shaders/linux/` is the Linux look, switched by `NEW_LOOK` in `src/render.rs`
- `src/mac.rs` window, menu, picker, location, power
- `src/linux/` the same for Linux: surface behind the icons, tray, commands
- `src/bin/preview.rs` stills without a window (Linux)
- `tools/`, `packer/` making wallpapers
- `scenes/` the 3D scenes
- `cargo test --lib` runs the checks

## Before selling it

- Open-Meteo's free service is for non-commercial use. Get a paid plan or switch to WeatherKit.
- Sign with an Apple Developer ID and notarize, or people will see a security warning.
- Scenes were made with RealVisXL V5.0 Lightning (openrail++ licence). The Moon map is from NASA's CGI Moon Kit.
- `make_wallpaper.py` uses Mask2Former trained on ADE20K, a dataset with its own terms. It isn't shipped in the app, but check the terms before using the tool commercially.
