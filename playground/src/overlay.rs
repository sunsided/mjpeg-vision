//! What can be drawn on top of a frame, and how block values map to colours and glyphs.

use eframe::egui::{Color32, Vec2, vec2};
use mjpeg_vision::motion::Motion;

use crate::analysis::{Moment, Parameters};
use crate::convert::{channel, float};

/// First series colour and the colour of selections.
pub const BLUE: Color32 = Color32::from_rgb(0x33, 0x8c, 0xed);
/// Second series colour and the colour of all overlays. It stands out from most scenes.
pub const ORANGE: Color32 = Color32::from_rgb(0xe7, 0x66, 0x24);

/// Change in grey levels that is drawn at full strength.
const FULL_CHANGE: f32 = 12.0;
/// Frames after which a change has faded.
const FULL_AGE: f32 = 30.0;
/// Coded bits per block that are drawn at full strength.
const FULL_BITS: f32 = 200.0;
/// Detail in grey levels (standard deviation) that is drawn at full strength.
const FULL_DETAIL: f32 = 12.0;
/// Coarse structure in grey levels (standard deviation) that gives an edge mark full length.
const FULL_EDGE: f32 = 20.0;
/// Motion vectors with less confidence are not drawn.
const MIN_CONFIDENCE: f32 = 0.15;

/// Length of a motion arrow relative to the motion, because most motions are only a few pixels.
const ARROW_SCALE: f32 = 4.0;

/// The information drawn on top of the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Overlay {
    /// Only the frame.
    None,
    /// Mean brightness of each block.
    Dc,
    /// Blocks without any detail.
    Flat,
    /// Coded size of each block.
    Bits,
    /// Energy in the highest frequencies.
    Detail,
    /// Edge direction from the two lowest frequencies.
    Edges,
    /// Proven change since the previous frame.
    Change,
    /// Time since the last change.
    Age,
    /// Motion vectors of changed blocks.
    Motion,
}

impl Overlay {
    /// All overlays in the order of the menu.
    pub const ALL: [Self; 9] = [
        Self::None,
        Self::Dc,
        Self::Flat,
        Self::Bits,
        Self::Detail,
        Self::Edges,
        Self::Change,
        Self::Age,
        Self::Motion,
    ];

    /// Name in the menu.
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "Frame only",
            Self::Dc => "DC image",
            Self::Flat => "Flat blocks",
            Self::Bits => "Coded bits",
            Self::Detail => "Fine detail",
            Self::Edges => "Edge direction",
            Self::Change => "Proven change",
            Self::Age => "Recently changed",
            Self::Motion => "Motion",
        }
    }

    /// What the user sees, in one or two sentences.
    pub fn explanation(self) -> &'static str {
        match self {
            Self::None => "The frame after a full decode.",
            Self::Dc => {
                "One value per block: a thumbnail at 1/8 of the size, without any inverse transform."
            }
            Self::Flat => {
                "Only the mean survived quantization. The surface is uniform, or its structure is too weak for this quality. Such blocks cannot show motion."
            }
            Self::Bits => "What the encoder paid for each block: spatial complexity for free.",
            Self::Detail => {
                "Energy in the highest frequencies: focus, texture and noise. It vanishes at low quality."
            }
            Self::Edges => "Direction of the strongest edge, from two coefficients per block.",
            Self::Change => {
                "The part of the change that quantization cannot explain. Flicker between two neighbouring steps does not count."
            }
            Self::Age => "Blocks fade out after they have stopped changing.",
            Self::Motion => {
                "Block matching, only for changed blocks with contrast. Ambiguous matches are hidden. Arrows are four times as long as the motion."
            }
        }
    }

    /// Labels for the weak and the strong end of the colour scale, if there is one.
    pub fn scale(self) -> Option<(String, String)> {
        let (low, high) = match self {
            Self::Bits => ("0".into(), format!("{FULL_BITS}+ bits")),
            Self::Detail => ("0".into(), format!("{FULL_DETAIL}+ grey levels")),
            Self::Change => ("0".into(), format!("{FULL_CHANGE}+ grey levels")),
            Self::Age => (format!("{FULL_AGE}+ frames ago"), "now".into()),
            Self::None | Self::Dc | Self::Flat | Self::Edges | Self::Motion => return None,
        };

        Some((low, high))
    }

    /// One colour per block, or `None` if this overlay does not fill blocks.
    pub fn cells(self, moment: &Moment, parameters: Parameters) -> Option<Vec<Color32>> {
        let features = moment.features.iter();
        let cells = match self {
            Self::None | Self::Edges | Self::Motion => return None,
            Self::Dc => features
                .map(|block| Color32::from_gray(channel(block.mean / 255.0)))
                .collect(),
            Self::Flat => features
                .map(|block| tint(f32::from(u8::from(block.is_flat()))))
                .collect(),
            Self::Detail => features
                .map(|block| tint(block.high.sqrt() / FULL_DETAIL))
                .collect(),
            Self::Bits => {
                let bits = moment.frame.luma().bits().iter();
                bits.map(|&bits| tint(f32::from(bits) / FULL_BITS))
                    .collect()
            }
            Self::Change => change_cells(moment, parameters.threshold),
            Self::Age => age_cells(moment),
        };

        Some(cells)
    }

    /// Lines to draw at the centre of blocks: block index and vector in pixels of the frame.
    pub fn glyphs(self, moment: &mut Moment, parameters: Parameters) -> Vec<(usize, Vec2)> {
        match self {
            Self::Edges => edges(moment),
            Self::Motion => {
                let motion = moment.motion(parameters.threshold).iter().enumerate();
                motion
                    .filter_map(|(index, motion)| Some((index, arrow((*motion)?)?)))
                    .collect()
            }
            _ => Vec::new(),
        }
    }
}

/// The overlay colour with an opacity between 0 and 1.
pub fn tint(strength: f32) -> Color32 {
    let [red, green, blue, _] = ORANGE.to_array();

    Color32::from_rgba_unmultiplied(red, green, blue, channel(strength))
}

/// Colours of the proven change. Blocks below the threshold stay clear.
fn change_cells(moment: &Moment, threshold: f32) -> Vec<Color32> {
    let Some(change) = &moment.change else {
        return vec![Color32::TRANSPARENT; moment.features.len()];
    };

    let totals = change
        .blocks
        .iter()
        .map(mjpeg_vision::change::Change::total);
    let visible = totals.map(|total| if total > threshold { total } else { 0.0 });

    visible.map(|total| tint(total / FULL_CHANGE)).collect()
}

/// Colours of the time since the last change. Without a comparison nothing has changed.
fn age_cells(moment: &Moment) -> Vec<Color32> {
    let compared = moment.change.is_some();
    let strength = |age: usize| {
        if compared {
            1.0 - float(age) / FULL_AGE
        } else {
            0.0
        }
    };

    moment.age.iter().map(|&age| tint(strength(age))).collect()
}

/// Marks along the edges, perpendicular to the gradient. Weak ones are short.
fn edges(moment: &Moment) -> Vec<(usize, Vec2)> {
    let blocks = moment.features.iter().enumerate();

    blocks
        .filter_map(|(index, block)| {
            let strength = (block.low.sqrt() / FULL_EDGE).min(1.0);
            let (sin, cos) = block.gradient?.sin_cos();

            (strength > 0.1).then(|| (index, vec2(-sin, cos) * 8.0 * strength))
        })
        .collect()
}

/// The magnified displacement of a reliable motion. `None` if it is zero or ambiguous.
fn arrow(motion: Motion) -> Option<Vec2> {
    let displacement = vec2(f32::from(motion.dx), f32::from(motion.dy));

    (displacement != Vec2::ZERO && motion.confidence >= MIN_CONFIDENCE)
        .then_some(displacement * ARROW_SCALE)
}
