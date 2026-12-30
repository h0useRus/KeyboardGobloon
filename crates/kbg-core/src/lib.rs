//! The typing engine. It sees the keyboard as physical keys ([`Stroke`]), so the word typed last
//! can be shown in any layout, and answers each [`Input`] with [`Command`]s for the platform to
//! carry out. Words typed in the wrong layout are found by the [`Detector`] with the language
//! [`Pack`]s. No OS code here: layouts come in through the [`Layouts`] trait, pack data as bytes.

mod case;
#[cfg(test)]
mod corpus;
mod detect;
mod engine;
#[cfg(test)]
mod eval;
#[cfg(test)]
mod fake;
mod keys;
pub mod lng;
mod pack;
mod replace;
#[cfg(test)]
mod soak;
mod text;
mod timings;
mod translit;
mod typo;

pub use detect::Detector;
pub use engine::{Command, Engine, Input, KeyEvent, Layouts, Modes, next_layout};
pub use kbg_settings::Action;
pub use keys::{Key, LayoutId, Stroke};
pub use pack::{Bytes, Manifest, Pack, PackError};
pub use text::{convert_text, cycle_case};
pub use timings::Timings;
pub use translit::Transliterator;
