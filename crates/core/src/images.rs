//! Where the images of a document are: what the destination in its Markdown means, and the files it names.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::CoreError;
use crate::paths::{before, from_folder, is_file, is_web, own_path, scheme, with_codes};

/// Where an image is.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ImageSource {
    /// At an `http` or `https` address.
    Web(String),
    /// In a file.
    File(PathBuf),
}

/// What `dest` means in a document in `folder`. `None` for what is not an image that can be shown: another kind of
/// address, a path without a folder to start from, and a path to another computer, since following one goes
/// online without being asked, and on Windows sends the user's sign-in.
#[must_use]
pub fn image_source(dest: &str, folder: Option<&Path>) -> Option<ImageSource> {
    let dest = dest.trim();
    match scheme(dest) {
        Some(scheme) if is_web(scheme) => Some(ImageSource::Web(encoded(before(dest, &['#'])))),
        Some(scheme) if !is_file(scheme) => None,
        _ => {
            let path = from_folder(&own_path(dest).ok()?, folder).ok()?;
            Some(ImageSource::File(path))
        }
    }
}

/// `address` with what cannot stand in one, such as spaces and letters with accents, encoded as browsers do.
fn encoded(address: &str) -> String {
    with_codes(address, |_, c| {
        !c.is_ascii_graphic() || "\"<>\\^`{|}".contains(c)
    })
}

/// The bytes of the image in the file at `path`.
///
/// # Errors
///
/// Fails when it is not a file, cannot be read, or has more than `max_bytes`.
pub fn read_image(path: &Path, max_bytes: u64) -> Result<Vec<u8>, CoreError> {
    let read = || {
        // Only a plain file ends: a pipe or a device could keep the reader waiting.
        if !path.metadata()?.is_file() {
            return Err(io::Error::other("not a file"));
        }
        let mut bytes = Vec::new();
        File::open(path)?
            .take(max_bytes + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > max_bytes {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        Ok(bytes)
    };
    read().map_err(|source| CoreError::Read {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(dest: &str) -> Option<ImageSource> {
        image_source(dest, Some(Path::new("docs")))
    }

    fn at(path: &str) -> ImageSource {
        ImageSource::File(Path::new("docs").join(path))
    }

    fn web(address: &str) -> ImageSource {
        ImageSource::Web(address.to_owned())
    }

    #[test]
    fn an_address_is_on_the_web() {
        for address in [
            "https://a.b/c.png?x=1&y=2",
            "http://a.b/c",
            "HTTPS://a.b/%20c",
        ] {
            assert_eq!(of(address), Some(web(address)));
        }
        assert_eq!(of(" https://a.b/c#top"), Some(web("https://a.b/c")));
        assert_eq!(
            of("https://a.b/é c|"),
            Some(web("https://a.b/%C3%A9%20c%7C"))
        );
    }

    #[test]
    fn a_path_starts_from_the_folder_of_the_document() {
        assert_eq!(of("a.png"), Some(at("a.png")));
        assert_eq!(of("../b/a.png"), Some(at("../b/a.png")));
        assert_eq!(of("a%20b%C3%A9.png"), Some(at("a bé.png")));
        assert_eq!(of("a.png?raw=true#dark"), Some(at("a.png")));
        assert_eq!(of("a%23b.png"), Some(at("a#b.png")));
        assert_eq!(of("100%.png"), Some(at("100%.png")));
        assert_eq!(image_source("a.png", None), None);
    }

    #[test]
    fn an_absolute_path_stays() {
        let path = std::env::temp_dir().join("a.png");
        let text = path.to_str().expect("a plain path");
        let found = Some(ImageSource::File(path.clone()));
        assert_eq!(of(text), found);
        assert_eq!(image_source(text, None), found);
        let slashes = text.replace('\\', "/");
        let address = format!("file:///{}", slashes.trim_start_matches('/'));
        assert_eq!(image_source(&address, None), found);
        assert_eq!(
            image_source(&address.replace("///", "//localhost/"), None),
            found
        );
    }

    #[test]
    fn a_path_to_another_computer_is_refused() {
        for dest in [
            r"\\server\share\a.png",
            "//server/share/a.png",
            r"/\server\share\a.png",
            r"\/server/share/a.png",
            "%5C%5Cserver/share/a.png",
            "%2F/server/share/a.png",
            r"\\?\UNC\server\share\a.png",
            r"\%3F%3F\UNC\server\share\a.png",
            r"\\.\pipe\a",
            "file://server/share/a.png",
            "file:////server/share/a.png",
            "file:%5C%5Cserver/a.png",
            "file://localhost//server/a.png",
        ] {
            assert_eq!(of(dest), None, "{dest}");
        }
    }

    #[test]
    fn other_addresses_have_no_image() {
        for dest in [
            "",
            "#top",
            "data:image/png;base64,AA",
            "ftp://a.b/c.png",
            "mailto:a@b",
            "a%00.png",
            "%FF.png",
        ] {
            assert_eq!(of(dest), None, "{dest}");
        }
    }

    #[test]
    fn a_file_is_read_up_to_the_limit() {
        let folder = std::env::temp_dir().join(format!("nagira-images-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        let path = folder.join("a.png");
        std::fs::write(&path, b"12345").expect("a file");
        assert_eq!(read_image(&path, 5).expect("it fits"), b"12345");
        assert!(read_image(&path, 4).is_err());
        assert!(read_image(&folder, 5).is_err());
        assert!(read_image(&folder.join("b.png"), 5).is_err());
        std::fs::remove_dir_all(&folder).expect("the folder goes");
    }
}
