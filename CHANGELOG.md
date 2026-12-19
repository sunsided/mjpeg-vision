# Changelog

Versions follow [Semantic Versioning](https://semver.org/). Before 1.0, a minor version can break the API.

## 0.1.2 - 2026-12-19

### Changed

- `dct::pixels` is part of the `no_std` core. It uses integers only and needs no floating point unit, so firmware can turn the blocks of a `Decoder` into pixels. It uses the factorization of Arai, Agui and Nakajima: 208 multiplications per block instead of over 1000. Results stay within one grey level of an exact transform. `dct::plane` and `dct::dequantize` still need `std`.

## 0.1.1 - 2026-12-12

### Fixed

- `Detector` no longer stays less sensitive after an image of poor quality. Once the camera quantizes at least twice as finely again, the blocks of that image become the new reference. Slow motion starts to add up anew from there.
- `split` no longer loses the images behind damaged picture data. The damage could look like a segment and hide up to 64 kB of the stream.
- The documentation of `Detector::update` says which errors keep the reference.

## 0.1.0 - 2026-12-12

First release.

- `split` and `Decoder` read the DCT coefficients of baseline Motion JPEG, block by block.
- `Detector` finds blocks that provably changed. It needs no heap and no floating point.
- The core is `no_std`. The default feature `std` adds whole frames as `Frame` and `Component`, and these modules:
  - `features` describes single blocks: brightness, detail and edge direction.
  - `change` compares two frames and reports the part of a change that quantization cannot explain.
  - `motion` searches for the origin of changed blocks.
  - `dct` turns coefficients back into pixels.
