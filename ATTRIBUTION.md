# Attribution

lili-geom is the Lili family's shared geometry kernel. The code here was **moved, not rewritten**,
out of Lili3D (the `lili-3d` repository), which in turn carries the SketCraft upstream:

| crate here | came from | upstream | licence |
|---|---|---|---|
| `lili-geom-core` | `lili-3d/crates/geom` | SketCraft `sketcraft-geom` | MIT OR Apache-2.0 |
| `lili-geom-step` | `lili-3d/crates/step` | SketCraft `sketcraft-step` | MIT OR Apache-2.0 |
| `lili-geom-smlib` | `lili-3d/crates/smlib` | SketCraft `sketcraft-smlib` | MIT OR Apache-2.0 |
| `lili-geom-profile` | `lili-3d/crates/profile` | SketCraft `sketcraft-profile` | MIT OR Apache-2.0 |
| `lili-geom` | `lili-3d/crates/kernel` | SketCraft `sketcraft-kernel` | MIT OR Apache-2.0 |

The B-rep engine behind them is **sketcore** (`solidcore`), the Rust port of NVIDIA's SMLib,
Apache-2.0, pinned by revision in the workspace `Cargo.toml`.

SketCraft: <https://github.com/NakaSato/sketcraft>. solidcore: <https://github.com/tangency-labs/solidcore>.
