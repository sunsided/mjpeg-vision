//! The bottom panel: playback and one plot per measure, all over the same frames.

use std::time::Instant;

use eframe::egui::{Id, Sense, Slider, Ui, vec2};
use egui_plot::{Line, Plot, PlotPoints, VLine};

use super::inspector::ui_marker;
use super::{App, Session};
use crate::analysis::Summary;
use crate::convert::{double, index};
use crate::overlay::{BLUE, ORANGE};

/// Height of one plot in points.
const HEIGHT: f32 = 105.0;

/// A named curve and its colour.
type Series = (&'static str, eframe::egui::Color32, fn(&Summary) -> f64);

/// One plot: title and curves with a common unit.
struct Chart {
    /// Title including the unit.
    title: &'static str,
    /// One or two curves.
    series: &'static [Series],
    /// Value that the vertical axis always includes, next to zero.
    top: f64,
}

/// The plots in reading order, two per row.
const CHARTS: [Chart; 4] = [
    Chart {
        title: "Blocks compared with the previous frame, %",
        series: &[
            ("identical", BLUE, |summary| {
                f64::from(summary.identical) * 100.0
            }),
            ("changed", ORANGE, |summary| {
                f64::from(summary.changed) * 100.0
            }),
        ],
        top: 100.0,
    },
    Chart {
        title: "Frame size, kB",
        series: &[("size", BLUE, |summary| double(summary.bytes) / 1000.0)],
        top: 1.0,
    },
    Chart {
        title: "Brightness shift of the whole frame, grey levels",
        series: &[("shift", BLUE, |summary| f64::from(summary.brightness_shift))],
        top: 1.0,
    },
    Chart {
        title: "Fine detail (focus, texture, noise), grey levels²",
        series: &[("detail", BLUE, |summary| f64::from(summary.detail))],
        top: 0.1,
    },
];

impl App {
    /// Draws the panel and handles playback and seeking.
    pub(super) fn timeline(&mut self, ui: &mut Ui) {
        let Some(session) = &mut self.session else {
            ui.weak("The timeline appears here.");
            return;
        };

        let mut target = session.position;
        ui.horizontal(|ui| {
            playback(ui, &mut self.next_frame);

            if ui.button("Previous").clicked() {
                target = target.saturating_sub(1);
            }
            if ui.button("Next").clicked() {
                target += 1;
            }

            ui.spacing_mut().slider_width = (ui.available_width() - 120.0).max(100.0);
            ui.add(Slider::new(&mut target, 0..=session.clip.len() - 1).text("frame"));
        });

        ui.columns(2, |columns| {
            for (position, chart) in CHARTS.iter().enumerate() {
                if let Some(clicked) = draw(&mut columns[position % 2], chart, session) {
                    target = clicked;
                }
            }
        });

        session.seek(ui.ctx(), target);
    }
}

/// Draws the button that starts and stops playback.
fn playback(ui: &mut Ui, next_frame: &mut Option<Instant>) {
    let label = if next_frame.is_some() {
        "Pause"
    } else {
        "Play"
    };

    if ui.button(label).clicked() {
        *next_frame = match next_frame {
            Some(_) => None,
            None => Some(Instant::now()),
        };
    }
}

/// Draws the title and, for more than one curve, the legend. It sits above the plot so that it
/// never hides data.
fn header(ui: &mut Ui, chart: &Chart) {
    ui.horizontal(|ui| {
        ui.small(chart.title);

        if chart.series.len() > 1 {
            for (name, color, _) in chart.series {
                let (mark, _) = ui.allocate_exact_size(vec2(10.0, 3.0), Sense::hover());
                ui.painter().rect_filled(mark, 1.0, *color);
                ui.small(*name);
            }
        }
    });
}

/// Draws one plot. Returns the frame that was clicked.
fn draw(ui: &mut Ui, chart: &Chart, session: &Session) -> Option<usize> {
    header(ui, chart);

    let link = Id::unique("frames");
    let plot = Plot::new(chart.title)
        .height(HEIGHT)
        .include_y(0.0)
        .include_y(chart.top)
        .grid_spacing(12.0..=120.0)
        .y_axis_min_width(34.0)
        .allow_scroll(false)
        .link_axis(link, [true, false])
        .link_cursor(link, [true, false]);

    let response = plot.show(ui, |plot| {
        for (name, color, value) in chart.series {
            let frames = session.summaries.iter().enumerate();
            let points: PlotPoints = frames
                .map(|(frame, summary)| [double(frame), value(summary)])
                .collect();
            plot.line(Line::new(*name, points).color(*color).width(2.0));
        }
        let marker = VLine::new("shown frame", double(session.position));
        plot.vline(marker.color(ui_marker()).allow_hover(false));

        plot.pointer_coordinate().map(|pointer| pointer.x)
    });

    let clicked = response
        .response
        .clicked()
        .then_some(response.inner)
        .flatten()?;

    Some(index(clicked.round()))
}
