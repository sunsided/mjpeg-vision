//! The decoder against ffmpeg's decode of the same streams, and against damaged input.

use mjpeg_vision::{Error, Frame, dct, split};

/// Width of every fixture. Not a multiple of 8 or 16, so the last MCU is partial.
const WIDTH: usize = 100;
/// Height of every fixture. Not a multiple of 8 or 16 either.
const HEIGHT: usize = 60;

/// Loads a stream and the luma plane ffmpeg decoded from it.
macro_rules! fixture {
    ($name:literal) => {
        (
            include_bytes!(concat!("../fixtures/", $name, ".mjpeg")).as_slice(),
            include_bytes!(concat!("../fixtures/", $name, ".luma")).as_slice(),
        )
    };
}

/// Largest difference between our luma and the reference, over the visible area.
fn worst_error(frame: &Frame, reference: &[u8]) -> u8 {
    let plane = dct::plane(frame.luma());
    let stride = 8 * frame.luma().blocks_wide();

    plane
        .chunks_exact(stride)
        .zip(reference.chunks_exact(WIDTH))
        .flat_map(|(ours, theirs)| ours.iter().zip(theirs))
        .map(|(ours, theirs)| ours.abs_diff(*theirs))
        .max()
        .expect("the frame is not empty")
}

/// Decodes every frame of a fixture and compares it with the reference.
fn assert_matches_ffmpeg((stream, luma): (&[u8], &[u8]), frames: usize) {
    let images: Vec<_> = split(stream).collect();
    assert_eq!(images.len(), frames);
    assert_eq!(luma.len(), frames * WIDTH * HEIGHT);

    for (image, reference) in images.iter().zip(luma.chunks_exact(WIDTH * HEIGHT)) {
        let frame = Frame::decode(image).expect("the fixture is valid");
        assert_eq!((frame.width, frame.height), (100, 60));
        assert_eq!(
            (frame.luma().blocks_wide(), frame.luma().blocks_high()),
            (13, 8)
        );

        let error = worst_error(&frame, reference);
        assert!(error <= 2, "off by {error} levels");
    }
}

/// Removes all Huffman table segments, as Motion JPEG cameras do.
fn without_huffman_tables(image: &[u8]) -> Vec<u8> {
    let mut output = image.to_vec();

    while let Some(start) = output.windows(2).position(|bytes| bytes == [0xff, 0xc4]) {
        let length = usize::from(u16::from_be_bytes([output[start + 2], output[start + 3]]));
        output.drain(start..start + 2 + length);
    }

    output
}

#[test]
fn matches_ffmpeg_for_every_chroma_layout() {
    assert_matches_ffmpeg(fixture!("420"), 3);
    assert_matches_ffmpeg(fixture!("422"), 3);
    assert_matches_ffmpeg(fixture!("444"), 3);
}

#[test]
fn matches_ffmpeg_with_restart_markers() {
    assert_matches_ffmpeg(fixture!("restart"), 1);
}

#[test]
fn matches_ffmpeg_for_grayscale() {
    assert_matches_ffmpeg(fixture!("gray"), 1);
}

#[test]
fn missing_huffman_tables_fall_back_to_the_standard_ones() {
    let image = split(fixture!("420").0).next().expect("a frame");
    let stripped = without_huffman_tables(image);

    assert!(stripped.len() < image.len() - 400);
    assert_eq!(Frame::decode(&stripped), Frame::decode(image));
}

#[test]
fn coded_bits_add_up_to_the_scan() {
    let image = split(fixture!("gray").0).next().expect("a frame");
    let frame = Frame::decode(image).expect("the fixture is valid");
    let scan = image
        .windows(2)
        .position(|bytes| bytes == [0xff, 0xda])
        .expect("a scan")
        + 10;
    let stuffing = image[scan..]
        .windows(2)
        .filter(|bytes| bytes == &[0xff, 0x00])
        .count();

    let coded: usize = frame
        .luma()
        .bits()
        .iter()
        .map(|&bits| usize::from(bits))
        .sum();

    assert_eq!(coded.div_ceil(8), image.len() - scan - stuffing - 2);
}

#[test]
fn split_ignores_garbage_and_embedded_thumbnails() {
    let image = split(fixture!("420").0).next().expect("a frame");
    let thumbnail = [0xff, 0xe1, 0x00, 0x08, 0xff, 0xd8, 0xff, 0xe0, 0xff, 0xd9];
    let mut with_thumbnail = image.to_vec();
    with_thumbnail.splice(2..2, thumbnail);

    let stream = [b"garbage", &*with_thumbnail, &[0, 0, 0], image].concat();

    assert_eq!(
        split(&stream).collect::<Vec<_>>(),
        [&*with_thumbnail, image]
    );
}

#[test]
fn split_keeps_the_images_behind_a_damaged_scan() {
    let images: Vec<_> = split(fixture!("420").0).collect();
    let mut damaged = images[0].to_vec();
    let middle = damaged.len() - 100;
    // Looks like a comment segment of 64 kB.
    damaged[middle..middle + 4].copy_from_slice(&[0xff, 0xfe, 0xff, 0xff]);

    let stream = [&*damaged, images[1], images[2]].concat();

    assert_eq!(
        split(&stream).collect::<Vec<_>>(),
        [&*damaged, images[1], images[2]]
    );
}

#[test]
fn progressive_images_are_named_as_unsupported() {
    let image = include_bytes!("../fixtures/progressive.mjpeg");

    assert_eq!(
        Frame::decode(image),
        Err(Error::Unsupported("progressive coding"))
    );
}

#[test]
fn every_truncation_of_the_scan_is_an_error() {
    let image = split(fixture!("restart").0).next().expect("a frame");

    // The end marker itself is optional, so stop in front of the last coded byte.
    for length in 0..image.len() - 2 {
        assert!(
            Frame::decode(&image[..length]).is_err(),
            "accepted {length} bytes"
        );
    }
}

#[test]
fn damaged_input_never_panics() {
    let mut random = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = || {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        random
    };

    for (stream, _) in [fixture!("420"), fixture!("restart")] {
        for _ in 0..20_000 {
            let mut damaged = stream.to_vec();
            for _ in 0..=next() % 4 {
                let position = usize::try_from(next()).expect("64-bit target") % damaged.len();
                damaged[position] = next().to_le_bytes()[0];
            }

            for image in split(&damaged) {
                let _ = Frame::decode(image);
            }
        }
    }
}

#[test]
fn a_huge_declared_size_does_not_allocate() {
    let mut image = split(fixture!("420").0).next().expect("a frame").to_vec();
    let header = image
        .windows(2)
        .position(|bytes| bytes == [0xff, 0xc0])
        .expect("a frame header");
    image[header + 5..header + 9].fill(0xff);

    assert_eq!(Frame::decode(&image), Err(Error::Truncated));
}
