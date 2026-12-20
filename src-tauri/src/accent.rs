//! The Windows accent colour, and the badge colours made from it: the
//! taskbar badge and the count on each chat head use the same pair.

use std::sync::Mutex;

use serde::Serialize;
use tauri::AppHandle;

pub type Rgb = [u8; 3];

/// Used when Windows does not say.
pub const FALLBACK: Rgb = [213, 35, 49];

/// A badge's disc and the colour of its digits.
#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Badge {
    pub background: Rgb,
    pub text: Rgb,
}

/// Relative luminance (WCAG 2) of an sRGB colour.
fn luminance(colour: Rgb) -> f64 {
    let channel = |c: u8| {
        let c = f64::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(colour[0]) + 0.7152 * channel(colour[1]) + 0.0722 * channel(colour[2])
}

/// White or black, whichever reads better on `background`; white on a tie.
pub fn text_on(background: Rgb) -> Rgb {
    let l = luminance(background);
    let white = 1.05 / (l + 0.05);
    let black = (l + 0.05) / 0.05;
    if white >= black {
        [255, 255, 255]
    } else {
        [0, 0, 0]
    }
}

pub fn badge_for(background: Rgb) -> Badge {
    Badge {
        background,
        text: text_on(background),
    }
}

/// An `AccentColor` registry value (0xAABBGGRR) as red, green, blue.
pub fn from_abgr(value: u32) -> Rgb {
    [value as u8, (value >> 8) as u8, (value >> 16) as u8]
}

#[cfg(windows)]
fn from_settings() -> Option<Rgb> {
    use windows::UI::ViewManagement::{UIColorType, UISettings};
    let colour = UISettings::new()
        .ok()?
        .GetColorValue(UIColorType::Accent)
        .ok()?;
    Some([colour.R, colour.G, colour.B])
}

#[cfg(windows)]
fn from_registry() -> Option<Rgb> {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key: Vec<u16> = "Software\\Microsoft\\Windows\\DWM\0"
        .encode_utf16()
        .collect();
    let value: Vec<u16> = "AccentColor\0".encode_utf16().collect();
    let mut data: u32 = 0;
    let mut size = std::mem::size_of::<u32>() as u32;
    // SAFETY: both names are NUL-terminated and `data` has the `size` bytes
    // the call may write.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            &mut data as *mut u32 as *mut core::ffi::c_void,
            &mut size,
        )
    };
    (status == 0).then(|| from_abgr(data))
}

/// The accent colour Windows is set to.
#[cfg(windows)]
pub fn system() -> Rgb {
    from_settings().or_else(from_registry).unwrap_or(FALLBACK)
}

#[cfg(not(windows))]
pub fn system() -> Rgb {
    FALLBACK
}

static CURRENT: Mutex<Option<Badge>> = Mutex::new(None);

/// The badge colours now in use.
pub fn badge() -> Badge {
    let Ok(mut current) = CURRENT.lock() else {
        return badge_for(FALLBACK);
    };
    *current.get_or_insert_with(|| badge_for(system()))
}

/// Reads the accent again; on a change redraws the taskbar badge and tells
/// the chat heads.
pub fn refresh(app: &AppHandle) {
    let next = badge_for(system());
    {
        let Ok(mut current) = CURRENT.lock() else {
            return;
        };
        if *current == Some(next) {
            return;
        }
        let first = current.is_none();
        *current = Some(next);
        if first {
            return;
        }
    }
    crate::notifications::refresh_badge(app);
    crate::inbox::changed(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_are_white_or_black_by_contrast() {
        assert_eq!(text_on([128, 0, 128]), [255, 255, 255]);
        assert_eq!(text_on([213, 35, 49]), [255, 255, 255]);
        assert_eq!(text_on([255, 215, 0]), [0, 0, 0]);
        assert_eq!(text_on([0, 183, 195]), [0, 0, 0]);
        assert_eq!(text_on([128, 128, 128]), [0, 0, 0]);
    }

    #[test]
    fn the_registry_value_is_read_as_abgr() {
        assert_eq!(from_abgr(0xFF_C4_78_00), [0x00, 0x78, 0xC4]);
    }
}
