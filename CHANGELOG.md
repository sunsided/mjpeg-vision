# Changelog

Versions follow [Semantic Versioning](https://semver.org/). Before 1.0, a minor version can break the API.

## 0.1.0 - 2026-12-12

First release.

- `split` and `Decoder` read the DCT coefficients of baseline Motion JPEG, block by block.
- `Detector` finds blocks that provably changed. It needs no heap and no floating point.
- The core is `no_std`. The default feature `std` adds whole frames as `Frame` and `Component`, and these modules:
  - `features` describes single blocks: brightness, detail and edge direction.
  - `change` compares two frames and reports the part of a change that quantization cannot explain.
  - `motion` searches for the origin of changed blocks.
  - `dct` turns coefficients back into pixels.
