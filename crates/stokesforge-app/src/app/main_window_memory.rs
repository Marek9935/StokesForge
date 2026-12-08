//! Memory of the main window's size and maximized state between two launches
//! (#582, F1). The preferences hold it (`main_window`,
//! [`MainWindowGeometry`]); `main.rs` reads it before the window opens
//! (`with_inner_size`, `with_maximized`). While running, a change is handed to
//! the preferences once the window has stayed as it is for [`SETTLE`] (a resize
//! drag is one write, not hundreds), and at exit. The position is not kept:
//! Wayland cannot place a window. eframe's `persistence` feature is not used.
//!
//! The size kept is the one of the window **not maximized**, so that
//! un-maximizing in a later session finds the same window.

use std::time::{Duration, Instant};

use eframe::egui;
use stokesforge_app_state::preferences::MainWindowGeometry;
use stokesforge_app_state::state::Action;

use super::StokesForgeApp;

/// How long the window must stay as it is before the change is written.
const SETTLE: Duration = Duration::from_millis(500);

/// What the root viewport reports this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Seen {
    /// Inner size in points; `None` when the system does not say.
    pub(super) size: Option<[f32; 2]>,
    pub(super) maximized: bool,
}

#[derive(Debug, Default)]
pub(super) struct MainWindowMemory {
    /// What the preferences hold (or were last handed).
    saved: Option<MainWindowGeometry>,
    /// Whether `saved` was read from the preferences yet.
    started: bool,
    /// Size of the window the last time it was not maximized.
    normal_size: Option<[f32; 2]>,
    /// The geometry seen last, for the write at exit.
    latest: Option<MainWindowGeometry>,
    /// A change waiting for the window to settle.
    pending: Option<(MainWindowGeometry, Instant)>,
}

impl MainWindowMemory {
    /// One frame: returns the geometry to write now, if any. `remembered` is
    /// what the preferences hold, read once.
    pub(super) fn step(
        &mut self,
        now: Instant,
        seen: Seen,
        remembered: Option<MainWindowGeometry>,
    ) -> Option<MainWindowGeometry> {
        if !self.started {
            self.started = true;
            self.saved = remembered;
            self.normal_size = remembered.map(|geometry| geometry.size());
        }
        if !seen.maximized {
            if let Some(size) = seen.size {
                self.normal_size = Some([size[0].round(), size[1].round()]);
            }
        }
        let size = self.normal_size.unwrap_or(MainWindowGeometry::DEFAULT_SIZE);
        let current = MainWindowGeometry {
            width: size[0],
            height: size[1],
            maximized: seen.maximized,
        };
        if !current.is_valid() {
            return None;
        }
        self.latest = Some(current);
        // Nothing remembered: the window as it opened is the baseline, so only a
        // change made after it is written (and a window that never changes,
        // a test bench included, never waits to settle nor keeps the root awake).
        let baseline = *self.saved.get_or_insert(current);
        if current == baseline {
            self.pending = None;
            return None;
        }
        match self.pending {
            Some((pending, since)) if pending == current => {
                if now.duration_since(since) >= SETTLE {
                    self.pending = None;
                    self.saved = Some(current);
                    return Some(current);
                }
            }
            _ => self.pending = Some((current, now)),
        }
        None
    }

    /// At exit: the geometry seen last, if it differs from what is kept.
    pub(super) fn at_exit(&mut self) -> Option<MainWindowGeometry> {
        let latest = self.latest?;
        if latest == self.saved.unwrap_or_default() {
            return None;
        }
        self.saved = Some(latest);
        Some(latest)
    }

    /// A change is waiting for the window to settle.
    fn is_waiting(&self) -> bool {
        self.pending.is_some()
    }
}

impl StokesForgeApp {
    /// After the frame is painted: a change of the main window's size or
    /// maximized state is handed to the preferences once it settles.
    pub(super) fn sync_main_window(&mut self, ctx: &egui::Context, actions: &mut Vec<Action>) {
        let seen = ctx.input(|input| {
            let viewport = input.viewport();
            if viewport.minimized == Some(true) || viewport.fullscreen == Some(true) {
                return None;
            }
            // The size of the painted area, never `viewport.inner_rect`: egui
            // fills that one only where the system gives the window's position,
            // which native Wayland never does (the size was never seen there).
            let size = input.viewport_rect().size();
            Some(Seen {
                size: (size.x > 0.0 && size.y > 0.0).then_some([size.x, size.y]),
                maximized: viewport.maximized.unwrap_or(false),
            })
        });
        let Some(seen) = seen else {
            return;
        };
        let remembered = self.state.main_window();
        if let Some(geometry) = self
            .main_window_memory
            .step(Instant::now(), seen, remembered)
        {
            actions.push(Action::RememberMainWindow(geometry));
        }
        if self.main_window_memory.is_waiting() {
            ctx.request_repaint_after(SETTLE);
        }
    }

    /// At exit: the last size seen, whatever the debounce had not written yet.
    pub(super) fn flush_main_window(&mut self) {
        if let Some(geometry) = self.main_window_memory.at_exit() {
            self.state.dispatch(Action::RememberMainWindow(geometry));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(width: f32, height: f32, maximized: bool) -> Seen {
        Seen {
            size: Some([width, height]),
            maximized,
        }
    }

    #[test]
    fn a_window_as_remembered_writes_nothing() {
        let mut memory = MainWindowMemory::default();
        let now = Instant::now();
        let kept = MainWindowGeometry {
            width: 1500.0,
            height: 900.0,
            maximized: false,
        };
        assert_eq!(
            memory.step(now, seen(1500.0, 900.0, false), Some(kept)),
            None
        );
        assert_eq!(
            memory.step(now + SETTLE * 3, seen(1500.0, 900.0, false), Some(kept)),
            None
        );
        assert_eq!(memory.at_exit(), None);
        // With nothing remembered, the window as it opened writes nothing
        // either, whatever its size (a test bench), and does not wait to settle.
        let mut fresh = MainWindowMemory::default();
        assert_eq!(fresh.step(now, seen(1400.0, 900.0, false), None), None);
        assert!(!fresh.is_waiting());
        assert_eq!(fresh.at_exit(), None);
    }

    #[test]
    fn a_resize_is_written_once_when_the_window_settles() {
        let mut memory = MainWindowMemory::default();
        let now = Instant::now();
        let step = |memory: &mut MainWindowMemory, at: Duration, width: f32| {
            memory.step(now + at, seen(width, 800.0, false), None)
        };
        assert_eq!(step(&mut memory, Duration::ZERO, 1200.0), None);
        // Still moving: the wait starts again.
        assert_eq!(step(&mut memory, SETTLE / 2, 1300.0), None);
        assert_eq!(step(&mut memory, SETTLE, 1400.0), None);
        let written = step(&mut memory, SETTLE * 2, 1400.0).expect("settled");
        assert_eq!((written.width, written.height), (1400.0, 800.0));
        assert!(!written.maximized);
        assert_eq!(step(&mut memory, SETTLE * 3, 1400.0), None, "only once");
    }

    #[test]
    fn maximizing_keeps_the_size_of_the_normal_window() {
        let mut memory = MainWindowMemory::default();
        let now = Instant::now();
        memory.step(now, seen(1300.0, 850.0, false), None);
        // Maximized: the screen's size is reported, the remembered size stays.
        memory.step(now + SETTLE * 2, seen(2560.0, 1400.0, true), None);
        let written = memory
            .step(now + SETTLE * 4, seen(2560.0, 1400.0, true), None)
            .expect("settled");
        assert!(written.maximized);
        assert_eq!((written.width, written.height), (1300.0, 850.0));
    }

    #[test]
    fn the_last_size_is_written_at_exit_even_unsettled() {
        let mut memory = MainWindowMemory::default();
        let now = Instant::now();
        memory.step(now, seen(1100.0, 700.0, false), None);
        memory.step(now, seen(1234.0, 777.0, false), None);
        let written = memory.at_exit().expect("a change was seen");
        assert_eq!((written.width, written.height), (1234.0, 777.0));
        assert_eq!(memory.at_exit(), None);
    }
}
