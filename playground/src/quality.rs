//! Quantization tables on the quality scale of libjpeg.

/// Luma quantization of T.81 Annex K, which cameras scale to set their quality.
const LUMA: [u16; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113,
    92, 49, 64, 78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

/// Chroma quantization of T.81 Annex K.
const CHROMA: [u16; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99, 18, 21, 26, 66, 99, 99, 99, 99, 24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99, 99,
];

/// Luma table for a quality from 1 to 100. Other values are clamped.
pub fn luma(quality: u16) -> [u16; 64] {
    scaled(&LUMA, quality)
}

/// Chroma table for a quality from 1 to 100. Other values are clamped.
pub fn chroma(quality: u16) -> [u16; 64] {
    scaled(&CHROMA, quality)
}

/// Scales a table the way libjpeg does.
fn scaled(base: &[u16; 64], quality: u16) -> [u16; 64] {
    let quality = quality.clamp(1, 100);
    let scale = if quality < 50 {
        5000 / quality
    } else {
        200 - 2 * quality
    };

    base.map(|step| {
        let scaled = (u32::from(step) * u32::from(scale) + 50) / 100;
        u16::try_from(scaled.clamp(1, 255)).expect("clamped to 255")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_50_is_the_base_table_and_100_is_the_finest() {
        assert_eq!(luma(50), LUMA);
        assert_eq!(chroma(50), CHROMA);
        assert_eq!(luma(100), [1; 64]);
    }
}
