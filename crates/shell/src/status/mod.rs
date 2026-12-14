//! Live status for the right side of the bar. Each source is a small
//! background task that sends the bar a message when something changes.

pub mod battery;
pub mod brightness;
pub mod busy;
pub mod clock;
pub mod network;
pub mod radios;
pub mod sound;
