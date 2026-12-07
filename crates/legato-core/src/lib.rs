//! # legato-core
//!
//! Eqo Legato'nun GPU'dan ve dosya biçimlerinden bağımsız veri modeli.
//! MIDI ve MusicXML ayrıştırıcıları buradaki [`Timeline`] yapısını üretir;
//! render motoru yalnızca bunu okur. Bu crate saf ve yan etkisizdir.

pub mod keyboard;
pub mod timeline;

pub use keyboard::{Key, KeyKind};
pub use timeline::{Note, PedalSpan, Timeline};
