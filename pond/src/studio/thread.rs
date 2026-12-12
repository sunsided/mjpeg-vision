//! The studio on a thread of its own.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use super::{Exposure, Settings};
use crate::camera::Shot;
use crate::pond::Pond;
use crate::sketch::Findings;
use crate::window::RATE;

/// Produces frames ahead of time.
pub struct Studio {
    /// Finished frames. The thread works one frame ahead and waits until it is taken.
    exposures: Receiver<Exposure>,
    /// Settings for the next frame.
    settings: Arc<Mutex<Settings>>,
}

impl Studio {
    /// Starts the thread. It ends when the studio is dropped.
    pub fn open() -> Self {
        let (sender, exposures) = mpsc::sync_channel(1);
        let settings = Arc::new(Mutex::new(Settings::default()));
        let shared = Arc::clone(&settings);

        thread::spawn(move || {
            let mut pond = Pond::new();
            let mut previous = None;

            loop {
                let Settings { quality, noise } =
                    *shared.lock().unwrap_or_else(PoisonError::into_inner);
                pond.advance(1.0 / RATE);

                let shot = Shot::take(&pond.paint(noise), quality);
                let mut findings = Findings::new(previous.as_ref(), &shot.luma);
                if let Some(previous) = &previous {
                    findings.search(previous, &shot.luma, 0..shot.luma.blocks().len());
                }

                let exposure = Exposure {
                    photo: shot.develop(),
                    findings,
                };
                previous = Some(shot.luma);

                if sender.send(exposure).is_err() {
                    return;
                }
            }
        });

        Self {
            exposures,
            settings,
        }
    }

    /// Nothing to do, the thread works by itself.
    #[expect(clippy::unused_self, reason = "same interface as in the browser")]
    pub fn work(&self) {}

    /// The next frame if it is ready. It was made with slightly older settings.
    pub fn take(&mut self, settings: Settings) -> Option<Exposure> {
        *self.settings.lock().unwrap_or_else(PoisonError::into_inner) = settings;

        self.exposures.try_recv().ok()
    }
}
