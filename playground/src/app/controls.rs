//! The left panel: source, overlay and analysis settings.

use eframe::egui::{self, Rect, Sense, Slider, Ui, pos2, vec2};

use super::App;
use crate::convert::float;
use crate::overlay::{self, Overlay};

impl App {
    /// Draws the panel and applies changes.
    pub(super) fn controls(&mut self, ui: &mut Ui) {
        self.source_controls(ui);
        ui.separator();
        self.overlay_controls(ui);
        ui.separator();
        self.analysis_controls(ui);
    }

    /// File selection and encoder settings.
    fn source_controls(&mut self, ui: &mut Ui) {
        ui.heading("Source");

        if ui.button("Open video…").clicked() {
            self.open_dialog(ui.ctx());
        }
        if let Some(name) = self.video.as_ref().and_then(|video| video.file_name()) {
            ui.add(egui::Label::new(name.to_string_lossy()).truncate());
        }

        let settings = &mut self.settings;
        ui.checkbox(&mut settings.pass_through, "Already Motion JPEG")
            .on_hover_text("Copies the stream of a real camera instead of encoding again");
        ui.add_enabled_ui(!settings.pass_through, |ui| {
            ui.add(Slider::new(&mut settings.quality, 1..=100).text("quality"));
            ui.add(Slider::new(&mut settings.noise, 0..=40).text("sensor noise"))
                .on_hover_text(
                    "Compressed videos repeat static blocks exactly. Real sensors never do.",
                );
            ui.add(
                Slider::new(&mut settings.width, 160..=1920)
                    .step_by(16.0)
                    .text("width"),
            );
            ui.checkbox(&mut settings.full_height_chroma, "4:2:2 chroma");
        });
        ui.add(Slider::new(&mut settings.rate, 1..=60).text("frames/s"))
            .on_hover_text("For a stream that is already Motion JPEG, this is the playback speed");
        ui.add(Slider::new(&mut settings.start, 0.0..=600.0).text("start, s"));
        ui.add(Slider::new(&mut settings.duration, 1.0..=120.0).text("length, s"));

        let convert = egui::Button::new("Convert");
        if ui.add_enabled(self.video.is_some(), convert).clicked() {
            self.convert(ui.ctx());
        }

        ui.horizontal_wrapped(|ui| {
            if self.conversion.is_some() {
                ui.spinner();
            }
            ui.label(&self.status);
        });
    }

    /// Choice, explanation and legend of the overlay.
    fn overlay_controls(&mut self, ui: &mut Ui) {
        ui.heading("Overlay");

        for overlay in Overlay::ALL {
            ui.radio_value(&mut self.overlay, overlay, overlay.name());
        }
        ui.add(Slider::new(&mut self.opacity, 0.0..=1.0).text("opacity"));
        ui.weak(self.overlay.explanation());

        if let Some((low, high)) = self.overlay.scale() {
            legend(ui, &low, &high);
        }
    }

    /// Parameters that restart the analysis.
    fn analysis_controls(&mut self, ui: &mut Ui) {
        ui.heading("Analysis");

        let threshold = Slider::new(&mut self.parameters.threshold, 0.0..=10.0);
        let threshold = ui
            .add(threshold.text("min. change"))
            .on_hover_text("Grey levels that a block must provably change by");

        // Restart once the slider is released, not for every step of the way.
        let is_settled = !threshold.dragged();

        if let Some(session) = &mut self.session {
            if threshold.drag_stopped() || (threshold.changed() && is_settled) {
                session.restart(ui.ctx(), self.parameters);
            }

            ui.weak(format!(
                "Decode and analysis: {:.1} ms",
                session.cost.as_secs_f32() * 1e3
            ))
            .on_hover_text("For the shown frame. A jump adds up to 30 frames of warm-up.");
        }
    }
}

/// Draws the colour scale of the overlay with a label at each end.
fn legend(ui: &mut Ui, low: &str, high: &str) {
    /// Number of colour steps.
    const STEPS: usize = 24;

    let size = vec2(ui.available_width().min(220.0), 10.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let step = rect.width() / float(STEPS);

    for index in 0..STEPS {
        let left = rect.left() + step * float(index);
        let cell = Rect::from_min_size(pos2(left, rect.top()), vec2(step, rect.height()));
        let strength = float(index) / float(STEPS - 1);
        ui.painter().rect_filled(cell, 0.0, overlay::tint(strength));
    }

    ui.horizontal(|ui| {
        ui.set_width(size.x);
        ui.small(low);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.small(high)
        });
    });
}
