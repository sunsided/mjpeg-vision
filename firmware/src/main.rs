//! Motion detection on a Cortex-M0: 16 kB of RAM, no floating point unit, no divider.
//!
//! Runs in QEMU, so no board is needed: `cargo run --release`. The recording in flash stands
//! in for a camera that delivers JPEG images.
//!
//! The only unsafe code measures the stack, which takes a look at raw memory. The detector
//! itself needs none.
#![no_std]
#![no_main]

use cortex_m_rt::{STACK_PAINT_VALUE, entry, heap_start};
use cortex_m_semihosting::{debug, hprintln};
use mjpeg_vision::{Detector, split};
use panic_semihosting as _;

/// Seven frames of 160×120 pixels. A visitor is present in the fourth to sixth frame.
static RECORDING: &[u8] = include_bytes!("../../tests/fixtures/visitor.mjpeg");

/// Smallest number of changed blocks that counts as motion.
const MIN_BLOCKS: usize = 3;

/// End of the RAM, where the stack begins. Matches `memory.x`.
const STACK_START: usize = 0x2000_4000;

/// Watches the recording and prints what happens.
#[entry]
fn main() -> ! {
    let mut memory = [[0; 5]; 20 * 15];
    let mut detector = Detector::new(&mut memory, 4);
    let mut alarms = 0;

    for (frame, image) in split(RECORDING).enumerate() {
        let report = detector
            .update(image, |_, _| ())
            .expect("the recording is valid");
        let is_alarm = report.changed >= MIN_BLOCKS;
        alarms += u32::from(is_alarm);

        match report.bounds.filter(|_| is_alarm) {
            Some(area) => hprintln!(
                "frame {}: motion, columns {} to {}, rows {} to {}",
                frame,
                area.left,
                area.right,
                area.top,
                area.bottom
            ),
            None => hprintln!("frame {}: quiet", frame),
        }
    }

    hprintln!("stack used: {} bytes", used_stack());
    assert_eq!(alarms, 4, "the visitor arrives, moves twice and leaves");
    debug::exit(debug::EXIT_SUCCESS);

    loop {
        cortex_m::asm::wfi();
    }
}

/// Largest size of the stack so far in bytes. The runtime fills the stack with a pattern at the
/// start, and this function looks for the first word that was overwritten.
fn used_stack() -> usize {
    let mut word = heap_start().cast_const();

    // SAFETY: `word` is aligned and runs from the end of the static variables up to the stack
    // frame of this function, which ends the search. All of it is RAM that nothing else uses.
    while unsafe { word.read_volatile() } == STACK_PAINT_VALUE {
        word = word.wrapping_add(1);
    }

    STACK_START - word.addr()
}
