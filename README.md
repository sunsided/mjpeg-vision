# mjpeg-vision

Motion detection and vision on Motion JPEG without decoding pixels. A camera that emits Motion JPEG has already transformed every 8×8 block into spatial frequencies and dropped what is too small to matter. This crate stops decoding there and reads the answers off the quantized coefficients.

The core is `no_std`, needs no heap and no floating point, and has no dependencies. It runs on a Cortex-M0 with 16 kB of RAM.

[![A koi pond. The left half is a picture, the right half a drawing made from its JPEG coefficients, with glowing strokes where the fish swim.](https://raw.githubusercontent.com/sunsided/mjpeg-vision/main/docs/pond.png)](https://sunsided.github.io/mjpeg-vision/)

The [koi pond](https://sunsided.github.io/mjpeg-vision/) runs in the browser. Left of the line is the picture of the camera, right of it what the coefficients know.

## Who this is for

You have a camera that already delivers JPEG images, and you want to know what happens in them without paying for a full decode.

- **Firmware for battery-powered cameras.** A wildlife camera or a doorbell checks each image on the microcontroller and wakes the radio only when something moved. Wind in the bushes counts as motion, so such regions have to be masked out. Camera modules with a JPEG output, such as the OV2640 on many ESP32 boards, need no second mode with raw pixels for that.
- **Recorders for many cameras.** A small home server watches a dozen Motion JPEG streams and stores only the parts with activity.
- **Searching old footage.** Hours of Motion JPEG recordings are reduced to the moments and the regions where something changed.
- **Watching machines.** A webcam on a 3D printer or a conveyor belt shows that motion stopped, or that it started where nothing should move.
- **A first stage for a more expensive one.** An object detector gets only the images and the regions that changed.
- **Teaching and research.** The koi pond and the playground show what a quantized block still says, and how quality and noise change that.

It is the wrong tool if you want to know *what* moved, if your video is H.264 or H.265, or if the camera itself moves. Do not rely on it where safety depends on the result.

## On a microcontroller

```toml
[dependencies]
mjpeg-vision = { version = "0.1", default-features = false }
```

```rust
use mjpeg_vision::{Detector, Error};

/// 320×240 pixels are 40×30 blocks. With five frequencies each, that is 12 kB.
type Memory = [[i16; 5]; 40 * 30];

/// Handles one JPEG image from the camera.
fn on_image(detector: &mut Detector<5>, image: &[u8]) -> Result<bool, Error> {
    let report = detector.update(image, |_column, _row| ())?;

    // `report.bounds` is the rectangle around everything that moved.
    Ok(report.changed >= 3)
}

let mut memory: Memory = [[0; 5]; 40 * 30];
let mut detector = Detector::new(&mut memory, 4);
```

- **Noise is not motion.** A block counts once it changed by more than the rounding of the encoder can explain, plus the threshold in grey levels.
- **Slow motion is found.** The reference of a block stays until a change is proven, so small steps add up.
- **Lamps and clouds are not motion.** The detector ignores the mean brightness of a block and reports the shift of the whole frame separately.
- **The camera may change its quality** from frame to frame. When it gets much finer again, the detector takes a new reference, and slow motion starts to add up anew.

`Decoder` yields the coefficients block by block if you need something else, for example a thumbnail with one pixel per block.

| | Cost |
|---|---|
| `Decoder` | at most 2 kB, checked by a test |
| `Detector` | 2 bytes per block and frequency |
| Whole demo at 160×120, with 3 kB for the detector | 9.6 kB of stack |
| Processor time at 160×120 | about 1.4 million Cortex-M0 instructions per frame of 1.9 kB |

The last two rows come from the demo in `firmware/`, which runs in QEMU. Nothing has been measured on real hardware yet. The compressed image has to be in memory as a whole. The core also compiles for RISC-V and for the Xtensa processor of the ESP32.

```sh
task firmware
```

## On a computer

The default feature `std` adds whole frames and the analysis on top of them.

```rust,no_run
use mjpeg_vision::{Frame, change, motion, split};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let stream = std::fs::read("camera.mjpeg")?;
    let mut previous: Option<Frame> = None;

    for image in split(&stream) {
        let frame = Frame::decode(image)?;

        if let Some(previous) = &previous {
            let (before, now) = (previous.luma(), frame.luma());
            let change = change::compare(before, now).ok_or("the frame size changed")?;

            // Blocks that provably changed by more than one grey level.
            let active: Vec<_> = change.blocks.iter().map(|b| b.total() > 1.0).collect();
            println!("{:?}", motion::estimate(before, now, &active));
        }

        previous = Some(frame);
    }

    Ok(())
}
```

## What it extracts

In the core, `dct::pixels` turns the coefficients of one block back into 64 pixels, with integers only. A microcontroller can decode just the blocks it needs, such as those where `Detector` found a change.

With `std`:

| Module | Question | Needs |
|---|---|---|
| `features` | How bright, how detailed, which edge direction? | one frame |
| `change` | Which blocks changed, and by how much at least? | two frames |
| `motion` | Where did a changed block come from? | two frames, pixels of the changed regions only |

## Why identical blocks are the wrong test

A quantized coefficient `q` with the step `Q` stands for an interval. Two frames with the same `q` differ by less than `Q`. A difference of one step proves nothing, because the value may sit next to a rounding boundary. A difference of `n` steps proves a change of more than `(n − 1)Q`. The `change` module reports this proven part only, in grey levels.

A still image, 30 frames, with and without added noise (`noise=alls=8` of ffmpeg):

| Quality | Noise | Identical blocks | Blocks with more than 1 grey level of proven change |
|---|---|---|---|
| 20 | yes | 36.4 % | 0.1 % |
| 50 | yes | 5.1 % | 2.4 % |
| 90 | yes | 0.0 % | 95.8 % |
| any of these | no | 100 % | 0 % |

At quality 90 the quantizer resolves the noise itself, so the noise is a real change. Raise the threshold there.

## Koi pond

`pond/` paints koi, compresses them live and draws what the coefficients reveal: one stroke per block along its edge, glowing where the block provably moved. It needs no video and no `ffmpeg`.

```sh
task run   # in a window
task web   # in the browser, needs trunk
```

## Playground

`playground/` is an egui app that converts any video to Motion JPEG with adjustable quality and noise, and shows all of the above on top of the frames. It needs `ffmpeg` in the path and Rust 1.95.

```sh
task play -- video.mp4
```

Recordings of a real Motion JPEG camera can be used as they are: check "Already Motion JPEG".

Two things differ from a real camera. Compressed source videos repeat static blocks exactly, which the noise setting makes up for. And ffmpeg always uses a step of 8 for the DC coefficient, where a camera at low quality uses a coarser one.

## Limits

- 8-bit sequential Huffman JPEG in a single scan, which covers Motion JPEG cameras. No progressive or arithmetic coding.
- Motion search covers ±16 pixels per frame and tests every displacement. On large frames with many changed blocks this takes far longer than everything else.
- The camera has to stand still. There is no compensation for camera motion.
- Waving leaves, rippling water and flickering lights are changes like any other. The crate does not learn what is normal for a place. To ignore such a region, skip its blocks: `Detector` reports the column and row of each.

## Patents

`PATENTS.md` documents the patent screening of every method and what is excluded because of it.

## License

Licensed under any of EUPL-1.2, MIT or Apache-2.0, at your option. The texts are in `LICENSE-EUPL`, `LICENSE-MIT` and `LICENSE-APACHE`.
