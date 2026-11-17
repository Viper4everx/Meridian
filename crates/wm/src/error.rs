//! Things the window-management rules can refuse.

use crate::geometry::Size;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WmError {
    /// Desktops are numbered from 1; this one does not exist.
    #[error("there is no desktop {0}")]
    NoSuchDesktop(u8),

    /// The number of desktops must be between 1 and 9 (blueprint 4.5).
    #[error("{0} desktops is not allowed; choose 1 to 9")]
    BadDesktopCount(u8),

    /// The window id is unknown, for example because it already closed.
    #[error("no such window")]
    NoSuchWindow,

    /// The target space is smaller than the window's minimum size, so the
    /// window is left as it is rather than squeezed (blueprint section 3).
    #[error("the window needs at least {needed:?} but only {available:?} is available")]
    TooSmall { needed: Size, available: Size },
}
