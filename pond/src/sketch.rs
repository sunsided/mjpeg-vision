//! The pond redrawn from the analysis of its coefficients.

use std::ops::Range;

use eframe::egui::{Color32, ColorImage, Painter, Pos2, Stroke, Vec2, lerp, pos2, vec2};
use mjpeg_vision::features::{self, Features};
use mjpeg_vision::motion::Motion;
use mjpeg_vision::{Component, change, motion};

use crate::convert::{channel, float};
use crate::pond::{Color, mix};
use crate::stage::Stage;

/// Lines of still blocks.
const CELADON: Color = [0.45, 0.72, 0.66];
/// Lines of blocks that moved recently.
const EMBER: Color = [1.0, 0.36, 0.13];
/// Lines of blocks that move right now.
const FLAME: Color = [1.0, 0.82, 0.50];

/// Proven structural change in grey levels that makes a block worth a motion search.
const MIN_CHANGE: f32 = 2.0;
/// Motion vectors with less confidence are ignored.
const MIN_CONFIDENCE: f32 = 0.2;
/// Share of the heat that a block keeps from one frame to the next.
const COOLING: f32 = 0.86;
/// Lifetime of a spark in seconds.
const LIFETIME: f32 = 1.3;
/// Upper limit for the number of sparks.
const MAX_SPARKS: usize = 5000;

/// What the analysis found in the last frame.
#[derive(Debug, Clone, Copy, Default)]
pub struct Tally {
    /// Share of blocks with the same coefficients as before, 0 to 1.
    pub identical: f32,
    /// Share of blocks with a proven change, 0 to 1.
    pub changed: f32,
    /// Number of blocks with a reliable motion vector.
    pub moving: usize,
}

/// A point of light that drifts with the water behind a moving block.
struct Spark {
    /// Position in pixels of the frame.
    position: Pos2,
    /// Velocity in pixels per second.
    velocity: Vec2,
    /// Seconds since it was lit.
    age: f32,
}

/// What the coefficients of one frame reveal.
pub struct Findings {
    /// Description of each block.
    features: Vec<Features>,
    /// Blocks that provably changed.
    active: Vec<bool>,
    /// Blocks with a reliable motion vector, and their displacement in pixels.
    moving: Vec<(usize, Vec2)>,
    /// Numbers for the display.
    tally: Tally,
}

impl Findings {
    /// Analyses a frame and compares it with the one before, if there is one. Motion is
    /// still missing, see [`Findings::search`].
    pub fn new(previous: Option<&Component>, luma: &Component) -> Self {
        let features = features::describe(luma);
        let Some(previous) = previous else {
            return Self {
                active: vec![false; features.len()],
                features,
                moving: Vec::new(),
                tally: Tally::default(),
            };
        };

        let change = change::compare(previous, luma).expect("all frames have the same size");
        let active: Vec<_> = change
            .blocks
            .iter()
            .map(|block| block.structure() > MIN_CHANGE)
            .collect();

        let share = |count| float(count) / float(active.len());
        let tally = Tally {
            identical: share(change.blocks.iter().filter(|block| block.identical).count()),
            changed: share(active.iter().filter(|&&active| active).count()),
            moving: 0,
        };

        Self {
            features,
            active,
            moving: Vec::new(),
            tally,
        }
    }

    /// Searches for the motion of the changed blocks within a range of blocks. Call this once
    /// for every part of the frame, all at once or spread over time.
    pub fn search(&mut self, previous: &Component, luma: &Component, blocks: Range<usize>) {
        let active = self.active.iter().enumerate();
        let part: Vec<_> = active
            .map(|(index, &active)| active && blocks.contains(&index))
            .collect();
        let motions = motion::estimate(previous, luma, &part).expect("one flag per block");

        self.moving.extend(
            motions
                .into_iter()
                .enumerate()
                .filter_map(|(index, motion)| Some((index, motion.and_then(reliable_step)?))),
        );
        self.tally.moving = self.moving.len();
    }
}

/// State of the drawing.
#[derive(Default)]
pub struct Sketch {
    /// Description of each block of the last frame.
    features: Vec<Features>,
    /// How recently each block moved, from 0 to 1.
    heat: Vec<f32>,
    /// Trails of moving blocks.
    sparks: Vec<Spark>,
    /// Numbers for the display.
    pub tally: Tally,
}

impl Sketch {
    /// Takes over the next frame, `dt` seconds after the last one.
    pub fn absorb(&mut self, findings: Findings, blocks_wide: usize, dt: f32) {
        self.features = findings.features;
        self.tally = findings.tally;
        self.heat.resize(self.features.len(), 0.0);

        for heat in &mut self.heat {
            *heat *= COOLING;
        }

        for (index, step) in findings.moving {
            self.heat[index] = 1.0;
            self.light_spark(index, blocks_wide, step / dt);
        }
    }

    /// Adds a spark to a block that moves with `velocity` pixels per second.
    fn light_spark(&mut self, index: usize, blocks_wide: usize, velocity: Vec2) {
        // Every third block per frame is dense enough. The offset scatters the sparks.
        let turn = self.sparks.len().wrapping_mul(7).wrapping_add(index);
        if !turn.is_multiple_of(3) || self.sparks.len() >= MAX_SPARKS {
            return;
        }

        let scatter = vec2(float(turn % 8), float(turn / 8 % 8));
        self.sparks.push(Spark {
            position: corner(index, blocks_wide) + scatter,
            velocity: velocity * 0.25 + (scatter - vec2(3.5, 3.5)).rot90() * 1.2,
            age: 0.0,
        });
    }

    /// Lets the sparks drift and fade for `dt` seconds.
    pub fn drift(&mut self, dt: f32) {
        for spark in &mut self.sparks {
            spark.position += spark.velocity * dt;
            spark.velocity *= 1.0 - 0.9 * dt;
            spark.age += dt;
        }

        self.sparks.retain(|spark| spark.age < LIFETIME);
    }

    /// The DC coefficients as a dim, tinted thumbnail with one pixel per block.
    pub fn wash(&self, blocks_wide: usize) -> ColorImage {
        let pixels = self.features.iter().zip(&self.heat).map(|(block, &heat)| {
            let light = (block.mean / 255.0).powf(1.2);
            let ink = mix([0.015, 0.04, 0.05], [0.10, 0.25, 0.25], light);
            opaque(mix(ink, [0.42, 0.10, 0.03], 0.55 * heat * heat))
        });

        ColorImage::new(
            [blocks_wide, self.features.len() / blocks_wide],
            pixels.collect(),
        )
    }

    /// Draws strokes and sparks. `blocks_wide` is the number of blocks per row.
    pub fn draw(&self, painter: &Painter, stage: &Stage, blocks_wide: usize) {
        let scale = stage.scale;

        for (index, (block, &heat)) in self.features.iter().zip(&self.heat).enumerate() {
            if let Some(stroke) = engrave(block, heat) {
                let centre = corner(index, blocks_wide) + vec2(4.0, 4.0);
                let ends = [centre - stroke.direction, centre + stroke.direction];
                painter.line_segment(ends.map(|end| stage.place(end)), stroke.line);
            }
        }

        for spark in &self.sparks {
            let life = 1.0 - spark.age / LIFETIME;
            let centre = stage.place(spark.position);
            let color = mix(EMBER, FLAME, life * life);

            painter.circle_filled(
                centre,
                scale * lerp(1.0..=3.2, life),
                glow(color, 0.10 * life),
            );
            painter.circle_filled(
                centre,
                scale * lerp(0.3..=0.9, life),
                glow(color, 0.75 * life),
            );
        }
    }
}

/// A stroke for one block.
struct Engraving {
    /// Half of the stroke in pixels of the frame, along the edge.
    direction: Vec2,
    /// Width and colour.
    line: Stroke,
}

/// The stroke along the strongest edge of a block. `None` if the block is almost flat.
fn engrave(block: &Features, heat: f32) -> Option<Engraving> {
    let contrast = (block.low + block.mid).sqrt();
    let strength = ((contrast - 1.5) / 22.0).clamp(0.0, 1.0).sqrt();
    if strength == 0.0 {
        return None;
    }

    let (sin, cos) = block.gradient?.sin_cos();
    let still = mix([0.10, 0.24, 0.24], CELADON, strength);
    let color = mix(still, mix(EMBER, FLAME, heat.powi(3)), heat.min(1.0).sqrt());

    Some(Engraving {
        direction: vec2(-sin, cos) * lerp(1.5..=5.2, strength),
        line: Stroke::new(lerp(0.7..=1.9, strength) + 0.5 * heat, opaque(color)),
    })
}

/// The displacement of a reliable motion vector. `None` if it is zero or ambiguous.
fn reliable_step(motion: Motion) -> Option<Vec2> {
    let step = vec2(f32::from(motion.dx), f32::from(motion.dy));

    (step != Vec2::ZERO && motion.confidence >= MIN_CONFIDENCE).then_some(step)
}

/// Top left pixel of a block.
fn corner(index: usize, blocks_wide: usize) -> Pos2 {
    pos2(float(index % blocks_wide), float(index / blocks_wide)) * 8.0
}

/// Converts a colour for drawing.
fn opaque(color: Color) -> Color32 {
    let [red, green, blue] = color.map(channel);

    Color32::from_rgb(red, green, blue)
}

/// A colour that adds light instead of covering what is below.
fn glow(color: Color, strength: f32) -> Color32 {
    let [red, green, blue] = color.map(|value| channel(value * strength));

    Color32::from_rgba_premultiplied(red, green, blue, 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::Shot;
    use crate::pond::Pond;

    #[test]
    fn koi_glow_and_still_water_does_not() {
        let mut pond = Pond::new();
        let mut shoot = || {
            pond.advance(0.05);
            Shot::take(&pond.paint(1.0), 60).luma
        };

        let (first, second) = (shoot(), shoot());
        let mut findings = Findings::new(Some(&first), &second);
        findings.search(&first, &second, 0..second.blocks().len());
        let tally = findings.tally;

        assert!(tally.moving > 100, "{tally:?}");
        assert!(tally.changed < 0.25, "{tally:?}");
    }
}
