//! Which devices cannot use their GPU. Their driver takes the whole process down while the GPU
//! is set up, which the app cannot catch, so they are known by name beforehand.

/// The `ro.hardware` names of the Android chips that crash (known issue 14). The Exynos 8895 is
/// the Galaxy S8 and Note 8 outside North America and China.
const CRASHING: &[&str] = &["samsungexynos8895"];

/// Whether setting up the GPU is known to crash on this device. False where it cannot be told.
#[must_use]
pub fn gpu_crashes() -> bool {
    hardware().is_some_and(|name| crashes_on(&name))
}

fn crashes_on(hardware: &str) -> bool {
    CRASHING.contains(&hardware)
}

/// The system property `ro.hardware`, which names the chip.
#[cfg(target_os = "android")]
#[allow(unsafe_code)]
fn hardware() -> Option<String> {
    let mut value = [0_u8; libc::PROP_VALUE_MAX as usize];
    // SAFETY: the name is a NUL-terminated literal, and the system writes at most
    // PROP_VALUE_MAX bytes, the size of `value`.
    let len =
        unsafe { libc::__system_property_get(c"ro.hardware".as_ptr(), value.as_mut_ptr().cast()) };
    let name = value.get(..usize::try_from(len).ok()?)?;
    String::from_utf8(name.to_vec()).ok()
}

#[cfg(not(target_os = "android"))]
fn hardware() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_chips_known_to_crash_are_refused_the_gpu() {
        assert!(crashes_on("samsungexynos8895"));
        assert!(!crashes_on("samsungexynos9810"));
        assert!(!crashes_on("qcom"));
        assert!(!crashes_on(""));
    }
}
