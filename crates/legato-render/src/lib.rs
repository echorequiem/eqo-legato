//! # legato-render
//!
//! wgpu ile piyano-roll çizimi. Aynı motor hem önizleme penceresinde hem de
//! başsız (ekransız) video çıktısında çalışır.
//!
//! Performans ilkeleri:
//! - Notalar **bir kez** GPU'ya yüklenir; her karede yalnızca küçük bir
//!   "şu anki zaman" bilgisi ve 128 tuşun durumu gönderilir.
//! - Bir karede çizilecek notalar ikili aramayla bulunur ve tek çizim
//!   çağrısıyla (instancing) çizilir.
//! - Render döngüsünde bellek ayırma yapılmaz.

mod bloom;
mod gpu;
pub mod layout;
mod offscreen;
mod overlay;
mod renderer;
mod sparks;
pub mod style;

pub use gpu::Gpu;
pub use offscreen::{FrameReader, PixelFormat};
pub use overlay::title_preview;
pub use renderer::{Renderer, TARGET_FORMAT};
pub use style::Style;

/// Render motorunun hataları.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("uygun bir ekran kartı bulunamadı (DX12 / Vulkan / OpenGL): {0}")]
    NoAdapter(String),
    #[error("ekran kartı başlatılamadı: {0}")]
    Device(String),
    #[error("ekran kartından görüntü okunamadı: {0}")]
    Readback(String),
    #[error("geçersiz çözünürlük {0}×{1} (en fazla {2} piksel)")]
    BadSize(u32, u32, u32),
    #[error("{0}")]
    Asset(String),
}
