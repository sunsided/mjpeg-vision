//! The window: controls on the left, the frame in the middle, the selected block on the
//! right and the timeline at the bottom.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use eframe::egui::{self, Context, Panel, TextureHandle, Theme, Ui};

use crate::analysis::{self, Moment, Parameters, Player, Summary};
use crate::overlay::Overlay;
use crate::source::{self, Clip, Progress, Settings};

mod controls;
mod inspector;
mod timeline;
mod view;

/// A loaded clip and the position in it.
struct Session {
    /// The compressed frames.
    clip: Arc<Clip>,
    /// Frames per second for playback.
    rate: u8,
    /// Analyses the shown frame.
    player: Player,
    /// Index of the shown frame, below the length of the clip.
    position: usize,
    /// Analysis of the shown frame, or why there is none.
    moment: Result<Moment, mjpeg_vision::Error>,
    /// Time spent on decoding and analysing the shown frame, including a warm-up.
    cost: Duration,
    /// The shown frame in colour.
    texture: Option<TextureHandle>,
    /// Summaries received so far, in order.
    summaries: Vec<Summary>,
    /// Source of the remaining summaries.
    survey: Receiver<Summary>,
}

impl Session {
    /// Opens a clip at its first frame.
    fn new(context: &Context, clip: Clip, rate: u8, parameters: Parameters) -> Self {
        let clip = Arc::new(clip);
        let mut player = Player::new(Arc::clone(&clip), parameters);
        let started = Instant::now();
        let moment = player.show(0);

        Self {
            rate,
            player,
            position: 0,
            cost: started.elapsed(),
            texture: view::upload(context, &moment),
            moment,
            summaries: Vec::new(),
            survey: analysis::survey(Arc::clone(&clip), parameters, waker(context)),
            clip,
        }
    }

    /// Shows another frame.
    fn seek(&mut self, context: &Context, position: usize) {
        let position = position.min(self.clip.len() - 1);
        if position != self.position {
            self.position = position;
            self.refresh(context);
        }
    }

    /// Starts all analysis over with other parameters.
    fn restart(&mut self, context: &Context, parameters: Parameters) {
        self.player = Player::new(Arc::clone(&self.clip), parameters);
        self.summaries.clear();
        self.survey = analysis::survey(Arc::clone(&self.clip), parameters, waker(context));
        self.refresh(context);
    }

    /// Analyses and draws the frame at the current position.
    fn refresh(&mut self, context: &Context) {
        let started = Instant::now();
        self.moment = self.player.show(self.position);
        self.cost = started.elapsed();
        self.texture = view::upload(context, &self.moment);
    }
}

/// State of the window.
pub struct App {
    /// The video to convert.
    video: Option<PathBuf>,
    /// Encoder settings as shown, not necessarily those of the loaded clip.
    settings: Settings,
    /// Analysis settings.
    parameters: Parameters,
    /// What to draw over the frame.
    overlay: Overlay,
    /// Opacity of the overlay, 0 to 1.
    opacity: f32,
    /// Index of the inspected block.
    selected: Option<usize>,
    /// When playback shows the next frame. `None` while paused.
    next_frame: Option<Instant>,
    /// The running conversion.
    conversion: Option<Receiver<Progress>>,
    /// Frames per second of the clip that is being converted.
    rate: u8,
    /// The open file dialog.
    dialog: Option<Receiver<PathBuf>>,
    /// Message for the user, about progress or failure.
    status: String,
    /// The loaded clip.
    session: Option<Session>,
}

impl App {
    /// Creates the window and starts loading `video`.
    pub fn new(context: &Context, video: Option<PathBuf>) -> Self {
        context.set_theme(Theme::Dark);

        let mut app = Self {
            video,
            settings: Settings::default(),
            parameters: Parameters::default(),
            overlay: Overlay::Change,
            opacity: 0.7,
            selected: None,
            next_frame: None,
            conversion: None,
            rate: 0,
            dialog: None,
            status: "Open a video or drop one here.".into(),
            session: None,
        };
        app.convert(context);

        app
    }

    /// Starts converting the current video. Replaces a running conversion.
    fn convert(&mut self, context: &Context) {
        if let Some(video) = &self.video {
            self.status = "Converting…".into();
            self.rate = self.settings.rate;
            self.conversion = Some(source::convert(video, &self.settings, waker(context)));
        }
    }

    /// Opens a file dialog without blocking the window.
    fn open_dialog(&mut self, context: &Context) {
        let (sender, receiver) = mpsc::channel();
        let wake = waker(context);
        self.dialog = Some(receiver);

        thread::spawn(move || {
            if let Some(path) = rfd::FileDialog::new().set_title("Open a video").pick_file() {
                let _ = sender.send(path);
                wake();
            }
        });
    }

    /// Takes over a video from the dialog or from drag and drop.
    fn receive_video(&mut self, context: &Context) {
        let picked = self
            .dialog
            .as_ref()
            .and_then(|dialog| dialog.try_recv().ok());
        let dropped = context.input(|input| {
            let file = input.raw.dropped_files.first()?;
            Some(file.path().to_path_buf())
        });

        if let Some(video) = picked.or(dropped) {
            self.video = Some(video);
            self.convert(context);
        }
    }

    /// Handles news from the conversion.
    fn receive_clip(&mut self, context: &Context) {
        let Some(message) = self
            .conversion
            .as_ref()
            .and_then(|news| news.try_iter().last())
        else {
            return;
        };

        match message {
            Progress::Received(bytes) => {
                self.status = format!("Converting… {} MB", bytes / 1_000_000);
            }
            Progress::Failed(reason) => {
                self.status = reason;
                self.conversion = None;
            }
            Progress::Finished(clip) => {
                self.status = format!("{} frames", clip.len());
                self.conversion = None;
                self.selected = None;
                self.session = Some(Session::new(context, clip, self.rate, self.parameters));
            }
        }
    }

    /// Advances playback when the next frame is due. Stops at the end.
    fn play(&mut self, context: &Context) {
        let (Some(due), Some(session)) = (self.next_frame, &mut self.session) else {
            return;
        };
        let now = Instant::now();
        if now < due {
            context.request_repaint_after(due - now);
            return;
        }

        if session.position + 1 == session.clip.len() {
            self.next_frame = None;
            return;
        }

        session.seek(context, session.position + 1);
        self.next_frame = Some(now + Duration::from_secs(1) / u32::from(session.rate));
        context.request_repaint();
    }
}

impl eframe::App for App {
    fn logic(&mut self, context: &Context, _frame: &mut eframe::Frame) {
        self.receive_video(context);
        self.receive_clip(context);
        self.play(context);

        if let Some(session) = &mut self.session {
            session.summaries.extend(session.survey.try_iter());
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        Panel::left("controls").default_size(270.0).show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| self.controls(ui));
        });
        Panel::bottom("timeline")
            .default_size(290.0)
            .show(ui, |ui| self.timeline(ui));
        Panel::right("inspector")
            .default_size(330.0)
            .min_size(330.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.inspector(ui));
            });
        egui::CentralPanel::default().show(ui, |ui| self.view(ui));
    }
}

/// A callback that repaints the window from another thread.
fn waker(context: &Context) -> impl Fn() + Send + 'static {
    let context = context.clone();

    move || context.request_repaint()
}
