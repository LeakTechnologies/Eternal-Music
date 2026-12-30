use std::time::{Duration, Instant};

/// StandardTableView exposes pointer events, but no double-click callback.
pub struct RowClicks {
    previous: Option<(i32, Instant, f32, f32)>,
    interval: Duration,
    half_width: f32,
    half_height: f32,
}

impl RowClicks {
    pub fn new() -> Self {
        #[cfg(windows)]
        let (milliseconds, width, height) = unsafe {
            use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            (
                GetDoubleClickTime(),
                GetSystemMetrics(SM_CXDOUBLECLK),
                GetSystemMetrics(SM_CYDOUBLECLK),
            )
        };
        #[cfg(not(windows))]
        let (milliseconds, width, height) = (400u32, 4, 4);
        Self {
            previous: None,
            interval: Duration::from_millis(milliseconds.into()),
            half_width: width as f32 / 2.0,
            half_height: height as f32 / 2.0,
        }
    }

    pub fn reset(&mut self) {
        self.previous = None;
    }

    pub fn released(&mut self, row: i32, x: f32, y: f32, now: Instant) -> bool {
        let double = self
            .previous
            .is_some_and(|(previous_row, previous_time, px, py)| {
                row == previous_row
                    && now.duration_since(previous_time) <= self.interval
                    && (x - px).abs() <= self.half_width
                    && (y - py).abs() <= self.half_height
            });
        self.previous = if double { None } else { Some((row, now, x, y)) };
        double
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_requires_a_close_pair_on_the_same_row() {
        let mut clicks = RowClicks {
            previous: None,
            interval: Duration::from_millis(500),
            half_width: 2.0,
            half_height: 2.0,
        };
        let start = Instant::now();
        assert!(!clicks.released(1, 0.0, 0.0, start));
        assert!(!clicks.released(2, 0.0, 0.0, start + Duration::from_millis(10)));
        assert!(!clicks.released(2, 8.0, 0.0, start + Duration::from_millis(20)));
        assert!(!clicks.released(2, 8.0, 0.0, start + Duration::from_millis(600)));
        assert!(clicks.released(2, 8.0, 0.0, start + Duration::from_millis(700)));
        assert!(!clicks.released(2, 8.0, 0.0, start + Duration::from_millis(710)));
        clicks.reset();
        assert!(!clicks.released(2, 8.0, 0.0, start + Duration::from_millis(720)));
    }
}
