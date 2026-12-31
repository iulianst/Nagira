//! The images of the shown document. A row that is built asks for its images here. The first time, that starts the
//! load on a thread of the images' own, and the row is built again when it ends.

mod load;
pub(crate) mod svg;

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use nagira_core::images::{ImageSource, image_source};
use rune::{Image, Waker};

use crate::State;
use load::Loader;

/// How much memory the decoded images can take. Those of the rows in view stay, whatever they take.
const KEPT_BYTES: usize = 128 * 1024 * 1024;

/// How many pixels a side an image can have to share a texture with others. A larger one has its own, which gets to the
/// graphics card in the background.
const SHARED_TEXTURE: u32 = 512;

/// The images of the shown document.
#[derive(Debug, Default)]
pub(crate) struct Images {
    /// What was asked for. Building a row, which leaves the state as it is, asks.
    entries: RefCell<HashMap<ImageSource, Entry>>,
    /// Loads them. `None` until the app has started, so nothing is loaded before there is a window.
    loader: Option<Loader>,
    /// Counts the changes to what the rows show. They are built again after each one.
    pub(crate) revision: u64,
}

#[derive(Debug)]
struct Entry {
    picture: Picture,
    /// How large it is, once that is known.
    size: Option<[f32; 2]>,
    /// The revision in which a row asked for it last.
    used: u64,
}

#[derive(Debug)]
enum Picture {
    Loading,
    Ready(Image),
    /// It was let go to save memory.
    Dropped,
    Failed,
}

/// What a row shows for an image.
#[derive(Clone, Debug)]
pub(crate) enum Shown {
    /// The image, and its size in points.
    Picture(Image, [f32; 2]),
    /// Room for an image of this size, which is loaded again.
    Room([f32; 2]),
}

impl Images {
    /// Starts to load images. `wake` makes the app take what has arrived.
    pub(crate) fn start(&mut self, wake: Waker) {
        self.loader = Some(Loader::new(wake));
        self.revision += 1;
    }

    /// Lets go of every image, and stops the loads under way.
    pub(crate) fn clear(&mut self) {
        self.entries.get_mut().clear();
        self.revision += 1;
        if let Some(loader) = &self.loader {
            loader.stop();
        }
    }

    fn get(&self, source: ImageSource) -> Option<Shown> {
        let loader = self.loader.as_ref()?;
        let mut entries = self.entries.borrow_mut();
        let entry = entries.entry(source.clone()).or_insert(Entry {
            picture: Picture::Dropped,
            size: None,
            used: 0,
        });
        entry.used = self.revision;
        if matches!(entry.picture, Picture::Dropped) {
            entry.picture = Picture::Loading;
            loader.load(source);
        }
        match &entry.picture {
            Picture::Ready(image) => {
                let (width, height) = image.pixels().size();
                // Rune does not start this for an image in a line of text, whose place would stay empty. It is asked
                // here, since before the first frame there is no graphics card to get it.
                if width.max(height) > SHARED_TEXTURE {
                    image.warm();
                }
                Some(Shown::Picture(image.clone(), entry.size?))
            }
            Picture::Loading => entry.size.map(Shown::Room),
            Picture::Dropped | Picture::Failed => None,
        }
    }

    /// Whether an image is asked for that is not taken yet.
    pub(crate) fn is_asking(&self) -> bool {
        let entries = self.entries.borrow();
        let mut entries = entries.values();
        entries.any(|entry| matches!(entry.picture, Picture::Loading))
    }

    /// Takes the images that have arrived. Returns whether the page has to be drawn again.
    pub(crate) fn take_arrived(&mut self) -> bool {
        let Some(loader) = &self.loader else {
            return false;
        };
        let is_drawable = loader.take_drawable();
        let entries = self.entries.get_mut();
        let mut any = false;
        for (source, loaded) in loader.arrived() {
            let Some(entry) = entries.get_mut(&source) else {
                continue;
            };
            entry.size = loaded.as_ref().map(|(_, size)| *size);
            entry.picture = loaded.map_or(Picture::Failed, |(image, _)| Picture::Ready(image));
            any = true;
        }
        if any {
            self.trim(KEPT_BYTES);
            self.revision += 1;
        }
        any || is_drawable
    }

    /// Lets go of images until they take at most `kept` bytes, those that no row has asked for the longest first. The
    /// rows in view have asked in this revision or, if they are not built again yet, in the last.
    fn trim(&mut self, kept: usize) {
        let oldest_in_view = self.revision.saturating_sub(1);
        let entries = self.entries.get_mut();
        let bytes_of = |entry: &Entry| match &entry.picture {
            Picture::Ready(image) => image.decoded_bytes(),
            _ => 0,
        };
        let mut total: usize = entries.values().map(bytes_of).sum();
        let mut unused: Vec<&mut Entry> = entries
            .values_mut()
            .filter(|entry| entry.used < oldest_in_view && bytes_of(entry) > 0)
            .collect();
        unused.sort_by_key(|entry| entry.used);
        for entry in unused {
            if total <= kept {
                break;
            }
            total -= bytes_of(entry);
            entry.picture = Picture::Dropped;
        }
    }
}

impl State {
    /// What to show for the image that the shown document has as `dest`. `None` shows its alt text.
    pub(crate) fn image(&self, dest: &str) -> Option<Shown> {
        let folder = self.shown_path().and_then(Path::parent);
        let source = image_source(dest, folder)?;
        if matches!(source, ImageSource::Web(_)) && !self.settings.web_images {
            return None;
        }
        self.images.get(source)
    }
}

/// Allows the images of documents to come from the web, or not, and saves the choice. The ones that came from there go.
pub(crate) fn set_web_images(s: &mut State, is_on: bool) {
    s.settings.web_images = is_on;
    s.images.clear();
    crate::preferences::save_settings(s);
}

#[cfg(test)]
mod tests;
