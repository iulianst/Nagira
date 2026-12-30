//! What the thread of the worker does: it draws a formula and gives it to Rune.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use rune::ImageCache;

use super::{Drawn, Failure, NEAR_BYTES, Tex};
use crate::math::{Bitmap, Look, engine};

/// A formula that was drawn, on its way to the app.
pub(super) struct Sent {
    /// How much memory its picture takes.
    pub(super) bytes: usize,
    /// `None` if the pictures that wait to be taken left no room for it.
    pub(super) drawn: Option<Drawn>,
    _untaken: Option<Untaken>,
}

impl Sent {
    /// Has a picture of so many `bytes` made, unless those that wait to be taken would take more than `NEAR_BYTES` with
    /// it. The app can be busy for long, and a page can have thousands of formulas.
    pub(super) fn new(
        untaken: &Arc<AtomicUsize>,
        bytes: usize,
        make: impl FnOnce() -> Result<Drawn, Failure>,
    ) -> Result<Self, Failure> {
        let untaken = Untaken::count(untaken, bytes);
        let drawn = untaken.is_some().then(make).transpose()?;
        Ok(Self {
            bytes,
            drawn,
            _untaken: untaken,
        })
    }

    /// Whether Rune has taken the picture, or failed to. If not, it wakes the app when it has.
    pub(super) fn is_ready(&self) -> bool {
        self.drawn
            .as_ref()
            .is_none_or(|drawn| drawn.image.is_ready())
    }

    /// Fails if Rune could not take the picture. Only known once it is ready.
    pub(super) fn checked(self) -> Result<Self, Failure> {
        let image = self.drawn.as_ref().map(|drawn| &drawn.image);
        if image.is_some_and(|image| image.error().is_some()) {
            return Err(Failure::Refused);
        }
        Ok(self)
    }
}

/// Counts the bytes of a picture that waits to be taken, until it is dropped.
struct Untaken {
    total: Arc<AtomicUsize>,
    bytes: usize,
}

impl Untaken {
    fn count(total: &Arc<AtomicUsize>, bytes: usize) -> Option<Self> {
        let sum = total.fetch_add(bytes, Ordering::SeqCst) + bytes;
        let counted = Self {
            total: total.clone(),
            bytes,
        };
        (sum <= NEAR_BYTES).then_some(counted)
    }
}

impl Drop for Untaken {
    fn drop(&mut self) {
        self.total.fetch_sub(self.bytes, Ordering::SeqCst);
    }
}

/// Draws a formula and gives it to Rune. Does not wait until Rune has taken the picture: that is up to the threads that
/// decode the images of the document too, and those can take longer than a formula may.
pub(super) fn draw(
    cache: &ImageCache,
    untaken: &Arc<AtomicUsize>,
    tex: &Tex,
    look: Look,
) -> Result<Sent, Failure> {
    let drawn = if tex.has_places {
        let read = nagira_markdown::tex::Tex::read(&tex.source);
        engine::draw_open(&tex.source, read.as_ref(), tex.is_display, look)
    } else {
        engine::draw(&tex.source, tex.is_display, look).map(|bitmap| (bitmap, None))
    };
    let (bitmap, places) = drawn.map_err(|_| Failure::Refused)?;
    let Bitmap {
        width,
        height,
        rgba,
        size,
    } = bitmap;
    // Each of the smaller copies has a quarter of the pixels of the one before.
    let bytes = rgba.len() + rgba.len() / 3;
    Sent::new(untaken, bytes, || {
        let image = cache.rgba(width, height, rgba);
        Ok(Drawn {
            image,
            size,
            places: places.map(Arc::new),
            bytes,
        })
    })
}
