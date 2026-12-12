//! The studio without threads: every repaint of the page does a small portion of the work.

use mjpeg_vision::Component;

use super::{Exposure, Settings};
use crate::camera::Shot;
use crate::pond::{Picture, Pond, WIDTH, blank};
use crate::sketch::Findings;
use crate::window::RATE;

/// Rows of pixels to paint per portion.
const ROWS: usize = 16;
/// Blocks to search for motion per portion.
const BLOCKS: usize = 4 * WIDTH / 8;
/// Milliseconds of work per repaint. The last portion may exceed it.
const BUDGET: f64 = 12.0;
/// Longest time in seconds that the scene advances per frame. The fish swim at the same
/// speed on slow devices, only with larger steps, but must stay within the search radius.
const MAX_STEP: f32 = 0.15;

/// Produces frames piece by piece.
pub struct Studio {
    /// The scene.
    pond: Pond,
    /// The frame in progress.
    picture: Picture,
    /// Settings for the next frame.
    settings: Settings,
    /// The last compressed frame.
    previous: Option<Component>,
    /// What to do next.
    step: Step,
    /// When the scene last advanced, in milliseconds.
    advanced: f64,
}

/// A portion of work.
enum Step {
    /// Paint some rows, beginning with this pixel.
    Paint(usize),
    /// Compress the picture.
    Compress,
    /// Reconstruct the photo and compare it with the last one.
    Analyse(Box<Shot>),
    /// Search for motion, beginning with this block.
    Search(Component, Exposure, usize),
    /// Wait until the finished frame is taken.
    Rest(Exposure),
}

impl Studio {
    /// Prepares the scene.
    pub fn open() -> Self {
        Self {
            pond: Pond::new(),
            picture: blank(),
            settings: Settings::default(),
            previous: None,
            step: Step::Paint(0),
            advanced: now(),
        }
    }

    /// Works until the time for one repaint is used up or the frame is finished.
    pub fn work(&mut self) {
        let end = now() + BUDGET;

        while !matches!(self.step, Step::Rest(_)) && now() < end {
            self.work_portion();
        }
    }

    /// Does the next portion of work.
    fn work_portion(&mut self) {
        let step = std::mem::replace(&mut self.step, Step::Compress);

        self.step = match step {
            Step::Paint(first) => self.paint(first),
            Step::Compress => {
                self.advance();
                let shot = Shot::take(&self.picture, self.settings.quality);
                Step::Analyse(Box::new(shot))
            }
            Step::Analyse(shot) => {
                let exposure = Exposure {
                    photo: shot.develop(),
                    findings: Findings::new(self.previous.as_ref(), &shot.luma),
                };
                Step::Search(shot.luma, exposure, 0)
            }
            Step::Search(luma, exposure, first) => self.search(luma, exposure, first),
            Step::Rest(exposure) => Step::Rest(exposure),
        };
    }

    /// Lets as much time pass in the scene as outside.
    fn advance(&mut self) {
        let now = now();
        #[expect(clippy::cast_possible_truncation, reason = "a short time")]
        let elapsed = ((now - self.advanced) / 1000.0) as f32;

        self.pond.advance(elapsed.clamp(1.0 / RATE, MAX_STEP));
        self.advanced = now;
    }

    /// Paints some rows.
    fn paint(&mut self, first: usize) -> Step {
        let end = (first + ROWS * WIDTH).min(self.picture.len());
        let pixels = &mut self.picture[first..end];
        self.pond.paint_part(first, pixels, self.settings.noise);

        if end < self.picture.len() {
            Step::Paint(end)
        } else {
            Step::Compress
        }
    }

    /// Searches for motion in some blocks.
    fn search(&mut self, luma: Component, mut exposure: Exposure, first: usize) -> Step {
        let end = first + BLOCKS;
        if let Some(previous) = &self.previous {
            exposure.findings.search(previous, &luma, first..end);
        }

        if end < luma.blocks().len() {
            Step::Search(luma, exposure, end)
        } else {
            self.previous = Some(luma);
            Step::Rest(exposure)
        }
    }

    /// The next frame if it is ready. It was made with slightly older settings.
    pub fn take(&mut self, settings: Settings) -> Option<Exposure> {
        self.settings = settings;

        match std::mem::replace(&mut self.step, Step::Paint(0)) {
            Step::Rest(exposure) => Some(exposure),
            step => {
                self.step = step;
                None
            }
        }
    }
}

/// Milliseconds since the page was opened.
fn now() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .expect("every browser has a clock")
        .now()
}
