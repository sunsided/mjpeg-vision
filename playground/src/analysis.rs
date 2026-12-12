//! Runs the library over a clip: once over everything for the plots, and frame by frame for
//! the view.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;

use mjpeg_vision::change::{self, FrameChange};
use mjpeg_vision::features::{self, Features};
use mjpeg_vision::motion::{self, Motion};
use mjpeg_vision::{Component, Error, Frame};

use crate::convert::float;
use crate::source::Clip;

/// Frames that are analysed before the shown one after a jump, to know what changed recently.
const WARM_UP: usize = 30;

/// Adjustable parameters of the analysis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Parameters {
    /// Proven change in grey levels above which a block counts as changed.
    pub threshold: f32,
}

impl Default for Parameters {
    fn default() -> Self {
        Self { threshold: 1.0 }
    }
}

/// Everything known about one frame.
#[derive(Debug)]
pub struct Moment {
    /// The decoded frame.
    pub frame: Frame,
    /// Description of each block.
    pub features: Vec<Features>,
    /// Difference to the previous frame. `None` for the first one.
    pub change: Option<FrameChange>,
    /// Frames since each block last changed, as far as the observer has seen.
    pub age: Vec<usize>,
    /// Brightness of the previous frame, kept for the motion search.
    previous: Option<Component>,
    /// Motion vectors, once they were asked for.
    motion: Option<Vec<Option<Motion>>>,
}

impl Moment {
    /// Motion of the blocks that changed by more than `threshold`. Computed on first use.
    pub fn motion(&mut self, threshold: f32) -> &[Option<Motion>] {
        self.motion.get_or_insert_with(|| {
            let active = changed(self.change.as_ref(), threshold);
            let motion = self
                .previous
                .as_ref()
                .and_then(|previous| motion::estimate(previous, self.frame.luma(), &active));

            motion.unwrap_or_else(|| vec![None; self.features.len()])
        })
    }
}

/// Which blocks changed by more than `threshold`. Empty without a comparison.
fn changed(change: Option<&FrameChange>, threshold: f32) -> Vec<bool> {
    let blocks = change.map_or(&[][..], |change| &change.blocks);

    blocks
        .iter()
        .map(|block| block.total() > threshold)
        .collect()
}

/// Analyses consecutive frames and remembers what the next one needs.
#[derive(Debug)]
struct Observer {
    /// Settings of the analysis.
    parameters: Parameters,
    /// Brightness of the last frame.
    previous: Option<Component>,
    /// Frames since each block last changed.
    age: Vec<usize>,
}

impl Observer {
    /// Starts without any memory.
    fn new(parameters: Parameters) -> Self {
        Self {
            parameters,
            previous: None,
            age: Vec::new(),
        }
    }

    /// Decodes and analyses the next frame. Damaged frames are skipped without a trace.
    fn observe(&mut self, image: &[u8]) -> Result<Moment, Error> {
        let frame = Frame::decode(image)?;
        let luma = frame.luma();
        let previous = self.previous.replace(luma.clone());
        let change = previous
            .as_ref()
            .and_then(|previous| change::compare(previous, luma));

        self.update_age(change.as_ref(), luma.blocks().len());

        Ok(Moment {
            features: features::describe(luma),
            age: self.age.clone(),
            change,
            previous,
            motion: None,
            frame,
        })
    }

    /// Counts the frames without change for each block. Starts over without a comparison.
    fn update_age(&mut self, change: Option<&FrameChange>, blocks: usize) {
        let changed = changed(change, self.parameters.threshold);
        if changed.len() != self.age.len() || changed.is_empty() {
            self.age = vec![0; blocks];
        }

        for (age, changed) in self.age.iter_mut().zip(changed) {
            *age = if changed { 0 } else { *age + 1 };
        }
    }
}

/// Walks through a clip in any order.
#[derive(Debug)]
pub struct Player {
    /// The clip to show.
    clip: Arc<Clip>,
    /// State after the last shown frame.
    observer: Observer,
    /// Index that `observer` expects next.
    next: usize,
}

impl Player {
    /// Starts in front of the first frame.
    pub fn new(clip: Arc<Clip>, parameters: Parameters) -> Self {
        Self {
            clip,
            observer: Observer::new(parameters),
            next: 0,
        }
    }

    /// Analyses the frame at `index`. Anything but the next frame replays some frames
    /// before it, so that the age of changes is known.
    ///
    /// # Errors
    ///
    /// The reason why the frame cannot be decoded.
    pub fn show(&mut self, index: usize) -> Result<Moment, Error> {
        if index != self.next {
            self.observer = Observer::new(self.observer.parameters);

            for earlier in index.saturating_sub(WARM_UP)..index {
                // A damaged frame in the warm-up only shortens it.
                let _ = self.observer.observe(self.clip.image(earlier));
            }
        }

        self.next = index + 1;
        self.observer.observe(self.clip.image(index))
    }
}

/// Summary of one frame for the plots.
#[derive(Debug, Clone, Default)]
pub struct Summary {
    /// Compressed size in bytes.
    pub bytes: usize,
    /// Share of blocks with exactly the same coefficients as before, 0 to 1.
    pub identical: f32,
    /// Share of blocks with a change above the threshold, 0 to 1.
    pub changed: f32,
    /// Median brightness change of the frame in grey levels.
    pub brightness_shift: f32,
    /// Mean variance in the highest frequencies, in squared grey levels.
    pub detail: f32,
    /// Quantized DC value of each block. Empty for a damaged frame.
    dc: Vec<i16>,
    /// Quantization step of the DC values.
    dc_step: u16,
}

impl Summary {
    /// Summarizes an analysed frame.
    fn new(moment: &Moment, bytes: usize, threshold: f32) -> Self {
        let blocks = float(moment.features.len());
        let change = moment.change.as_ref();
        let identical = change.map_or(0, |change| {
            change.blocks.iter().filter(|block| block.identical).count()
        });
        let changed = changed(change, threshold)
            .iter()
            .filter(|&&changed| changed)
            .count();
        let luma = moment.frame.luma();

        Self {
            bytes,
            identical: float(identical) / blocks,
            changed: float(changed) / blocks,
            brightness_shift: change.map_or(0.0, |change| change.brightness_shift),
            detail: moment
                .features
                .iter()
                .map(|features| features.high)
                .sum::<f32>()
                / blocks,
            dc: luma.blocks().iter().map(|block| block[0]).collect(),
            dc_step: luma.table()[0],
        }
    }

    /// Mean brightness of one block in grey levels, if the frame has it.
    pub fn brightness(&self, block: usize) -> Option<f32> {
        let dc = self.dc.get(block)?;

        Some(f32::from(*dc) * f32::from(self.dc_step) / 8.0 + 128.0)
    }
}

/// Summarizes all frames of a clip in the background, in order. Dropping the receiver
/// stops it. Damaged frames yield a summary with nothing but their size.
pub fn survey(
    clip: Arc<Clip>,
    parameters: Parameters,
    wake: impl Fn() + Send + 'static,
) -> Receiver<Summary> {
    let (sender, receiver) = mpsc::channel();

    thread::spawn(move || {
        let mut observer = Observer::new(parameters);

        for index in 0..clip.len() {
            let image = clip.image(index);
            let summary = match observer.observe(image) {
                Ok(moment) => Summary::new(&moment, image.len(), parameters.threshold),
                Err(_) => Summary {
                    bytes: image.len(),
                    ..Summary::default()
                },
            };

            if sender.send(summary).is_err() {
                return;
            }
            wake();
        }
    });

    receiver
}
