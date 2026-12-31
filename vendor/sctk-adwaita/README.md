# sctk-adwaita

The title bar of the windows on Linux (Wayland), version 0.10.1 of [sctk-adwaita](https://github.com/PolyMeilex/sctk-adwaita), with its own license (MIT). `Cargo.toml`, in the root, uses this copy in place of the published one.

What changed:

- **Letters that the font lacks:** they come from the other fonts of the computer (`src/title/ab_glyph_renderer.rs`). Before, a file with a name in Japanese or Chinese appeared as squares.
- **Drawing with `crossfont`:** taken out, along with the examples. Clareza does not use it.

When `winit` moves to another version of the library, see if this copy is still needed.
