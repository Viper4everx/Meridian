//! `meridian-wm`: Meridian's window-management rules.
//!
//! Everything here is plain logic with no graphics: it takes numbers (where
//! the pointer is, how big the screen is, which key was pressed) and returns
//! decisions (where the window goes, which desktop is shown). The compositor,
//! `meridian-comp`, carries those decisions out. Keeping them apart means
//! every rule can be checked with `cargo test` without a screen.

pub mod arrange;
pub mod error;
pub mod geometry;
pub mod gesture;
pub mod layout;
pub mod shortcuts;
pub mod snapping;
pub mod superkey;

pub use error::WmError;
pub use geometry::{Point, Rect, Size};
pub use gesture::{SwipeResult, SwipeTracker};
pub use layout::{DesktopIndex, Edges, Layout, Placement, WindowId, WindowRecord};
pub use shortcuts::{Action, KeyCombo, Mods, Opener, Opens, Shortcuts};
pub use snapping::{DropZone, Side};
pub use superkey::{SuperEvent, SuperKey};
