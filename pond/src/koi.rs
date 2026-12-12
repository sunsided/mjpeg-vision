//! A koi: how it swims and what it looks like from above. A pixel here is the unit of the
//! scene, whatever the resolution of the camera.

use std::f32::consts::{PI, TAU};

use crate::convert::float;
use crate::pond::{Color, SCENE_HEIGHT, SCENE_WIDTH, mix, smoothstep};

/// Scales of most koi.
const CREAM: Color = [0.96, 0.91, 0.82];
/// The classic patches.
const VERMILION: Color = [0.91, 0.27, 0.10];
/// Ink patches and eyes.
const INK: Color = [0.07, 0.08, 0.10];
/// A golden koi.
const GOLD: Color = [0.95, 0.66, 0.20];

/// Colours of a koi: scales and patches.
const VARIETIES: [(Color, Color); 4] = [
    (CREAM, VERMILION),
    (GOLD, CREAM),
    (VERMILION, INK),
    (CREAM, INK),
];

/// Distance in pixels from the border at which a koi starts to turn back.
const MARGIN: f32 = 90.0;

/// One fish.
#[derive(Debug, Clone)]
pub struct Koi {
    /// Position of the nose in pixels.
    nose: [f32; 2],
    /// Swimming direction in radians.
    heading: f32,
    /// Sine and cosine of `heading`, which every pixel needs.
    direction: (f32, f32),
    /// Turning speed in radians per second. Bends the body.
    turn: f32,
    /// Swimming speed in pixels per second.
    speed: f32,
    /// Phase of the tail beat in radians.
    beat: f32,
    /// Length of the body in pixels, without the tail fin.
    length: f32,
    /// Individual number that varies pattern and path.
    seed: f32,
    /// Colour of the scales.
    scales: Color,
    /// Colour of the patches.
    patches: Color,
}

impl Koi {
    /// Places koi number `index` of a shoal, spread over the pond.
    pub fn new(index: u8) -> Self {
        let number = f32::from(index);
        let (scales, patches) = VARIETIES[usize::from(index) % VARIETIES.len()];
        let angle = number * 2.4;

        Self {
            nose: [
                float(SCENE_WIDTH) * (0.5 + 0.32 * angle.cos()),
                float(SCENE_HEIGHT) * (0.5 + 0.28 * angle.sin()),
            ],
            heading: angle + PI / 2.0,
            direction: (angle + PI / 2.0).sin_cos(),
            turn: 0.0,
            speed: 44.0 + 9.0 * (number * 1.7).sin(),
            beat: number,
            length: 112.0 + 24.0 * (number * 2.9).sin(),
            seed: number * 7.31,
            scales,
            patches,
        }
    }

    /// Swims for `dt` seconds. `time` drives the wandering.
    pub fn swim(&mut self, time: f32, dt: f32) {
        let wander =
            0.5 * (0.31 * time + self.seed).sin() + 0.35 * (0.73 * time + 2.0 * self.seed).sin();
        let wanted = wander + 2.4 * self.urge_to_return();

        self.turn += (wanted - self.turn) * (2.5 * dt).min(1.0);
        self.heading += self.turn * dt;
        self.beat += TAU * dt * (0.7 + self.speed / 70.0);

        self.direction = self.heading.sin_cos();
        let (sin, cos) = self.direction;
        self.nose[0] += cos * self.speed * dt;
        self.nose[1] += sin * self.speed * dt;
    }

    /// Turn towards the centre, from -1 to 1. Zero away from the border.
    fn urge_to_return(&self) -> f32 {
        let outside = |value: f32, size: f32| {
            let near = (MARGIN - value).max(value - (size - MARGIN));
            (near / MARGIN).clamp(0.0, 1.5)
        };
        let urgency = outside(self.nose[0], float(SCENE_WIDTH))
            .max(outside(self.nose[1], float(SCENE_HEIGHT)));
        let home = (float(SCENE_HEIGHT) / 2.0 - self.nose[1])
            .atan2(float(SCENE_WIDTH) / 2.0 - self.nose[0]);

        let error = home - self.heading;

        // Full rudder while facing away, proportional to the error otherwise.
        urgency
            * if error.cos() < 0.0 {
                error.sin().signum()
            } else {
                error.sin()
            }
    }

    /// Whether the fish or its shadow can touch a pixel that is up to `slack` pixels away
    /// from a point.
    pub fn is_near(&self, x: f32, y: f32, slack: f32) -> bool {
        let (sin, cos) = self.direction;
        let reach = 0.8 * self.length + slack;
        let centre = [
            self.nose[0] - cos * 0.55 * self.length,
            self.nose[1] - sin * 0.55 * self.length,
        ];

        (x - centre[0]).powi(2) + (y - centre[1]).powi(2) < reach * reach
    }

    /// Opacity of the body at a pixel, for the shadow on the ground.
    pub fn shade(&self, x: f32, y: f32) -> f32 {
        let Some((along, across)) = self.locate(x, y) else {
            return 0.0;
        };

        coverage(self.half_width(along), across.abs()).max(self.tail(along, across))
    }

    /// Colour and opacity of the fish at a pixel.
    pub fn paint(&self, x: f32, y: f32) -> (Color, f32) {
        let Some((along, across)) = self.locate(x, y) else {
            return (self.scales, 0.0);
        };
        let half_width = self.half_width(along);
        let body = coverage(half_width, across.abs());

        if body > 0.0 {
            return (self.skin(along, across, across / half_width.max(1.0)), body);
        }

        let fin = self.tail(along, across).max(self.side_fin(along, across));
        let rays = 0.88 + 0.12 * (across * 1.5 + along * 12.0).sin();

        (self.scales.map(|channel| channel * rays), 0.72 * fin)
    }

    /// Position relative to the bent spine: along it from the nose as a fraction of the
    /// length, and across it in pixels. `None` for pixels that the fish cannot cover, which
    /// saves the costly part for most of them.
    fn locate(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let (sin, cos) = self.direction;
        let (dx, dy) = (x - self.nose[0], y - self.nose[1]);
        let along = -(dx * cos + dy * sin) / self.length;
        let across = dy * cos - dx * sin;

        let tail = along.max(0.0).powi(2);
        let sway = 0.085 * (0.12 + tail) + 0.22 * self.turn.abs() * tail;
        let is_near = (-0.01..1.17).contains(&along) && across.abs() < (0.3 + sway) * self.length;
        if !is_near {
            return None;
        }

        let wave = 0.085 * (0.12 + tail) * (along * 5.2 - self.beat).sin();
        let bend = 0.22 * self.turn * tail;

        Some((along, across - (wave - bend) * self.length))
    }

    /// Half of the body's width in pixels at a position along the spine.
    fn half_width(&self, along: f32) -> f32 {
        if !(0.0..=0.9).contains(&along) {
            return 0.0;
        }

        let nose = (along / 0.3).min(1.0);
        let taper = 1.0 - 0.84 * smoothstep(0.3, 0.88, along);

        0.135 * self.length * (nose * (2.0 - nose)).sqrt() * taper
    }

    /// Opacity of the forked tail fin.
    fn tail(&self, along: f32, across: f32) -> f32 {
        let spread = (along - 0.82) / 0.34;
        if !(0.0..=1.0).contains(&spread) {
            return 0.0;
        }

        let half_width = self.length * (0.02 + 0.13 * spread);
        let fork = 0.55 + 0.45 * (across.abs() / half_width).min(1.0);

        coverage(half_width, across.abs()) * smoothstep(fork, fork - 0.08, spread)
    }

    /// Opacity of the two fins behind the head, which paddle slowly.
    fn side_fin(&self, along: f32, across: f32) -> f32 {
        let angle = 0.85 + 0.22 * (0.5 * self.beat).sin();
        let (sin, cos) = angle.sin_cos();
        let (back, out) = (
            (along - 0.27) * self.length,
            across.abs() - 0.1 * self.length,
        );
        let (length, width) = (0.11 * self.length, 0.045 * self.length);
        let (x, y) = (
            (back * cos + out * sin) / length - 1.0,
            (out * cos - back * sin) / width,
        );

        smoothstep(1.0, 0.8, (x * x + y * y).sqrt())
    }

    /// Colour of the body. `side` runs from -1 to 1 across the back.
    fn skin(&self, along: f32, across: f32, side: f32) -> Color {
        let (a, b) = (along * 11.0, across * 0.12);
        let spots = (a + self.seed).sin()
            + (0.7 * a + 2.1 * b + 2.0 * self.seed).sin()
            + 0.6 * (3.0 * b - a).cos();
        let pattern = mix(self.scales, self.patches, smoothstep(0.25, 0.55, spots));

        let scale_texture = 0.95 + 0.05 * (along * self.length * 1.1).sin() * (across * 1.1).sin();
        let round = 1.0 - 0.45 * side.powi(2);
        let shine = 0.16 * smoothstep(0.35, 0.0, (side + 0.25).abs());
        let lit = pattern.map(|channel| channel * round * scale_texture + shine);

        let eye = ((along - 0.1) * self.length).hypot(across.abs() - 0.075 * self.length);
        mix(lit, INK, smoothstep(2.6, 1.4, eye))
    }
}

/// Antialiased opacity of a shape at a distance from its centre line, both in pixels.
fn coverage(half_width: f32, distance: f32) -> f32 {
    if half_width <= 0.0 {
        0.0
    } else {
        (half_width - distance + 0.5).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn koi_stay_in_sight() {
        for mut koi in (0..7).map(Koi::new) {
            for step in 0_u16..20 * 600 {
                koi.swim(f32::from(step) / 20.0, 0.05);

                let [x, y] = koi.nose;
                assert!((-40.0..float(SCENE_WIDTH) + 40.0).contains(&x), "x = {x}");
                assert!((-40.0..float(SCENE_HEIGHT) + 40.0).contains(&y), "y = {y}");
            }
        }
    }
}
