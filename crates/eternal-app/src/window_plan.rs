//! Where the window goes: one decision, decided once.
//!
//! The same defects kept returning — a window against a screen edge, a window
//! that jumped after appearing, a window that could not be resized — because the
//! rectangle was decided by several things in an order nobody wrote down: the
//! layout's preferred size, the saved geometry, the window manager, the DPI
//! conversion and a startup timer.
//!
//! This module is the one decision. It is pure: it takes the saved facts and the
//! displays that exist now, and answers with a plan. Nothing here knows about
//! Slint, Win32 or the current session, so every rule can be tested without a
//! window — which is the point, because each of the recurring bugs is a case in
//! the tests below.
//!
//! It is not wired into a launch yet: the module is written and tested first, so
//! the rules are settled before anything moves on screen.
#![allow(dead_code)]

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Rect {
    pub fn right(&self) -> i32 {
        self.x.saturating_add(self.width as i32)
    }

    pub fn bottom(&self) -> i32 {
        self.y.saturating_add(self.height as i32)
    }

    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Bring a rectangle inside `area`, moving it by the smallest amount that
    /// does it. A rectangle that is larger than the area is returned unchanged:
    /// aligning it to a corner is what pins a window to the screen edge.
    pub fn clamped(self, area: Rect) -> Rect {
        if self.width > area.width || self.height > area.height {
            return self;
        }
        let max_x = area.right() - self.width as i32;
        let max_y = area.bottom() - self.height as i32;
        Rect {
            x: self.x.clamp(area.x, max_x),
            y: self.y.clamp(area.y, max_y),
            ..self
        }
    }
}

/// One display: its work area (excluding taskbars) and its scale in dpi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// The platform's device name, e.g. `\\.\DISPLAY1`. Survives reboots and
    /// re-ordering, unlike an index.
    pub device: String,
    pub work: Rect,
    /// 96 is 100 %, 144 is 150 %.
    pub dpi: u32,
}

/// What the last session left behind.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    /// The frame rectangle in physical pixels, as it was at `dpi`.
    pub frame: Option<Rect>,
    pub display: Option<String>,
    pub dpi: Option<u32>,
    /// The work area the frame was measured against, so a snapped window can be
    /// recognised as half or a quarter of a screen rather than a pixel count.
    pub work: Option<Rect>,
    pub maximized: bool,
    /// Recorded, but it does not drive the launch: a window that opens minimised
    /// looks like a failed launch.
    pub minimized: bool,
}

/// What to do with the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    /// Maximised on the named display. A maximised window has no rectangle that
    /// belongs to the user, so none is computed.
    Maximize { display: Option<String> },
    /// A normal window at this rectangle.
    Place { frame: Rect },
    /// Nothing usable was saved: the preferred size, centred on the display.
    Default { frame: Rect },
}

/// Decide where the window goes.
///
/// `preferred` and `minimum` are in **logical** pixels: the size the interface
/// would like and the smallest size its content can be shown at, which grows with
/// the operating system's text size. They are scaled by the chosen display's dpi
/// here rather than by the caller, because before the window exists the toolkit
/// reports a scale factor of 1.0 and anything converted with it is wrong.
pub fn plan_restore(
    saved: &Saved,
    monitors: &[Monitor],
    preferred: (u32, u32),
    minimum: (u32, u32),
) -> Plan {
    let Some(primary) = monitors.first() else {
        // No display information at all: say nothing about a place, and let the
        // platform put the window wherever it would put any window.
        return Plan::Default {
            frame: Rect {
                x: 0,
                y: 0,
                width: preferred.0.max(1),
                height: preferred.1.max(1),
            },
        };
    };

    let monitor = choose_monitor(saved, monitors).unwrap_or(primary);
    let scale = monitor.dpi as f64 / 96.0;
    let preferred = scale_size(preferred, scale);
    let minimum = scale_size(minimum, scale);

    if saved.maximized {
        return Plan::Maximize {
            display: Some(monitor.device.clone()),
        };
    }

    let Some(frame) = saved.frame else {
        return Plan::Default {
            frame: centred(preferred, minimum, monitor),
        };
    };

    // A window that was half or a quarter of its screen should be half or a
    // quarter of this one. That is decided *before* the dpi conversion and
    // against the work area the frame was measured on, because a snapped frame
    // is a fraction of a screen, not a pixel count: scaling its pixels would
    // turn half a screen into 56 % of one.
    let sized = match saved.work {
        Some(work) if is_snap_shape(frame, work) => proportional(frame, work, monitor.work),
        _ => {
            // Otherwise the frame was measured at `saved.dpi` on the display it
            // belonged to. The offset is converted *relative to that display's
            // work area* and re-based on the chosen one: an absolute coordinate
            // is only meaningful on the display it was measured on, which is the
            // mistake that put a window at the corner of the wrong screen.
            let source_dpi = saved.dpi.unwrap_or(monitor.dpi).max(48);
            let factor = monitor.dpi as f64 / source_dpi as f64;
            let width = ((frame.width as f64 * factor).round() as u32).max(1);
            let height = ((frame.height as f64 * factor).round() as u32).max(1);
            let origin = saved.work;
            let scale_offset = |value: i32, base: Option<i32>, target: i32| match base {
                // Relative to the display the frame was measured on, then
                // re-based on the display it is going to.
                Some(base) => target + ((value - base) as f64 * factor).round() as i32,
                // No display context was saved: the coordinate is already
                // absolute, so it is used as it stands.
                None => value,
            };
            Rect {
                x: scale_offset(frame.x, origin.map(|work| work.x), monitor.work.x),
                y: scale_offset(frame.y, origin.map(|work| work.y), monitor.work.y),
                width,
                height,
            }
        }
    };

    let fitted = fit_size(sized.width, sized.height, minimum, monitor.work);
    let placed = Rect {
        width: fitted.0,
        height: fitted.1,
        ..sized
    };
    Plan::Place {
        frame: placed.clamped(monitor.work),
    }
}

/// The display the window belongs to: by name, then by the saved point, then the
/// first display the platform reported.
fn choose_monitor<'a>(saved: &Saved, monitors: &'a [Monitor]) -> Option<&'a Monitor> {
    if let Some(name) = saved.display.as_deref() {
        if let Some(found) = monitors.iter().find(|m| m.device == name) {
            return Some(found);
        }
    }
    if let Some(frame) = saved.frame {
        let point = (
            frame.x + frame.width as i32 / 2,
            frame.y + frame.height as i32 / 2,
        );
        if let Some(found) = monitors.iter().find(|m| m.work.contains(point.0, point.1)) {
            return Some(found);
        }
    }
    None
}

/// A size that fits the work area and is never smaller than the content allows.
///
/// This is the one place the plan changes a size: a window remembered on a large
/// display must still be usable on a small one, and a window remembered before
/// the operating system's text size grew must still show its content.
fn fit_size(width: u32, height: u32, minimum: (u32, u32), work: Rect) -> (u32, u32) {
    (
        width.max(minimum.0).min(work.width),
        height.max(minimum.1).min(work.height),
    )
}

/// A size in logical pixels, expressed in the physical pixels of a display.
fn scale_size(size: (u32, u32), factor: f64) -> (u32, u32) {
    (
        ((size.0 as f64 * factor).round() as u32).max(1),
        ((size.1 as f64 * factor).round() as u32).max(1),
    )
}

/// The preferred size, centred on the chosen display and fitted to it.
fn centred(preferred: (u32, u32), minimum: (u32, u32), monitor: &Monitor) -> Rect {
    let (width, height) = fit_size(preferred.0, preferred.1, minimum, monitor.work);
    Rect {
        x: monitor.work.x + (monitor.work.width as i32 - width as i32) / 2,
        y: monitor.work.y + (monitor.work.height as i32 - height as i32) / 2,
        width,
        height,
    }
}

/// Whether a rectangle is one of the shapes a window manager snaps to: half the
/// width or half the height of the work area, occupying the whole of the other
/// axis.
fn is_snap_shape(frame: Rect, work: Rect) -> bool {
    // A few pixels of tolerance, because a snapped frame is not always exactly
    // half: the border and the dpi rounding both nudge it.
    let tolerance = 8i32.max(work.width as i32 / 100);
    let half_width = (work.width / 2) as i32;
    let half_height = (work.height / 2) as i32;
    let near = |a: i32, b: i32| (a - b).abs() <= tolerance;
    let full_width = near(frame.width as i32, work.width as i32);
    let full_height = near(frame.height as i32, work.height as i32);
    let half_w = near(frame.width as i32, half_width);
    let half_h = near(frame.height as i32, half_height);
    (half_w && full_height) || (full_width && half_h) || (half_w && half_h)
}

/// Re-express a snapped frame as the same fraction of a different work area.
fn proportional(frame: Rect, old: Rect, new: Rect) -> Rect {
    let width_fraction = frame.width as f64 / old.width.max(1) as f64;
    let height_fraction = frame.height as f64 / old.height.max(1) as f64;
    let x_fraction = (frame.x - old.x) as f64 / old.width.max(1) as f64;
    let y_fraction = (frame.y - old.y) as f64 / old.height.max(1) as f64;
    Rect {
        x: new.x + (x_fraction * new.width as f64).round() as i32,
        y: new.y + (y_fraction * new.height as f64).round() as i32,
        width: ((width_fraction * new.width as f64).round() as u32).max(1),
        height: ((height_fraction * new.height as f64).round() as u32).max(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(device: &str, x: i32, y: i32, w: u32, h: u32, dpi: u32) -> Monitor {
        Monitor {
            device: device.into(),
            work: Rect {
                x,
                y,
                width: w,
                height: h,
            },
            dpi,
        }
    }

    fn primary() -> Monitor {
        monitor(r"\\.\DISPLAY1", 0, 0, 2560, 1400, 144)
    }

    fn secondary() -> Monitor {
        monitor(r"\\.\DISPLAY2", 2560, 0, 1920, 1040, 96)
    }

    fn saved_at(frame: Rect, dpi: u32, work: Rect) -> Saved {
        Saved {
            frame: Some(frame),
            display: Some(r"\\.\DISPLAY1".into()),
            dpi: Some(dpi),
            work: Some(work),
            maximized: false,
            minimized: false,
        }
    }

    #[test]
    fn a_saved_window_keeps_its_rectangle_when_nothing_changed() {
        let frame = Rect {
            x: 514,
            y: 147,
            width: 1120,
            height: 1160,
        };
        let saved = saved_at(frame, 144, primary().work);
        match plan_restore(&saved, &[primary()], (1180, 760), (700, 294)) {
            Plan::Place { frame: planned } => assert_eq!(planned, frame),
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn a_frame_is_converted_between_display_scales() {
        // 740x760 at 150 %, restored on a 100 % display: three quarters the
        // pixels, and the offset scaled with it.
        let frame = Rect {
            x: 300,
            y: 150,
            width: 1110,
            height: 1140,
        };
        let saved = Saved {
            display: Some(r"\\.\DISPLAY2".into()),
            frame: Some(frame),
            dpi: Some(144),
            work: Some(primary().work),
            ..Saved::default()
        };
        match plan_restore(&saved, &[primary(), secondary()], (1180, 760), (700, 294)) {
            Plan::Place { frame: planned } => {
                assert_eq!((planned.width, planned.height), (740, 760));
                assert_eq!((planned.x, planned.y), (2760, 100));
            }
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn a_frame_past_the_edge_is_moved_by_the_smallest_amount() {
        let work = primary().work;
        let frame = Rect {
            x: work.right() - 100,
            y: 40,
            width: 1120,
            height: 900,
        };
        let saved = saved_at(frame, 144, work);
        match plan_restore(&saved, &[primary()], (1180, 760), (700, 294)) {
            Plan::Place { frame: planned } => {
                assert_eq!(planned.right(), work.right(), "the right edge lines up");
                assert_eq!(planned.y, 40, "the vertical place is untouched");
            }
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn a_frame_larger_than_the_work_area_is_shrunk_rather_than_pushed() {
        let work = primary().work;
        let frame = Rect {
            x: 0,
            y: 0,
            width: 4000,
            height: 2000,
        };
        let saved = saved_at(frame, 144, work);
        match plan_restore(&saved, &[primary()], (1180, 760), (700, 294)) {
            Plan::Place { frame: planned } => {
                assert_eq!((planned.width, planned.height), (work.width, work.height));
                assert_eq!((planned.x, planned.y), (work.x, work.y));
            }
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn a_frame_below_the_minimum_is_grown_to_it() {
        // The operating system's text size can raise the content's minimum.
        let work = primary().work;
        let frame = Rect {
            x: 100,
            y: 100,
            width: 400,
            height: 200,
        };
        let saved = saved_at(frame, 144, work);
        match plan_restore(&saved, &[primary()], (1180, 760), (700, 294)) {
            Plan::Place { frame: planned } => {
                assert_eq!((planned.width, planned.height), (1050, 441));
                assert_eq!((planned.x, planned.y), (100, 100));
            }
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn a_snapped_window_stays_the_same_fraction_of_the_screen() {
        // Snapped to the left half of a 1920-wide work area, restored on a
        // 2560-wide one: still half, not 960 px of 2560.
        let old_work = Rect {
            x: 2560,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let frame = Rect {
            x: 2560,
            y: 0,
            width: 960,
            height: 1040,
        };
        let saved = Saved {
            frame: Some(frame),
            display: Some(r"\\.\DISPLAY1".into()),
            dpi: Some(96),
            work: Some(old_work),
            ..Saved::default()
        };
        match plan_restore(&saved, &[primary()], (1180, 760), (700, 294)) {
            Plan::Place { frame: planned } => {
                assert_eq!(planned.width, primary().work.width / 2);
                assert_eq!((planned.x, planned.y), (primary().work.x, primary().work.y));
            }
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn maximised_computes_no_rectangle() {
        let saved = Saved {
            frame: Some(Rect {
                x: 514,
                y: 147,
                width: 1120,
                height: 1160,
            }),
            display: Some(r"\\.\DISPLAY1".into()),
            dpi: Some(144),
            work: Some(primary().work),
            maximized: true,
            minimized: false,
        };
        match plan_restore(&saved, &[primary()], (1180, 760), (700, 294)) {
            Plan::Maximize { display } => assert_eq!(display.as_deref(), Some(r"\\.\DISPLAY1")),
            other => panic!("expected a maximise, got {other:?}"),
        }
    }

    #[test]
    fn a_missing_display_falls_back_to_the_display_at_the_saved_point() {
        let frame = Rect {
            x: 2600,
            y: 100,
            width: 800,
            height: 600,
        };
        let saved = Saved {
            frame: Some(frame),
            display: Some(r"\\.\DISPLAY9".into()),
            dpi: Some(96),
            work: None,
            ..Saved::default()
        };
        // The point is on DISPLAY2, whose work area starts at x = 2560.
        match plan_restore(&saved, &[primary(), secondary()], (1180, 760), (700, 294)) {
            Plan::Place { frame: planned } => assert_eq!(planned.x, 2600),
            other => panic!("expected a place, got {other:?}"),
        }
    }

    #[test]
    fn nothing_saved_means_the_preferred_size_centred() {
        let saved = Saved::default();
        match plan_restore(&saved, &[primary()], (1180, 760), (700, 294)) {
            Plan::Default { frame } => {
                assert_eq!(
                    (frame.width, frame.height),
                    (1770, 1140),
                    "preferred scaled by the display's 144 dpi"
                );
                assert_eq!(frame.x, (2560 - 1770) / 2);
                assert_eq!(frame.y, (1400 - 1140) / 2);
            }
            other => panic!("expected a default, got {other:?}"),
        }
    }

    #[test]
    fn no_display_information_still_produces_a_usable_window() {
        let saved = Saved::default();
        match plan_restore(&saved, &[], (1180, 760), (700, 294)) {
            Plan::Default { frame } => {
                assert_eq!((frame.width, frame.height), (1180, 760));
            }
            other => panic!("expected a default, got {other:?}"),
        }
    }

    #[test]
    fn a_minimised_window_reopens_as_a_normal_one() {
        let frame = Rect {
            x: 200,
            y: 200,
            width: 1120,
            height: 900,
        };
        let saved = Saved {
            minimized: true,
            ..saved_at(frame, 144, primary().work)
        };
        match plan_restore(&saved, &[primary()], (1180, 760), (700, 294)) {
            Plan::Place { frame: planned } => assert_eq!(planned, frame),
            other => panic!("expected a place, got {other:?}"),
        }
    }
}
