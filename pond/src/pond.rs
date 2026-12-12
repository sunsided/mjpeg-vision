//! The scene: water with moving light, koi, lily pads and one blossom.

use crate::convert::float;
use crate::koi::Koi;

/// Width of the scene. All positions and sizes in it use this unit.
pub const SCENE_WIDTH: usize = 768;
/// Height of the scene.
pub const SCENE_HEIGHT: usize = 432;

/// Width of a frame in pixels. A multiple of 16, so that no block is partial. A browser runs
/// everything on one thread, so its camera has fewer pixels.
pub const WIDTH: usize = if cfg!(target_arch = "wasm32") {
    512
} else {
    768
};
/// Height of a frame in pixels. A multiple of 16, so that no block is partial.
pub const HEIGHT: usize = WIDTH * SCENE_HEIGHT / SCENE_WIDTH;

/// Red, green and blue between 0 and 1.
pub type Color = [f32; 3];

/// Number of fish.
const SHOAL: u8 = 7;
/// Offset of the shadows on the ground in the scene.
const SHADOW: [f32; 2] = [9.0, 13.0];
/// Lily pads: centre and radius in the scene, direction of the notch in radians.
const PADS: [(f32, f32, f32, f32); 7] = [
    (62.0, 58.0, 54.0, 0.7),
    (142.0, 28.0, 34.0, 2.2),
    (34.0, 138.0, 30.0, -0.6),
    (706.0, 372.0, 58.0, 3.6),
    (622.0, 408.0, 36.0, 4.6),
    (738.0, 288.0, 27.0, 2.6),
    (520.0, 22.0, 30.0, 1.4),
];
/// Centre and radius of the blossom in the scene.
const BLOSSOM: (f32, f32, f32) = (690.0, 352.0, 30.0);

/// Distance in pixels between the points at which the water is computed. The light is smooth
/// enough to interpolate, and that saves most of the time.
const MESH: usize = 4;
/// Points of the water mesh per row, including both borders.
const MESH_WIDE: usize = WIDTH / MESH + 1;
/// Rows of the water mesh, including both borders.
const MESH_HIGH: usize = HEIGHT / MESH + 1;

/// Pixels of a row that share one list of nearby fish. Divides [`WIDTH`].
const SPAN: usize = 16;

/// A frame of the pond, row by row.
pub type Picture = Vec<Color>;

/// A black frame.
pub fn blank() -> Picture {
    vec![[0.0; 3]; WIDTH * HEIGHT]
}

/// State of the scene.
pub struct Pond {
    /// Seconds since the start.
    time: f32,
    /// Number of the current frame, which seeds the sensor noise.
    frame: u32,
    /// The fish, lowest first.
    shoal: Vec<Koi>,
    /// Colour of the water at every point of the mesh, row by row.
    water: Vec<Color>,
    /// Pads and blossom: colour and opacity of each pixel. They never move.
    plants: Vec<(Color, f32)>,
}

impl Pond {
    /// Fills the pond.
    pub fn new() -> Self {
        Self {
            time: 0.0,
            frame: 0,
            shoal: (0..SHOAL).map(Koi::new).collect(),
            water: ripple(0.0),
            plants: (0..WIDTH * HEIGHT)
                .map(|index| plants(position(index)))
                .collect(),
        }
    }

    /// Lets `dt` seconds pass.
    pub fn advance(&mut self, dt: f32) {
        self.time += dt;
        self.frame = self.frame.wrapping_add(1);
        self.water = ripple(self.time);

        for koi in &mut self.shoal {
            koi.swim(self.time, dt);
        }
    }

    /// Paints the current frame on all processor cores. `noise` is the standard deviation
    /// of the sensor noise in grey levels.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn paint(&self, noise: f32) -> Picture {
        let mut picture = blank();
        let workers = std::thread::available_parallelism().map_or(1, usize::from);
        let size = WIDTH * HEIGHT.div_ceil(workers);

        std::thread::scope(|scope| {
            for (strip, pixels) in picture.chunks_mut(size).enumerate() {
                scope.spawn(move || self.paint_part(strip * size, pixels, noise));
            }
        });

        picture
    }

    /// Paints consecutive pixels of the current frame, beginning with the one at `first`,
    /// which is at the start of a row.
    pub fn paint_part(&self, first: usize, pixels: &mut [Color], noise: f32) {
        let mut fish = Vec::with_capacity(self.shoal.len());
        let slack = pixel_size() * float(SPAN) / 2.0 + SHADOW[0].hypot(SHADOW[1]);

        for (span, pixels) in pixels.chunks_mut(SPAN).enumerate() {
            let start = first + span * SPAN;
            let (x, y) = position(start + SPAN / 2);
            fish.clear();
            fish.extend(self.shoal.iter().filter(|koi| koi.is_near(x, y, slack)));

            for (offset, pixel) in pixels.iter_mut().enumerate() {
                *pixel = self.pixel(start + offset, &fish, noise);
            }
        }
    }

    /// Colour of one pixel, from the ground up. `fish` are those that can touch it.
    fn pixel(&self, index: usize, fish: &[&Koi], noise: f32) -> Color {
        let (x, y) = position(index);
        let mut color = self.water_at(index);

        for koi in fish {
            let shade = koi.shade(x - SHADOW[0], y - SHADOW[1]);
            color = color.map(|channel| channel * (1.0 - 0.45 * shade));
        }

        for koi in fish {
            let (skin, opacity) = koi.paint(x, y);
            color = mix(color, skin, opacity);
        }

        let (plant, opacity) = self.plants[index];
        let grain = noise / 255.0 * sensor_noise(index, self.frame);

        mix(color, plant, opacity).map(|channel| channel + grain)
    }

    /// Interpolates the colour of the water between the points of the mesh.
    fn water_at(&self, index: usize) -> Color {
        let (column, row) = (index % WIDTH, index / WIDTH);
        let first = row / MESH * MESH_WIDE + column / MESH;
        let right = float(column % MESH) / float(MESH);
        let down = float(row % MESH) / float(MESH);

        let upper = mix(self.water[first], self.water[first + 1], right);
        let below = first + MESH_WIDE;
        let lower = mix(self.water[below], self.water[below + 1], right);

        mix(upper, lower, down)
    }
}

/// Computes the water at every point of the mesh.
fn ripple(time: f32) -> Vec<Color> {
    (0..MESH_WIDE * MESH_HIGH)
        .map(|point| {
            let (column, row) = (point % MESH_WIDE, point / MESH_WIDE);
            let spacing = float(MESH) * pixel_size();
            water(float(column) * spacing, float(row) * spacing, time)
        })
        .collect()
}

/// Length of a pixel in the scene.
fn pixel_size() -> f32 {
    float(SCENE_WIDTH) / float(WIDTH)
}

/// Centre of a pixel in the scene.
fn position(index: usize) -> (f32, f32) {
    let (x, y) = (float(index % WIDTH) + 0.5, float(index / WIDTH) + 0.5);

    (x * pixel_size(), y * pixel_size())
}

/// The ground with the light that ripples on the surface focus on it.
fn water(x: f32, y: f32, time: f32) -> Color {
    let (across, down, drift) = (x * 0.021, y * 0.021, time * 0.35);
    let fold = (across + 1.7 * (0.9 * down + drift).sin()).sin()
        + (1.3 * down + 1.5 * (1.1 * across - 0.8 * drift).sin()).sin();
    let light = (1.0 - 0.55 * fold.abs()).max(0.0).powi(5);

    let depth = (float(SCENE_WIDTH) * 0.45 - x).hypot(1.4 * (float(SCENE_HEIGHT) * 0.4 - y))
        / float(SCENE_WIDTH);
    let ground = mix(
        [0.07, 0.27, 0.26],
        [0.015, 0.085, 0.10],
        smoothstep(0.0, 0.75, depth),
    );

    [
        ground[0] + 0.05 * light,
        ground[1] + 0.085 * light,
        ground[2] + 0.07 * light,
    ]
}

/// Colour and opacity of the plants at a pixel.
fn plants((x, y): (f32, f32)) -> (Color, f32) {
    let mut result = ([0.0, 0.02, 0.02], 0.0);

    for pad in PADS {
        let shadow = 0.45 * pad_opacity(pad, x - SHADOW[0], y - SHADOW[1]);
        result = over(result, ([0.0, 0.02, 0.02], shadow));
    }
    for pad in PADS {
        result = over(result, (pad_color(pad, x, y), pad_opacity(pad, x, y)));
    }

    over(result, blossom(x, y))
}

/// Puts one translucent colour on top of another.
fn over(below: (Color, f32), above: (Color, f32)) -> (Color, f32) {
    let opacity = above.1 + below.1 * (1.0 - above.1);

    (
        mix(
            below.0,
            above.0,
            if opacity > 0.0 {
                above.1 / opacity
            } else {
                0.0
            },
        ),
        opacity,
    )
}

/// Opacity of a lily pad: a disc with a notch.
fn pad_opacity((cx, cy, radius, notch): (f32, f32, f32, f32), x: f32, y: f32) -> f32 {
    let (dx, dy) = (x - cx, y - cy);
    let distance = dx.hypot(dy);
    let (sin, cos) = notch.sin_cos();
    let (along, across) = (dx * cos + dy * sin, dy * cos - dx * sin);
    let opening = if along > 0.0 {
        across.abs() - 0.22 * along
    } else {
        1.0
    };

    (radius - distance + 0.5).clamp(0.0, 1.0) * (opening + 0.5).clamp(0.0, 1.0)
}

/// Colour of a lily pad: veins, a light rim and a soft fall-off.
fn pad_color((cx, cy, radius, notch): (f32, f32, f32, f32), x: f32, y: f32) -> Color {
    let (dx, dy) = (x - cx, y - cy);
    let distance = dx.hypot(dy) / radius;
    let angle = dy.atan2(dx) - notch;
    let vein = smoothstep(0.93, 1.0, (angle * 7.0).cos().abs()) * (1.0 - distance);
    let leaf = mix([0.20, 0.42, 0.17], [0.09, 0.27, 0.15], distance);
    let lit = mix(leaf, [0.52, 0.66, 0.32], 0.55 * vein);

    mix(lit, [0.45, 0.52, 0.22], smoothstep(0.9, 1.0, distance))
}

/// Colour and opacity of the blossom: three rings of petals around a golden heart.
fn blossom(x: f32, y: f32) -> (Color, f32) {
    let (cx, cy, radius) = BLOSSOM;
    let (dx, dy) = (x - cx, y - cy);
    let distance = dx.hypot(dy) / radius;
    let angle = dy.atan2(dx);
    let mut result = ([0.95, 0.60, 0.66], 0.0);

    for (ring, size) in [(0.0, 1.0), (0.4, 0.74), (0.8, 0.48)] {
        let petal = (4.0 * (angle + ring)).cos().abs().sqrt();
        let edge = size * (0.45 + 0.55 * petal);
        let color = mix(
            [1.0, 0.93, 0.90],
            [0.91, 0.50, 0.60],
            (distance / edge).clamp(0.0, 1.0).powi(2),
        );
        let shade = 0.72 + 0.28 * petal;

        let opacity = smoothstep(edge, edge - 0.05, distance);
        result = over(result, (color.map(|channel| channel * shade), opacity));
    }

    over(
        result,
        ([0.98, 0.76, 0.22], smoothstep(0.2, 0.14, distance)),
    )
}

/// Pseudo-random number with mean 0 and a standard deviation of about 1.
fn sensor_noise(index: usize, frame: u32) -> f32 {
    let index = u64::try_from(index).expect("an index fits into 64 bits");
    let mut hash = (index << 32 | u64::from(frame)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    hash = (hash ^ hash >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    hash ^= hash >> 32;

    // The sum of eight uniform bytes is close to a normal distribution.
    let sum: u16 = hash.to_le_bytes().into_iter().map(u16::from).sum();
    (f32::from(sum) - 1020.0) / 209.0
}

/// Blends two colours.
pub fn mix(from: Color, to: Color, amount: f32) -> Color {
    std::array::from_fn(|channel| from[channel] + (to[channel] - from[channel]) * amount)
}

/// Smooth step from 0 at `from` to 1 at `to`. Falls if `to` is smaller.
pub fn smoothstep(from: f32, to: f32, value: f32) -> f32 {
    let position = ((value - from) / (to - from)).clamp(0.0, 1.0);

    position * position * (3.0 - 2.0 * position)
}
