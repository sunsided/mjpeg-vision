//! The middle: the frame with its overlay, and the selection of a block.

use eframe::egui::{
    Color32, ColorImage, Context, Painter, Rect, Response, Sense, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use mjpeg_vision::{Component, Error, Frame, dct};

use super::App;
use crate::analysis::Moment;
use crate::convert::{channel, float, index};
use crate::overlay::{BLUE, ORANGE, Overlay};

impl App {
    /// Draws the frame as large as possible and handles clicks on it.
    pub(super) fn view(&mut self, ui: &mut Ui) {
        let Some(session) = &mut self.session else {
            ui.centered_and_justified(|ui| ui.label(&self.status));
            return;
        };
        let (Ok(moment), Some(texture)) = (&mut session.moment, &session.texture) else {
            let reason = session.moment.as_ref().err().map(ToString::to_string);
            ui.centered_and_justified(|ui| ui.label(reason.unwrap_or_default()));
            return;
        };

        let size = texture.resolution_vec2();
        let scale = (ui.available_size() / size).min_elem();
        let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
        let canvas = Canvas {
            painter: ui.painter_at(Rect::from_center_size(area.center(), size * scale)),
            rect: Rect::from_center_size(area.center(), size * scale),
            scale,
            blocks_wide: moment.frame.luma().blocks_wide(),
            blocks_high: moment.frame.luma().blocks_high(),
        };

        canvas
            .painter
            .image(texture.id(), canvas.rect, unit_square(), Color32::WHITE);

        if let Some(cells) = self.overlay.cells(moment, self.parameters) {
            canvas.draw_cells(cells, self.opacity);
        }
        let glyphs = self.overlay.glyphs(moment, self.parameters);
        canvas.draw_glyphs(&glyphs, self.overlay == Overlay::Motion, self.opacity);

        if response.clicked() {
            self.selected = canvas.block_under_pointer(&response);
        }
        if let Some(block) = self.selected {
            canvas.draw_selection(block);
        }
    }
}

/// The frame on the screen.
struct Canvas {
    /// Draws inside the frame only.
    painter: Painter,
    /// Where the frame is.
    rect: Rect,
    /// Screen points per pixel of the frame.
    scale: f32,
    /// Blocks per row.
    blocks_wide: usize,
    /// Rows of blocks.
    blocks_high: usize,
}

impl Canvas {
    /// Screen area of a block.
    fn block_rect(&self, block: usize) -> Rect {
        let side = 8.0 * self.scale;
        let column = float(block % self.blocks_wide);
        let row = float(block / self.blocks_wide);

        Rect::from_min_size(self.rect.min + vec2(column, row) * side, vec2(side, side))
    }

    /// Fills every block with its colour.
    fn draw_cells(&self, cells: Vec<Color32>, opacity: f32) {
        let side = 8.0 * self.scale;
        let extent = vec2(float(self.blocks_wide), float(self.blocks_high)) * side;
        let image = ColorImage::new([self.blocks_wide, self.blocks_high], cells);
        let texture = self
            .painter
            .ctx()
            .load_texture("overlay", image, TextureOptions::NEAREST);

        let rect = Rect::from_min_size(self.rect.min, extent);
        self.painter.image(
            texture.id(),
            rect,
            unit_square(),
            Color32::WHITE.gamma_multiply(opacity),
        );
    }

    /// Draws a line or an arrow for each entry.
    fn draw_glyphs(&self, glyphs: &[(usize, eframe::egui::Vec2)], are_arrows: bool, opacity: f32) {
        let stroke = Stroke::new(1.5, ORANGE.gamma_multiply(opacity));

        for &(block, vector) in glyphs {
            let vector = vector * self.scale;
            let start = self.block_rect(block).center() - vector / 2.0;

            if are_arrows {
                self.painter.arrow(start, vector, stroke);
            } else {
                self.painter.line_segment([start, start + vector], stroke);
            }
        }
    }

    /// Outlines the inspected block.
    fn draw_selection(&self, block: usize) {
        let stroke = Stroke::new(2.0, BLUE);

        self.painter
            .rect_stroke(self.block_rect(block), 0.0, stroke, StrokeKind::Outside);
    }

    /// The block under the pointer, if it is over the frame.
    fn block_under_pointer(&self, response: &Response) -> Option<usize> {
        let pointer = response
            .interact_pointer_pos()
            .filter(|&p| self.rect.contains(p))?;
        let position = (pointer - self.rect.min) / (8.0 * self.scale);
        let column = index(position.x.into()).min(self.blocks_wide - 1);
        let row = index(position.y.into()).min(self.blocks_high - 1);

        Some(row * self.blocks_wide + column)
    }
}

/// Texture coordinates of a whole image.
fn unit_square() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

/// Uploads a frame to the graphics card. `None` if it could not be decoded.
pub(super) fn upload(context: &Context, moment: &Result<Moment, Error>) -> Option<TextureHandle> {
    let image = color_image(&moment.as_ref().ok()?.frame);

    Some(context.load_texture("frame", image, TextureOptions::LINEAR))
}

/// Reconstructs a frame in colour.
fn color_image(frame: &Frame) -> ColorImage {
    let (width, height) = (usize::from(frame.width), usize::from(frame.height));
    let luma = Plane::new(frame.luma(), frame.luma());
    let chroma: Vec<_> = frame.components()[1..]
        .iter()
        .map(|component| Plane::new(component, frame.luma()))
        .collect();

    let pixels = (0..width * height).map(|index| {
        let (x, y) = (index % width, index / width);
        match chroma.as_slice() {
            [blue, red] => color(luma.at(x, y), blue.at(x, y), red.at(x, y)),
            _ => Color32::from_gray(luma.at(x, y)),
        }
    });

    ColorImage::new([width, height], pixels.collect())
}

/// Reconstructed samples of one component.
struct Plane {
    /// Samples row by row.
    samples: Vec<u8>,
    /// Samples per row.
    stride: usize,
    /// Pixels of the frame per sample, horizontally and vertically.
    step: (usize, usize),
}

impl Plane {
    /// Reconstructs a component.
    fn new(component: &Component, luma: &Component) -> Self {
        // shortcut: infers the subsampling from the grids, which fails for 4:1:1 frames
        // narrower than 25 pixels; expose the sampling factors if that ever matters.
        let step = (
            luma.blocks_wide().div_ceil(component.blocks_wide()),
            luma.blocks_high().div_ceil(component.blocks_high()),
        );

        Self {
            samples: dct::plane(component),
            stride: 8 * component.blocks_wide(),
            step,
        }
    }

    /// The sample that covers a pixel of the frame.
    fn at(&self, x: usize, y: usize) -> u8 {
        self.samples[y / self.step.1 * self.stride + x / self.step.0]
    }
}

/// Converts full range `YCbCr` (JFIF) to a colour.
fn color(luma: u8, blue: u8, red: u8) -> Color32 {
    let luma = f32::from(luma);
    let (blue, red) = (f32::from(blue) - 128.0, f32::from(red) - 128.0);
    let level = |value: f32| channel(value / 255.0);

    Color32::from_rgb(
        level(luma + 1.402 * red),
        level(luma - 0.344_136 * blue - 0.714_136 * red),
        level(luma + 1.772 * blue),
    )
}
