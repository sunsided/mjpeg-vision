//! The detector on synthetic recordings. `fixtures/generate.py` describes the scenes.

use mjpeg_vision::detect::{Bounds, Report};
use mjpeg_vision::{Decoder, Detector, Error, split};

/// Blocks in every recording: 160×120 pixels.
const BLOCKS: usize = 20 * 15;

/// Reports for all frames of a recording with a threshold of 4 grey levels.
fn watch(stream: &[u8]) -> Vec<Report> {
    let mut memory = [[0; 5]; BLOCKS];
    let mut detector = Detector::new(&mut memory, 4);

    split(stream)
        .map(|image| detector.update(image, |_, _| ()).expect("a valid image"))
        .collect()
}

#[test]
fn a_visitor_is_found_where_they_are() {
    let reports = watch(include_bytes!("../fixtures/visitor.mjpeg"));
    let changed: Vec<_> = reports.iter().map(|report| report.changed).collect();

    assert!(!reports[0].has_reference && reports[1].has_reference);
    assert_eq!(changed[..3], [0, 0, 0], "noise is not a change");
    assert!(
        changed[3..].iter().all(|&changed| changed >= 6),
        "{changed:?}"
    );

    // The visitor covers the pixels 64 to 96 and 40 to 88.
    let expected = Bounds {
        left: 8,
        top: 5,
        right: 11,
        bottom: 10,
    };
    assert_eq!(reports[3].bounds, Some(expected));
}

#[test]
fn slow_motion_adds_up() {
    let stream = include_bytes!("../fixtures/slow.mjpeg");
    let first_and_next: Vec<_> = split(stream).take(2).flatten().copied().collect();

    assert_eq!(watch(&first_and_next)[1].changed, 0);
    assert!(
        watch(stream)
            .iter()
            .map(|report| report.changed)
            .sum::<usize>()
            > 0
    );
}

#[test]
fn a_changing_quality_is_not_a_change() {
    let reports = watch(include_bytes!("../fixtures/quality.mjpeg"));

    assert!(
        reports.iter().all(|report| report.changed == 0),
        "{reports:?}"
    );
}

#[test]
fn one_poor_image_does_not_hide_a_visitor() {
    let reports = watch(include_bytes!("../fixtures/dip.mjpeg"));
    let changed: Vec<_> = reports.iter().map(|report| report.changed).collect();

    // The second image has quality 10, all others 60. The visitor arrives in the 13th.
    assert_eq!(changed[..12], [0; 12], "an empty room");
    assert!(changed[12] >= 10, "{changed:?}");
}

#[test]
fn a_lamp_shifts_the_brightness_only() {
    let reports = watch(include_bytes!("../fixtures/lamp.mjpeg"));
    let shifts: Vec<_> = reports
        .iter()
        .map(|report| report.brightness_shift)
        .collect();

    assert!(
        reports.iter().all(|report| report.changed == 0),
        "{reports:?}"
    );
    assert!((19..=20).contains(&shifts[2]), "{shifts:?}");
    assert_eq!((shifts[0], shifts[1], shifts[3]), (0, 0, 0));
}

#[test]
fn the_callback_names_every_changed_block() {
    let mut memory = [[0; 5]; BLOCKS];
    let mut detector = Detector::new(&mut memory, 4);

    for image in split(include_bytes!("../fixtures/visitor.mjpeg")) {
        let mut seen = Vec::new();
        let report = detector
            .update(image, |x, y| seen.push((x, y)))
            .expect("a valid image");

        assert_eq!(seen.len(), report.changed);
        assert_eq!(
            seen.iter().map(|&(x, _)| x).min(),
            report.bounds.map(|bounds| bounds.left)
        );
    }
}

#[test]
fn too_little_memory_is_reported() {
    let image = split(include_bytes!("../fixtures/visitor.mjpeg"))
        .next()
        .expect("a frame");
    let mut memory = [[0; 5]; BLOCKS - 1];

    let result = Detector::new(&mut memory, 4).update(image, |_, _| ());
    assert_eq!(result, Err(Error::OutOfMemory(BLOCKS)));
}

#[test]
fn a_damaged_frame_starts_over() {
    let images: Vec<_> = split(include_bytes!("../fixtures/visitor.mjpeg")).collect();
    let mut memory = [[0; 5]; BLOCKS];
    let mut detector = Detector::new(&mut memory, 4);
    let mut update = |image| detector.update(image, |_, _| ());

    update(images[0]).expect("a valid image");
    assert_eq!(
        update(&images[3][..images[3].len() / 2]),
        Err(Error::Truncated)
    );

    let report = update(images[1]).expect("a valid image");
    assert!(!report.has_reference);
    assert_eq!(report.changed, 0);
}

#[test]
fn the_decoder_stays_small() {
    // The README promises this.
    assert!(
        size_of::<Decoder>() <= 2048,
        "{} bytes",
        size_of::<Decoder>()
    );
}
