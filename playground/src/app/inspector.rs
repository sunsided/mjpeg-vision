//! The right panel: everything about the selected block.

use eframe::egui::{Grid, RichText, Ui};
use egui_plot::{Line, Plot, PlotPoints, VLine};
use mjpeg_vision::change::Change;

use super::{App, Session};
use crate::analysis::Moment;
use crate::convert::double;
use crate::overlay::BLUE;

impl App {
    /// Draws the panel.
    pub(super) fn inspector(&mut self, ui: &mut Ui) {
        ui.heading("Block");

        let Some(session) = &mut self.session else {
            return;
        };
        let (Ok(moment), Some(block)) = (&mut session.moment, self.selected) else {
            ui.weak("Click a block in the frame.");
            return;
        };
        if block >= moment.features.len() {
            return;
        }

        measurements(ui, moment, block);
        ui.separator();
        ui.label("Quantized coefficients");
        matrix(ui, "coefficients", &moment.frame.luma().blocks()[block]);
        ui.add_space(8.0);
        ui.label("Quantization steps of this frame");
        matrix(ui, "steps", moment.frame.luma().table());
        ui.add_space(8.0);
        ui.label("Brightness over time, grey levels");
        history(ui, session, block);
    }
}

/// Lists the measured values of a block.
fn measurements(ui: &mut Ui, moment: &Moment, block: usize) {
    let features = &moment.features[block];
    let columns = moment.frame.luma().blocks_wide();
    let change = moment.change.as_ref().map(|change| change.blocks[block]);

    Grid::new("measurements").num_columns(2).show(ui, |ui| {
        let mut row = |name: &str, value: String| {
            ui.weak(name);
            ui.monospace(value);
            ui.end_row();
        };

        row(
            "column, row",
            format!("{}, {}", block % columns, block / columns),
        );
        row("mean", format!("{:.1}", features.mean));
        row("contrast low", format!("{:.2}", features.low.sqrt()));
        row("contrast mid", format!("{:.2}", features.mid.sqrt()));
        row("contrast high", format!("{:.2}", features.high.sqrt()));
        row("coded bits", moment.frame.luma().bits()[block].to_string());
        row("proven change", change.map_or("–".into(), describe_change));
        row(
            "last change",
            change.map_or("–".into(), |_| {
                format!("{} frames ago", moment.age[block])
            }),
        );
    });
}

/// Puts a change into words.
fn describe_change(change: Change) -> String {
    if change.identical {
        return "identical".into();
    }

    format!(
        "{:.2} (structure {:.2})",
        change.total(),
        change.structure()
    )
}

/// Shows 64 values as an 8×8 grid. Zeros are dimmed.
fn matrix<T: Copy + Default + PartialEq + ToString>(ui: &mut Ui, id: &str, values: &[T; 64]) {
    Grid::new(id)
        .num_columns(8)
        .spacing([6.0, 2.0])
        .show(ui, |ui| {
            for row in values.as_chunks::<8>().0 {
                for &value in row {
                    let text = RichText::new(format!("{:>4}", value.to_string())).monospace();
                    ui.label(if value == T::default() {
                        text.weak()
                    } else {
                        text.strong()
                    });
                }
                ui.end_row();
            }
        });
}

/// Plots the mean brightness of a block over the clip.
fn history(ui: &mut Ui, session: &Session, block: usize) {
    let summaries = session.summaries.iter().enumerate();
    let points: PlotPoints = summaries
        .filter_map(|(frame, summary)| Some([double(frame), f64::from(summary.brightness(block)?)]))
        .collect();

    Plot::new("history")
        .height(130.0)
        .allow_scroll(false)
        .show(ui, |plot| {
            plot.line(Line::new("brightness", points).color(BLUE).width(2.0));
            plot.vline(VLine::new("shown frame", double(session.position)).color(ui_marker()));
        });
}

/// Colour of the line that marks the shown frame.
pub(super) fn ui_marker() -> eframe::egui::Color32 {
    eframe::egui::Color32::from_gray(0x9c)
}
