# Plugins

A plugin is a small sound or picture effect that anyone can write and share. Qassa comes with four (Echo, Bit crusher, Poster and Old TV), and you can add more from **More tools → Plugins → More options → Add a plugin**, or ask Qassa: "add an echo", "old TV look", "use the plugin Glow".

Plugins are safe to try. Each one runs in a sealed box: it can't read your files, use the network or reach anything else on your computer, and if it is too slow or breaks, Qassa stops it and plays the clip without it. The same plugin works on Linux, Windows, macOS, Android and iPhone.

## Writing a plugin

A plugin is a folder with two files:

- `plugin.json`, which says what it is and what settings it has:

  ```json
  {
    "id": "me.glow",
    "name": "Glow",
    "kind": "video",
    "version": "1.0",
    "author": "Your name",
    "licence": "MIT",
    "description": "A soft glow on bright parts",
    "params": [{ "id": "amount", "name": "Amount", "min": 0, "max": 1, "default": 0.5 }]
  }
  ```

  `kind` is `"audio"` or `"video"`. Up to 16 settings; each shows as a slider.

- `plugin.wasm` (or `plugin.wat` as text), a WebAssembly module built from any language that compiles to it: Rust, C, Zig, AssemblyScript and others.

The module exports:

| Export | What it does |
| --- | --- |
| `memory` | Its memory. |
| `qassa_alloc(bytes) -> ptr` | Gives Qassa room for the samples or the picture, and for the settings. |
| `qassa_reset()` (optional) | Forget anything kept between calls (an echo's tail), at a cut or a seek. |
| `qassa_audio(ptr, frames, rate, params, n)` | Sound plugins: change `frames` stereo samples (32-bit floats, left and right in turn) in place. |
| `qassa_video(ptr, width, height, ms, params, n)` | Picture plugins: change the RGBA picture (one byte each) in place. `ms` is the time in the clip. |

`params` points at `n` 32-bit floats: the settings in the order of `plugin.json`, already kept between `min` and `max`.

Each call has a time budget that grows with the size of the work. A plugin that takes longer is stopped for the rest of that run.

The four built-in plugins are short, readable examples in [crates/qassa-plugins/builtin](../crates/qassa-plugins/builtin).

## Sharing

Zip the folder (with a `README.md` and a `LICENSE` if you like). People unzip it and pick the folder in **Add a plugin**. Qassa copies it into its own data folder, under `plugins/`.
