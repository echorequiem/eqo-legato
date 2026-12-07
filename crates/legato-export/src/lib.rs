//! # legato-export
//!
//! Kare kare render edilen görüntüleri FFmpeg'e boru (stdin) ile aktarıp
//! MP4 video üretir.

pub mod ffmpeg;
pub mod video;

pub use ffmpeg::VideoFormat;
pub use video::{AudioTrack, ExportError, Progress, Summary, VideoSettings, render_video};
