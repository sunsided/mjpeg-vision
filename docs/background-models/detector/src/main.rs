//! Prints the changed blocks of each image of a Motion JPEG file, one line per image.

use mjpeg_vision::{Decoder, Detector, split};

/// Runs the detector with the settings that its documentation recommends.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .ok_or("expected a Motion JPEG file")?;
    let stream = std::fs::read(path)?;
    let first = split(&stream).next().ok_or("the file contains no image")?;
    let (wide, high) = Decoder::new(first)?.grid(0);

    let mut memory = vec![[0; 5]; wide * high];
    let mut detector = Detector::new(&mut memory, 4);

    for image in split(&stream) {
        let mut changed = Vec::new();
        detector.update(image, |column, row| {
            changed.push((row * wide + column).to_string());
        })?;

        println!("{}", changed.join(" "));
    }

    Ok(())
}
