# Third-party code kept here

## gpui-pre-windows 0.3.12 (Apache-2.0, `LICENSE-APACHE`)

The crate as published on crates.io, used through `[patch.crates-io]` in the workspace `Cargo.toml`.
Changed:

- `build.rs`: on a host other than Windows, a release build for Windows copies `shaders_bytes.rs` into
  `OUT_DIR`. The crate's own build compiles its HLSL with the Windows SDK's `fxc.exe`, which only a
  Windows host has; without it the release build cannot be made, and a debug build compiles the
  shaders at start-up from `src/shaders.hlsl` under the build host's path, which a user's PC lacks
  (the window does not open: "Creating DirectX render pipelines: the system cannot find the path").
- `shaders_bytes.rs` (added, written by `../gpui-shaders.ps1` run on Windows beside a copy of `src/*.hlsl`): the 16 shaders of `src/shaders.hlsl` as `build.rs` would write them
  (`/T vs_4_1|ps_4_1 /E <module>_vertex|fragment /O3`), compiled on Windows 10 through
  `d3dcompiler_47.dll` (`D3DCompileFromFile`, flags `D3DCOMPILE_OPTIMIZATION_LEVEL3`), the library
  `fxc.exe` calls.

When gpui is updated: copy the new version here, apply the `build.rs` change again, and compile
`shaders_bytes.rs` again if `src/shaders.hlsl` or `src/alpha_correction.hlsl` changed.
