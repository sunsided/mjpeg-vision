//! Features, change and motion on scenes with a known answer.

use std::f32::consts::FRAC_PI_2;

use mjpeg_vision::{Component, change, features, motion};

use crate::scene::{BLOCKS, Pixels, SIZE, encode, render, texture, true_change, uniform_table};

/// Block at column and row 5, away from all borders.
const CENTRE: usize = 5 * BLOCKS + 5;

/// A component with the same block everywhere.
fn constant(table_step: u16, block: [i16; 64]) -> Component {
    let blocks = vec![block; BLOCKS * BLOCKS];

    Component::new(BLOCKS, uniform_table(table_step), blocks).expect("the grid is complete")
}

#[test]
fn components_reject_incomplete_grids_and_zero_steps() {
    assert!(Component::new(3, [1; 64], vec![[0; 64]; 7]).is_none());
    assert!(Component::new(0, [1; 64], vec![[0; 64]; 7]).is_none());
    assert!(Component::new(1, [1; 64], vec![]).is_none());
    assert!(Component::new(1, [0; 64], vec![[0; 64]; 7]).is_none());
}

#[test]
fn features_match_pixel_statistics() {
    let scene = render(texture);
    let described = features::describe(&encode(&scene, uniform_table(1)));

    for (index, features) in described.iter().enumerate() {
        let origin = 8 * (index / BLOCKS) * SIZE + 8 * (index % BLOCKS);
        let pixels = (0..64).map(|i| scene[origin + i / 8 * SIZE + i % 8]);
        let mean = pixels.clone().sum::<f64>() / 64.0;
        let variance = pixels.map(|pixel| (pixel - mean).powi(2)).sum::<f64>() / 64.0;

        assert!((f64::from(features.mean) - mean).abs() < 0.1);
        assert!((f64::from(features.variance()) - variance).abs() < 0.02 * variance + 0.5);
    }
}

#[test]
fn the_gradient_points_towards_the_bright_side() {
    let gradient = |pixels: Pixels| {
        features::describe(&encode(&pixels, uniform_table(1)))[CENTRE]
            .gradient
            .expect("a gradient")
    };

    assert!(gradient(render(|x, _| 2.0 * x)).abs() < 1e-3);
    assert!((gradient(render(|_, y| 2.0 * y)) - FRAC_PI_2).abs() < 1e-3);
    assert!((gradient(render(|_, y| 200.0 - 2.0 * y)) + FRAC_PI_2).abs() < 1e-3);
}

#[test]
fn uniform_blocks_are_flat() {
    let described = features::describe(&encode(&render(|_, _| 90.0), uniform_table(4)));

    assert!(
        described
            .iter()
            .all(|features| features.is_flat() && features.gradient.is_none())
    );
}

#[test]
fn identical_frames_have_no_change() {
    let frame = encode(&render(texture), uniform_table(8));
    let change = change::compare(&frame, &frame).expect("same grid");

    assert!(
        change
            .blocks
            .iter()
            .all(|block| block.identical && block.total() == 0.0)
    );
}

#[test]
fn one_step_proves_nothing_and_two_steps_prove_one() {
    let mut before = [0; 64];
    before[9] = 3;
    let mut one_step = before;
    one_step[9] += 1;
    let mut two_steps = before;
    two_steps[9] += 2;

    let compare = |block| {
        change::compare(&constant(8, before), &constant(8, block))
            .expect("same grid")
            .blocks[0]
    };

    assert!(!compare(one_step).identical);
    assert!(compare(one_step).total().abs() < f32::EPSILON);
    // One proven step of 8 in one of 64 coefficients is a root mean square of 1.
    assert!((compare(two_steps).total() - 1.0).abs() < 1e-6);
}

#[test]
fn proven_change_never_exceeds_the_true_change() {
    let before = render(texture);

    for (step_before, step_after) in [(2, 2), (16, 16), (40, 40), (16, 24)] {
        for shift in [0.1, 0.5, 2.0, 7.0] {
            let after = render(|x, y| texture(x - shift, y));
            let change = change::compare(
                &encode(&before, uniform_table(step_before)),
                &encode(&after, uniform_table(step_after)),
            )
            .expect("same grid");

            for (index, block) in change.blocks.iter().enumerate() {
                let truth = true_change(&before, &after, index);
                assert!(f64::from(block.structure()) <= truth + 1e-3);
            }
        }
    }
}

#[test]
fn a_brighter_frame_is_a_shift_and_not_a_change() {
    let before = encode(&render(texture), uniform_table(8));
    let after = encode(&render(|x, y| texture(x, y) + 10.0), uniform_table(8));
    let change = change::compare(&before, &after).expect("same grid");

    assert!((change.brightness_shift - 10.0).abs() <= 1.0);
    assert!(
        change
            .blocks
            .iter()
            .all(|block| block.total() == 0.0 && !block.identical)
    );
}

/// A textured square of 32 pixels on a grey ground, with its corner at `(x, y)`.
fn object_at(left: f64, top: f64) -> Pixels {
    render(move |x, y| {
        let inside = (left..left + 32.0).contains(&x) && (top..top + 32.0).contains(&y);
        if inside {
            texture(x - left, y - top)
        } else {
            128.0
        }
    })
}

#[test]
fn known_displacements_are_recovered() {
    let before = encode(&object_at(24.0, 24.0), uniform_table(6));

    for (dx, dy) in [(3_i8, 0_i8), (0, -5), (-7, 4), (11, 13), (-16, 16)] {
        let after = object_at(24.0 + f64::from(dx), 24.0 + f64::from(dy));
        let after = encode(&after, uniform_table(6));
        let found = motion::estimate(&before, &after, &[true; BLOCKS * BLOCKS]).expect("same grid");

        // The block around the centre of the moved object.
        let column = usize::try_from((40 + i32::from(dx)) / 8).expect("inside the scene");
        let row = usize::try_from((40 + i32::from(dy)) / 8).expect("inside the scene");
        let motion = found[row * BLOCKS + column].expect("the object has contrast");

        assert_eq!((motion.dx, motion.dy), (dx, dy));
        assert!(motion.confidence > 0.5, "confidence {}", motion.confidence);
    }
}

#[test]
fn flat_and_inactive_blocks_have_no_motion() {
    let before = encode(&object_at(24.0, 24.0), uniform_table(6));
    let after = encode(&object_at(30.0, 24.0), uniform_table(6));

    let found = motion::estimate(&before, &after, &[true; BLOCKS * BLOCKS]).expect("same grid");
    assert_eq!(found[0], None);

    let found = motion::estimate(&before, &after, &[false; BLOCKS * BLOCKS]).expect("same grid");
    assert!(found.iter().all(Option::is_none));
}

#[test]
fn motion_along_an_edge_has_no_confidence() {
    let edge = |offset: f64| render(move |x, _| if x < 40.0 + offset { 60.0 } else { 180.0 });
    let before = encode(&edge(0.0), uniform_table(2));
    let after = encode(&edge(4.0), uniform_table(2));
    let found = motion::estimate(&before, &after, &[true; BLOCKS * BLOCKS]).expect("same grid");

    let motion = found[CENTRE].expect("the edge has contrast");
    assert_eq!((motion.dx, motion.dy), (4, 0));
    assert!(motion.confidence < 0.05, "confidence {}", motion.confidence);
}

#[test]
fn different_grids_do_not_compare() {
    let square = constant(8, [0; 64]);
    let wide = Component::new(20, [8; 64], vec![[0; 64]; 100]).expect("the grid is complete");

    assert!(change::compare(&square, &wide).is_none());
    assert!(motion::estimate(&square, &wide, &[true; 100]).is_none());
    assert!(motion::estimate(&square, &square, &[true; 3]).is_none());
}
