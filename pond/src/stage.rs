//! Where the frame is on the screen. The camera looks straight down, so the picture has no
//! upper side, and a portrait screen simply shows it turned by a quarter.

use eframe::egui::{Color32, Mesh, Painter, Pos2, Rect, Shape, TextureHandle, Vec2, pos2, vec2};

use crate::convert::float;
use crate::pond::{HEIGHT, WIDTH};

/// Maps pixels of the frame to the screen.
#[derive(Debug, Clone, Copy)]
pub struct Stage {
    /// The visible area, which the frame covers completely.
    pub area: Rect,
    /// Whether the frame is turned by 90 degrees.
    pub is_portrait: bool,
    /// Screen position of the first pixel.
    origin: Pos2,
    /// Screen points per pixel of the frame.
    pub scale: f32,
}

impl Stage {
    /// Fills an area with the frame, without distortion.
    pub fn new(area: Rect) -> Self {
        let is_portrait = area.height() > area.width();
        let frame = vec2(float(WIDTH), float(HEIGHT));
        let turned = if is_portrait { frame.yx() } else { frame };
        let scale = (area.size() / turned).max_elem();
        let covered = Rect::from_center_size(area.center(), turned * scale);

        Self {
            area,
            is_portrait,
            origin: if is_portrait {
                covered.right_top()
            } else {
                covered.left_top()
            },
            scale,
        }
    }

    /// Screen position of a point in the frame.
    pub fn place(&self, point: Pos2) -> Pos2 {
        let offset = point.to_vec2() * self.scale;
        let turned = if self.is_portrait {
            vec2(-offset.y, offset.x)
        } else {
            offset
        };

        self.origin + turned
    }

    /// Splits the area at a fraction of its longer side: the part of the photo and the part
    /// of the sketch.
    pub fn split(&self, fraction: f32) -> (Rect, Rect) {
        let line = self.area.min + self.area.size() * fraction;

        if self.is_portrait {
            self.area.split_top_bottom_at_y(line.y)
        } else {
            self.area.split_left_right_at_x(line.x)
        }
    }

    /// The component of a vector along the longer side of the area, as a fraction of it.
    pub fn along(&self, vector: Vec2) -> f32 {
        let fraction = vector / self.area.size();

        if self.is_portrait {
            fraction.y
        } else {
            fraction.x
        }
    }

    /// Draws a texture over the whole frame.
    pub fn draw(&self, painter: &Painter, texture: &TextureHandle) {
        let (right, bottom) = (float(WIDTH), float(HEIGHT));
        let mut mesh = Mesh::with_texture(texture.id());

        for (u, v) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
            mesh.vertices.push(eframe::egui::epaint::Vertex {
                pos: self.place(pos2(u * right, v * bottom)),
                uv: pos2(u, v),
                color: Color32::WHITE,
            });
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);

        painter.add(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frame_covers_every_screen() {
        for size in [
            vec2(1280.0, 720.0),
            vec2(390.0, 844.0),
            vec2(844.0, 390.0),
            vec2(500.0, 500.0),
        ] {
            let area = Rect::from_min_size(pos2(7.0, 9.0), size);
            let stage = Stage::new(area);
            let first = stage.place(pos2(0.0, 0.0));
            let last = stage.place(pos2(float(WIDTH), float(HEIGHT)));
            let covered = Rect::from_two_pos(first, last).expand(0.01);

            assert!(covered.contains_rect(area), "{size}: {covered}");
        }
    }
}
