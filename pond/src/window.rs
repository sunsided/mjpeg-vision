//! The window: photo and sketch side by side, a draggable line and a small control bar.

use std::time::Duration;

use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, CursorIcon, FontId, Frame, Key, Margin, Painter,
    Rect, RichText, Sense, Slider, Stroke, TextureHandle, TextureOptions, Theme, Ui, vec2,
};

use crate::pond::WIDTH;
use crate::sketch::Sketch;
use crate::stage::Stage;
use crate::studio::{Settings, Studio};

/// Frames per second of the simulated camera.
pub const RATE: f32 = 20.0;
/// Seconds until the line has moved to the middle after the start.
const OPENING: f32 = 2.2;
/// Blocks per row of the brightness component.
const BLOCKS_WIDE: usize = WIDTH / 8;
/// Width in points below which the control bar uses two rows.
const NARROW: f32 = 920.0;

/// Text and the dividing line.
const PAPER: Color32 = Color32::from_rgb(0xf4, 0xea, 0xd8);
/// Secondary text.
const REED: Color32 = Color32::from_rgb(0x9d, 0xb8, 0xae);
/// The water before the first frame. The web page has the same background.
const DEPTH: Color32 = Color32::from_rgb(0x0b, 0x25, 0x27);
/// Accent of the controls.
const KOI: Color32 = Color32::from_rgb(0xf0, 0x5a, 0x28);

/// State of the window.
pub struct Window {
    /// Produces the frames.
    studio: Studio,
    /// Settings of the camera.
    settings: Settings,
    /// What the coefficients reveal.
    sketch: Sketch,
    /// The compressed photo.
    photo: TextureHandle,
    /// Background of the sketch, one pixel per block.
    wash: TextureHandle,
    /// Position of the dividing line as a fraction of the longer side.
    divider: f32,
    /// Whether there is a picture to show.
    is_exposed: bool,
    /// Progress of the opening from 0 to 1. Ends early once the user touches the line.
    opening: f32,
    /// Seconds since the last camera frame.
    elapsed: f32,
    /// Whether the scene stands still.
    is_paused: bool,
}

impl Window {
    /// Sets up the style and starts the camera.
    pub fn new(context: &Context) -> Self {
        context.set_theme(Theme::Dark);
        context.all_styles_mut(style);

        let blank = || egui::ColorImage::filled([1, 1], DEPTH);

        Self {
            studio: Studio::open(),
            settings: Settings::default(),
            sketch: Sketch::default(),
            photo: context.load_texture("photo", blank(), TextureOptions::LINEAR),
            wash: context.load_texture("wash", blank(), TextureOptions::LINEAR),
            divider: 1.0,
            is_exposed: false,
            opening: 0.0,
            elapsed: 0.0,
            is_paused: false,
        }
    }

    /// Shows the next frame if it is ready.
    fn expose(&mut self) {
        if let Some(exposure) = self.studio.take(self.settings) {
            self.sketch
                .absorb(exposure.findings, BLOCKS_WIDE, self.elapsed);
            self.photo.set(exposure.photo, TextureOptions::LINEAR);
            self.wash
                .set(self.sketch.wash(BLOCKS_WIDE), TextureOptions::LINEAR);
            self.elapsed = 0.0;
            self.is_exposed = true;
        }
    }

    /// Lets the time since the last repaint pass.
    fn advance(&mut self, context: &Context) {
        if context.input(|input| input.key_pressed(Key::Space)) {
            self.is_paused = !self.is_paused;
        }
        if self.is_paused {
            return;
        }

        let dt = context.input(|input| input.stable_dt).min(1.0 / RATE);
        self.elapsed += dt;
        self.sketch.drift(dt);
        self.open_curtain(dt);
        self.studio.work();

        if self.elapsed >= 1.0 / RATE {
            self.expose();
        }

        // A browser waits for the display by itself, and a delay would skip every other refresh.
        let delay = if cfg!(target_arch = "wasm32") { 0 } else { 8 };
        context.request_repaint_after(Duration::from_millis(delay));
    }

    /// Slides the line to the middle after the start.
    fn open_curtain(&mut self, dt: f32) {
        if self.is_exposed && self.opening < 1.0 {
            self.opening = (self.opening + dt / OPENING).min(1.0);
            self.divider = 0.5 + 0.5 * (1.0 - self.opening).powi(3);
        }
    }

    /// Draws photo, sketch and the line between them.
    fn canvas(&mut self, ui: &mut Ui) {
        let stage = Stage::new(ui.max_rect());
        let (photo, sketch) = stage.split(self.divider);

        let painter = ui.painter().with_clip_rect(photo);
        stage.draw(&painter, &self.photo);
        caption(&painter, photo, Align2::LEFT_TOP, "camera");

        let painter = ui.painter().with_clip_rect(sketch);
        let corner = if stage.is_portrait {
            Align2::LEFT_TOP
        } else {
            Align2::RIGHT_TOP
        };
        stage.draw(&painter, &self.wash);
        self.sketch.draw(&painter, &stage, BLOCKS_WIDE);
        caption(&painter, sketch, corner, "coefficients");

        self.handle(ui, &stage, sketch);
    }

    /// Draws the line at the border of the sketch and lets the user drag it.
    fn handle(&mut self, ui: &Ui, stage: &Stage, sketch: Rect) {
        let end = if stage.is_portrait {
            sketch.right_top()
        } else {
            sketch.left_bottom()
        };
        let line = Rect::from_two_pos(sketch.left_top(), end);
        let cursor = if stage.is_portrait {
            CursorIcon::ResizeVertical
        } else {
            CursorIcon::ResizeHorizontal
        };
        // Wide enough for a finger.
        let response = ui
            .interact(
                line.expand(22.0),
                ui.scope_id().with("divider"),
                Sense::drag(),
            )
            .on_hover_and_drag_cursor(cursor);

        if response.dragged() {
            self.opening = 1.0;
            let shift = stage.along(response.drag_delta());
            self.divider = (self.divider + shift).clamp(0.02, 0.98);
        }

        let is_active = response.hovered() || response.dragged();
        let emphasis = ui.ctx().animate_bool(response.id, is_active);
        draw_grip(ui.painter(), line, emphasis);
    }

    /// Draws the control bar over the lower edge of the picture.
    fn controls(&mut self, context: &Context) {
        let is_narrow = context.content_rect().width() < NARROW;

        egui::Area::new(egui::Id::unique("controls"))
            .anchor(Align2::CENTER_BOTTOM, [0.0, -18.0])
            .show(context, |ui| {
                Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(6, 20, 22, 225))
                    .corner_radius(CornerRadius::same(16))
                    .inner_margin(Margin::symmetric(if is_narrow { 14 } else { 22 }, 12))
                    .show(ui, |ui| {
                        if is_narrow {
                            ui.spacing_mut().item_spacing.y = 10.0;
                            ui.horizontal(|ui| self.sliders(ui, 78.0));
                            ui.horizontal(|ui| self.numbers(ui, 6.0));
                        } else {
                            ui.horizontal(|ui| {
                                self.sliders(ui, 110.0);
                                ui.add_space(10.0);
                                self.numbers(ui, 12.0);
                            });
                        }
                    });
            });
    }

    /// The settings of the camera.
    fn sliders(&mut self, ui: &mut Ui, width: f32) {
        ui.spacing_mut().slider_width = width;

        ui.label(RichText::new("Quality").color(REED));
        ui.add(Slider::new(&mut self.settings.quality, 1..=100));
        ui.label(RichText::new("Noise").color(REED));
        ui.add(Slider::new(&mut self.settings.noise, 0.0..=8.0).fixed_decimals(1));
    }

    /// What the analysis found in the last frame.
    fn numbers(&self, ui: &mut Ui, spacing: f32) {
        ui.spacing_mut().item_spacing.x = spacing;
        let tally = self.sketch.tally;

        number(
            ui,
            format!("{:.0} %", 100.0 * tally.identical),
            "identical",
            PAPER,
        );
        number(
            ui,
            format!("{:.1} %", 100.0 * tally.changed),
            "changed",
            PAPER,
        );
        number(ui, tally.moving.to_string(), "moving", KOI);
    }
}

impl eframe::App for Window {
    fn logic(&mut self, context: &Context, _frame: &mut eframe::Frame) {
        self.advance(context);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::no_frame().show(ui, |ui| self.canvas(ui));
        self.controls(ui.ctx());
    }
}

/// Adapts the widgets to the colours of the pond.
fn style(style: &mut egui::Style) {
    let visuals = &mut style.visuals;

    visuals.override_text_color = Some(PAPER);
    visuals.selection.bg_fill = KOI;
    visuals.slider_trailing_fill = true;

    let widgets = &mut visuals.widgets;
    for widget in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
    ] {
        widget.bg_fill = Color32::from_rgb(0x1d, 0x3d, 0x3d);
        widget.weak_bg_fill = Color32::from_rgb(0x14, 0x2e, 0x2f);
        widget.fg_stroke.color = PAPER;
    }
}

/// Draws the dividing line with a round grip. `line` is a rectangle without width or height,
/// and `emphasis` runs from 0 to 1 while the pointer is near.
fn draw_grip(painter: &Painter, line: Rect, emphasis: f32) {
    let ends = [line.left_top(), line.right_bottom()];
    let centre = line.center();
    // Directions across and along the line.
    let (across, along) = if line.width() > line.height() {
        (vec2(0.0, 1.0), vec2(1.0, 0.0))
    } else {
        (vec2(1.0, 0.0), vec2(0.0, 1.0))
    };

    painter.line_segment(ends, Stroke::new(1.5 + emphasis, PAPER));
    painter.circle_filled(centre, 14.0 + 3.0 * emphasis, PAPER);

    let ink = Stroke::new(2.0, Color32::from_rgb(0x12, 0x2b, 0x2c));
    for side in [-1.0, 1.0] {
        let tip = centre + across * side * (7.0 + 2.0 * emphasis);
        let back = across * -side * 4.0;
        painter.line_segment([tip, tip + back + along * 4.0], ink);
        painter.line_segment([tip, tip + back - along * 4.0], ink);
    }
}

/// Names one side of the picture in its upper corner.
fn caption(painter: &Painter, side: Rect, corner: Align2, text: &str) {
    let margin = if side.width() < 500.0 {
        vec2(18.0, 16.0)
    } else {
        vec2(26.0, 20.0)
    };
    let position = corner.pos_in_rect(&side.shrink2(margin));
    let font = FontId::proportional(22.0);

    let shadow = Color32::from_black_alpha(150);
    painter.text(
        position + vec2(0.0, 1.5),
        corner,
        text,
        font.clone(),
        shadow,
    );
    painter.text(position, corner, text, font, PAPER);
}

/// Shows a number with its meaning next to it. The width is fixed, so nothing jumps.
fn number(ui: &mut Ui, value: String, meaning: &str, color: Color32) {
    let size = vec2(44.0, ui.available_height());
    let layout = egui::Layout::right_to_left(egui::Align::Center);

    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.set_min_width(size.x);
        ui.label(RichText::new(value).color(color).strong());
    });
    ui.label(RichText::new(meaning).color(REED));
}
