//! `fabric::sys` — narrow OS/compositor output boundary.
//!
//! This is intentionally the only layer that hands a complete pixel buffer
//! to the platform surface. A native implementation may use a GPU or a
//! software compositor behind this trait.

use super::{Extent, WindowError, WindowId};

pub trait SurfaceOutput {
    fn present_rgba(&mut self, window: WindowId, extent: Extent, bytes: &[u8]) -> Result<(), WindowError>;
}

/// Explicit-length surface output. `bytes.len()` is the authoritative size;
/// no sentinel terminator or implicit conversion is involved.
pub fn out<P: SurfaceOutput + ?Sized>(
    platform: &mut P,
    window: WindowId,
    extent: Extent,
    rgba8: &[u8],
) -> Result<(), WindowError> {
    let expected = extent.byte_len()?;
    if rgba8.len() != expected {
        return Err(WindowError::InvalidBufferLength { expected, actual: rgba8.len() });
    }
    platform.present_rgba(window, extent, rgba8)
}
