//! Turns a video file into Motion JPEG the way an embedded camera would emit it.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{self, Read};
use std::ops::Range;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use crate::quality;

/// Most of ffmpeg's error output to keep. A damaged video can produce megabytes.
const MAX_ERROR_BYTES: u64 = 4096;

/// How to produce the clip.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Copy an existing Motion JPEG stream instead of encoding. Ignores everything below
    /// except for `rate`, `start` and `duration`.
    pub pass_through: bool,
    /// Quality on the scale of libjpeg, 1 to 100.
    pub quality: u16,
    /// Width in pixels. The height follows from the aspect ratio.
    pub width: u16,
    /// Frames per second. Only the playback speed if the stream is copied.
    pub rate: u8,
    /// Start of the clip in seconds.
    pub start: f32,
    /// Length of the clip in seconds.
    pub duration: f32,
    /// Keep the vertical chroma resolution (4:2:2), as many cameras do.
    pub full_height_chroma: bool,
    /// Strength of the simulated sensor noise, 0 to 100 on the scale of ffmpeg.
    pub noise: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            pass_through: false,
            quality: 50,
            width: 640,
            rate: 15,
            start: 0.0,
            duration: 20.0,
            full_height_chroma: false,
            noise: 0,
        }
    }
}

impl Settings {
    /// Arguments for ffmpeg that write the clip to standard output.
    fn arguments(&self, video: &Path) -> Vec<OsString> {
        // The prefix keeps ffmpeg from reading the path as a URL or an option.
        let mut input = OsString::from("file:");
        input.push(video);

        let mut arguments: Vec<OsString> =
            ["-v", "error", "-nostdin", "-ss"].map(Into::into).to_vec();
        arguments.extend([self.start.to_string().into(), "-i".into(), input]);
        arguments.extend(["-t".into(), self.duration.to_string().into()]);
        arguments.extend(["-map", "0:v:0"].map(Into::into));
        arguments.extend(self.codec_arguments().into_iter().map(Into::into));
        arguments.extend(["-f", "mjpeg", "pipe:1"].map(Into::into));

        arguments
    }

    /// The part of the arguments that selects filters and the encoder.
    fn codec_arguments(&self) -> Vec<String> {
        if self.pass_through {
            return ["-c:v", "copy"].map(Into::into).to_vec();
        }

        let mut filters = format!("fps={},scale={}:-2", self.rate, self.width);
        if self.noise > 0 {
            let _ = write!(filters, ",noise=alls={}:allf=t:all_seed=1", self.noise);
        }
        let format = if self.full_height_chroma {
            "yuvj422p"
        } else {
            "yuvj420p"
        };

        // ffmpeg multiplies the tables by `q:v / 8`, so 8 passes them through. It forces the
        // DC step to 8.
        let mut arguments = ["-c:v", "mjpeg", "-huffman", "default", "-q:v", "8"]
            .map(String::from)
            .to_vec();
        arguments.extend(["-pix_fmt".into(), format.into(), "-vf".into(), filters]);
        arguments.extend(["-intra_matrix".into(), matrix(quality::luma(self.quality))]);
        arguments.extend([
            "-chroma_intra_matrix".into(),
            matrix(quality::chroma(self.quality)),
        ]);

        arguments
    }
}

/// Formats a quantization table for ffmpeg.
fn matrix(table: [u16; 64]) -> String {
    table.map(|step| step.to_string()).join(",")
}

/// A Motion JPEG stream in memory. Frames are decoded when they are needed.
#[derive(Debug)]
pub struct Clip {
    /// The whole stream.
    bytes: Vec<u8>,
    /// Position of each image in `bytes`. Never empty.
    images: Vec<Range<usize>>,
}

impl Clip {
    /// Indexes a stream. `None` if it contains no image.
    fn new(bytes: Vec<u8>) -> Option<Self> {
        let start = bytes.as_ptr().addr();
        let images: Vec<_> = mjpeg_vision::split(&bytes)
            .map(|image| {
                let offset = image.as_ptr().addr() - start;
                offset..offset + image.len()
            })
            .collect();

        (!images.is_empty()).then_some(Self { bytes, images })
    }

    /// Number of frames, at least 1.
    pub fn len(&self) -> usize {
        self.images.len()
    }

    /// The compressed frame at an index below [`Clip::len`].
    pub fn image(&self, index: usize) -> &[u8] {
        &self.bytes[self.images[index].clone()]
    }
}

/// News from a running conversion. The last message is `Finished` or `Failed`.
#[derive(Debug)]
pub enum Progress {
    /// Bytes received so far.
    Received(usize),
    /// The complete clip.
    Finished(Clip),
    /// Why there is no clip, in words for the user.
    Failed(String),
}

/// Starts a conversion in the background. Dropping the receiver stops it.
pub fn convert(
    video: &Path,
    settings: &Settings,
    wake: impl Fn() + Send + 'static,
) -> Receiver<Progress> {
    let (sender, receiver) = mpsc::channel();
    let arguments = settings.arguments(video);

    thread::spawn(move || {
        let outcome = run(&arguments, &sender, &wake);
        let message = match outcome {
            Ok(clip) => Progress::Finished(clip),
            Err(reason) => Progress::Failed(reason),
        };

        // The receiver is gone if the user has started another conversion.
        let _ = sender.send(message);
        wake();
    });

    receiver
}

/// Runs ffmpeg and collects its output.
fn run(
    arguments: &[OsString],
    sender: &Sender<Progress>,
    wake: &impl Fn(),
) -> Result<Clip, String> {
    let mut child = Command::new("ffmpeg")
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start ffmpeg: {error}"))?;

    let errors = child.stderr.take().expect("stderr is piped");
    let errors = thread::spawn(move || read_errors(errors));
    let received = receive(&mut child, sender, wake);

    // Stops ffmpeg if receiving was cancelled. Otherwise it has exited or is about to.
    if received.is_err() {
        let _ = child.kill();
    }
    let status = child
        .wait()
        .map_err(|error| format!("ffmpeg was lost: {error}"))?;
    let errors = errors.join().unwrap_or_default();
    let bytes = received.map_err(|error| format!("Could not read from ffmpeg: {error}"))?;

    if !status.success() {
        return Err(format!("ffmpeg failed: {}", errors.trim()));
    }

    Clip::new(bytes).ok_or_else(|| format!("The output contains no JPEG images. {}", errors.trim()))
}

/// Reads the clip and reports its growth. Fails when nobody listens any more.
fn receive(child: &mut Child, sender: &Sender<Progress>, wake: &impl Fn()) -> io::Result<Vec<u8>> {
    let mut output = child.stdout.take().expect("stdout is piped");
    let mut bytes = Vec::new();

    while output.by_ref().take(1 << 20).read_to_end(&mut bytes)? > 0 {
        sender
            .send(Progress::Received(bytes.len()))
            .map_err(|_| io::Error::other("cancelled"))?;
        wake();
    }

    Ok(bytes)
}

/// Keeps the first errors and drains the rest, so that ffmpeg never blocks on a full pipe.
fn read_errors(mut errors: impl Read) -> String {
    let mut kept = Vec::new();
    let _ = errors.by_ref().take(MAX_ERROR_BYTES).read_to_end(&mut kept);
    let _ = io::copy(&mut errors, &mut io::sink());

    String::from_utf8_lossy(&kept).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Table of the first frame that ffmpeg produces from its test pattern.
    fn encoded_table(settings: &Settings) -> [u16; 64] {
        let output = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=64x64:r=15",
                "-frames:v",
                "1",
            ])
            .args(settings.codec_arguments())
            .args(["-f", "mjpeg", "pipe:1"])
            .output()
            .expect("ffmpeg is installed");
        let clip = Clip::new(output.stdout).expect("one image");

        *mjpeg_vision::Frame::decode(clip.image(0))
            .expect("a valid image")
            .luma()
            .table()
    }

    #[test]
    fn ffmpeg_uses_our_tables_except_for_dc() {
        for (quality, step) in [(50, 99), (25, 198), (90, 20)] {
            let settings = Settings {
                quality,
                width: 64,
                noise: 5,
                ..Settings::default()
            };
            let table = encoded_table(&settings);

            assert_eq!((table[0], table[63]), (8, step), "quality {quality}");
        }
    }

    #[test]
    fn a_missing_file_is_reported() {
        let receiver = convert(
            Path::new("/nonexistent/-video.mp4"),
            &Settings::default(),
            || (),
        );
        let last = receiver.iter().last().expect("a message");

        assert!(matches!(last, Progress::Failed(reason) if reason.contains("No such file")));
    }
}
