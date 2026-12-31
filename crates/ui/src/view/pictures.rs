//! Draws the images of the page in place of their alt texts.

use nagira_render::{Image, Link, Row};
use rune::{El, InlineImage, Pixels, el};

use crate::State;
use crate::images::Shown;
use crate::links::{Place, picture_link};
use crate::math::TextAt;
use crate::view::items::INDENT;

/// What it takes to draw images, formulas and diagrams: the state that has them, the zoom, the width of the page's text in
/// points, how many pixels a formula gets for a point, and which text of the page they are in. Also whether a click on a
/// link there follows it, as in Read mode.
#[derive(Clone, Copy)]
pub(crate) struct Pictures<'a> {
    pub(crate) s: &'a State,
    pub(crate) scale: f32,
    pub(crate) width: f32,
    pub(crate) pixels: f32,
    pub(crate) at: TextAt,
    pub(crate) are_links_followed: bool,
}

impl Pictures<'_> {
    /// The same for a part of the page that is `width` points wide.
    pub(crate) fn within(self, width: f32) -> Self {
        Self { width, ..self }
    }

    /// `drawn`, the text of `row`, with its images. A row that is one image alone is that image, and a link if it is in
    /// one.
    pub(crate) fn in_row(self, row: &Row, drawn: El) -> El {
        let indent = row.depth as f32 * INDENT;
        let pictures = self.within(self.width - indent);
        if let [image] = row.images.as_slice()
            && image.range.start == 0
            && image.range.end as usize == row.text.len()
            && let Some(picture) = pictures.alone(image)
        {
            return el()
                .w_full()
                .pl(indent)
                .child(pictures.linked(row, image, picture));
        }
        pictures.in_text(&row.images, drawn)
    }

    /// `drawn`, a text with these images, with those that can be shown.
    pub(crate) fn in_text(self, images: &[Image], drawn: El) -> El {
        images.iter().fold(drawn, |drawn, image| {
            let Some((pixels, [width, height])) = self.sized(image) else {
                return drawn;
            };
            let range = image.range.start as usize..image.range.end as usize;
            let picture = InlineImage::new(pixels, width, height, 0.0).label(image.alt.as_str());
            drawn.inline_image(range, picture)
        })
    }

    /// Whether one of these images can be shown.
    pub(crate) fn has_any(self, images: &[Image]) -> bool {
        images
            .iter()
            .any(|image| self.s.image(&image.dest).is_some())
    }

    /// `picture`, which is all of `row`, as a link if the row is in one.
    fn linked(self, row: &Row, image: &Image, picture: El) -> El {
        let is_around = |link: &Link| {
            link.range.start <= image.range.start && image.range.end <= link.range.end
        };
        let number = row.links.iter().position(is_around);
        match number.filter(|_| self.are_links_followed) {
            Some(number) => {
                let (item, cell) = self.at;
                let place = Place { item, cell, number };
                picture_link(self.s, place, &row.links[number].dest, &image.alt, picture)
            }
            None => picture,
        }
    }

    fn alone(self, image: &Image) -> Option<El> {
        let (pixels, [width, height]) = self.sized(image)?;
        let picture = el()
            .role("image")
            .label(image.alt.as_str())
            .size(width, height)
            .pixels(&pixels);
        Some(picture)
    }

    /// An image, if it can be shown, and its size in points: its own at the zoom, but not wider than there is room.
    fn sized(self, image: &Image) -> Option<(Pixels, [f32; 2])> {
        let (pixels, [width, height]) = match self.s.image(&image.dest)? {
            Shown::Picture(image, size) => (image.pixels().clone(), size),
            Shown::Room(size) => (Pixels::new(), size),
        };
        let zoom = self.scale.min(self.width.max(1.0) / width.max(1.0));
        Some((pixels, [width * zoom, height * zoom]))
    }
}
