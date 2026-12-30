//! Windows user locale helpers.

#[cfg(windows)]
mod windows_locale {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetUserDefaultLCID() -> u32;
        fn GetLocaleInfoW(locale: u32, locale_type: u32, buffer: *mut u16, length: i32) -> i32;
    }

    // LOCALE_SISO3166CTRYNAME from the Windows locale constants.
    const LOCALE_SISO3166CTRYNAME: u32 = 0x5A;

    /// The user's Windows region country code, such as `CA` or `US`.
    pub fn user_country_code() -> Option<String> {
        let mut buffer = [0u16; 32];
        // SAFETY: `GetUserDefaultLCID` takes no arguments; `GetLocaleInfoW`
        // receives a valid mutable buffer and its exact element count.
        let length = unsafe {
            GetLocaleInfoW(
                GetUserDefaultLCID(),
                LOCALE_SISO3166CTRYNAME,
                buffer.as_mut_ptr(),
                buffer.len() as i32,
            )
        };
        if length <= 0 {
            return None;
        }
        let text = String::from_utf16_lossy(&buffer[..(length as usize).saturating_sub(1)])
            .trim()
            .to_uppercase();
        (text.len() == 2
            && text
                .chars()
                .all(|character| character.is_ascii_alphabetic()))
        .then_some(text)
    }
}

#[cfg(windows)]
pub use windows_locale::user_country_code;

#[cfg(not(windows))]
pub fn user_country_code() -> Option<String> {
    None
}
