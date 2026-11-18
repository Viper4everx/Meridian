# Third-party code kept in this repository

## softbuffer (0.4.8)

Copied unchanged from crates.io except for one word in
`src/backends/wayland/buffer.rs`: Wayland buffers are created as
`Argb8888` instead of `Xrgb8888`, so pictures drawn by iced keep their
transparency (decision D18). Used through `[patch.crates-io]` in the
workspace `Cargo.toml`. License: MIT or Apache-2.0 (files in the folder).
Remove this copy when upstream softbuffer supports transparency on Wayland.
