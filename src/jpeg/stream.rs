//! Finding images in a stream of bytes.

use core::iter;

/// Start of image.
const SOI: u8 = 0xd8;
/// End of image.
const EOI: u8 = 0xd9;
/// Start of scan. The entropy-coded data follows behind this segment.
const SOS: u8 = 0xda;

/// Finds the images in a Motion JPEG stream, such as concatenated frames or a camera dump.
///
/// Bytes between images are skipped. The marker segments in front of the scan are walked, so a
/// thumbnail inside a segment does not end an image early. Damage inside the scan stays there
/// and does not hide the next image. The last image may be incomplete.
pub fn split(stream: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = stream;

    iter::from_fn(move || {
        let start = rest
            .windows(3)
            .position(|bytes| bytes == [0xff, SOI, 0xff])?;
        let (image, tail) = rest[start..].split_at(image_length(&rest[start..]));
        rest = tail;

        Some(image)
    })
}

/// Length of the image at the start of `data`, which begins with a start marker. Ends behind
/// the end marker, in front of the next image, or with the data.
fn image_length(data: &[u8]) -> usize {
    let mut position = 2;
    let mut in_scan = false;

    while let Some(&[prefix, marker]) = data.get(position..position + 2) {
        position = match (prefix, marker) {
            (0xff, EOI) => return position + 2,
            (0xff, SOI) => return position,
            // Stuffed bytes, restart markers, entropy-coded data and fill bytes.
            (0xff, 0x01 | 0xd0..=0xd7 | 0x00) => position + 2,
            (0xff, 0xff) | (0x00..=0xfe, _) => position + 1,
            // Damage. Its length field is as random as the rest and may span whole images.
            (0xff, _) if in_scan => position + 2,
            (0xff, _) => {
                in_scan = marker == SOS;
                position + 2 + segment_length(&data[position + 2..]).unwrap_or(0)
            }
        };
    }

    data.len()
}

/// Length of a marker segment, including its two length bytes.
pub fn segment_length(data: &[u8]) -> Option<usize> {
    let length = u16::from_be_bytes([*data.first()?, *data.get(1)?]);

    (length >= 2).then_some(usize::from(length))
}
