//! When a picture really came to the screen (`wp_presentation`, lot Q-331).
//!
//! A player or a game that asks for it is told the time of the vertical blank that showed its
//! picture, the time between two of them, and whether its buffer went to the screen without a
//! copy. It paces its next pictures, and its sound, on that.
//!
//! - What a frame shows is collected as the frame is queued ([`State::take_presentation`]) and
//!   answered at its vertical blank, with the kernel's own timestamp.
//! - A surface the frame did not draw (covered, minimized, on another workspace) keeps its
//!   question: its next picture replaces it, and smithay then answers « discarded ».
//! - A frame dropped before its blank (a console switch, a screen unplugged) answers
//!   « discarded » too, when its [`OutputPresentationFeedback`] goes.

use std::time::{Duration, SystemTime};

use smithay::{
    backend::{
        drm::{DrmEventMetadata, DrmEventTime},
        renderer::element::RenderElementStates,
    },
    delegate_presentation,
    desktop::{
        layer_map_for_output,
        utils::{
            OutputPresentationFeedback, surface_presentation_feedback_flags_from_states,
            take_presentation_feedback_surface_tree,
        },
    },
    output::Output,
    reexports::{
        drm::control::{self, ModeFlags},
        wayland_protocols::wp::presentation_time::server::wp_presentation_feedback::Kind,
        wayland_server::{DisplayHandle, protocol::wl_surface::WlSurface},
    },
    utils::{Clock, Monotonic, Time},
    wayland::presentation::{PresentationState, Refresh},
};

use crate::State;

/// The global, on the monotonic clock: the one the kernel stamps the vertical blanks with.
pub(crate) fn create_global(dh: &DisplayHandle) -> PresentationState {
    PresentationState::new::<State>(dh, Clock::<Monotonic>::new().id() as u32)
}

/// The exact time between two vertical blanks: 59.94 Hz is not 60, and a player drifts on the
/// difference. `None` for a mode without timings.
pub(crate) fn refresh(mode: control::Mode) -> Option<Duration> {
    let (_, _, htotal) = mode.hsync();
    let (_, _, vtotal) = mode.vsync();
    refresh_of(
        mode.clock(),
        (htotal, vtotal),
        mode.vscan(),
        mode.flags().contains(ModeFlags::INTERLACE),
        mode.flags().contains(ModeFlags::DBLSCAN),
    )
}

/// `clock` in kHz, `total` with the blanking, as the kernel's `drm_mode_vrefresh` counts.
fn refresh_of(
    clock: u32,
    total: (u16, u16),
    vscan: u16,
    interlaced: bool,
    doubled: bool,
) -> Option<Duration> {
    let mut pixels = u64::from(total.0) * u64::from(total.1);
    let mut clock = u64::from(clock);
    if interlaced {
        clock *= 2;
    }
    if doubled {
        pixels *= 2;
    }
    pixels *= u64::from(vscan.max(1));
    let nanos = (pixels * 1_000_000).checked_div(clock)?;
    (nanos > 0).then(|| Duration::from_nanos(nanos))
}

/// When a vertical blank happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Blank {
    time: Duration,
    sequence: u64,
    flags: Kind,
}

impl Blank {
    /// The kernel's timestamp of a page flip. A driver that gives none (zero, or another clock)
    /// gets the time the event was read, and the client is not told it comes from the hardware.
    pub(crate) fn of(metadata: Option<&DrmEventMetadata>) -> Self {
        let now = Duration::from(Clock::<Monotonic>::new().now());
        let sequence = metadata.map_or(0, |m| u64::from(m.sequence));
        match metadata.map(|m| m.time) {
            Some(DrmEventTime::Monotonic(time)) if !time.is_zero() => Self {
                time,
                sequence,
                flags: Kind::Vsync | Kind::HwClock | Kind::HwCompletion,
            },
            Some(DrmEventTime::Realtime(time)) => Self {
                // As long ago on the other clock.
                time: now
                    .saturating_sub(SystemTime::now().duration_since(time).unwrap_or_default()),
                sequence,
                flags: Kind::Vsync | Kind::HwCompletion,
            },
            _ => Self {
                time: now,
                sequence,
                flags: Kind::Vsync | Kind::HwCompletion,
            },
        }
    }

    /// Without a vertical blank of ours: a frame of the host window, a virtual screen, or a
    /// picture that changed nothing on the screen.
    pub(crate) fn estimated() -> Self {
        Self {
            time: Clock::<Monotonic>::new().now().into(),
            sequence: 0,
            flags: Kind::empty(),
        }
    }
}

/// Answers the clients whose picture `blank` showed.
pub(crate) fn presented(
    feedback: &mut OutputPresentationFeedback,
    blank: Blank,
    refresh: Option<Duration>,
) {
    let refresh = refresh.map_or(Refresh::Unknown, Refresh::fixed);
    feedback.presented::<Time<Monotonic>, Monotonic>(
        blank.time.into(),
        refresh,
        blank.sequence,
        blank.flags,
    );
}

impl State {
    /// The questions of the surfaces a frame of `output` shows. `states`: what the frame did
    /// with each surface; `None` when nothing tells (host window, virtual screen), and every
    /// surface in view then counts.
    pub(crate) fn take_presentation(
        &self,
        output: &Output,
        states: Option<&RenderElementStates>,
    ) -> OutputPresentationFeedback {
        let now = self.now();
        let mut feedback = OutputPresentationFeedback::new(output);
        let on_screen = |surface: &WlSurface| {
            states
                .is_none_or(|states| states.element_was_presented(surface))
                .then(|| output.clone())
        };
        let flags = |surface: &WlSurface| {
            states.map_or(Kind::empty(), |states| {
                surface_presentation_feedback_flags_from_states(surface, states)
            })
        };
        for window in self.space.elements() {
            if self.window_output(window).as_ref() == Some(output)
                && self.workspace_shift(window, now).is_some()
            {
                window.take_presentation_feedback(
                    &mut feedback,
                    |surface, _| on_screen(surface),
                    |surface, _| flags(surface),
                );
            }
        }
        for layer in layer_map_for_output(output).layers() {
            layer.take_presentation_feedback(
                &mut feedback,
                |surface, _| on_screen(surface),
                |surface, _| flags(surface),
            );
        }
        for surface in self.lock_surfaces_of(output) {
            take_presentation_feedback_surface_tree(
                surface,
                &mut feedback,
                |surface, _| on_screen(surface),
                |surface, _| flags(surface),
            );
        }
        feedback
    }

    /// Answers at once for everything in view on `output`, where no vertical blank is known.
    pub(crate) fn present_now(&self, output: &Output) {
        let refresh = output
            .current_mode()
            .and_then(|mode| u64::try_from(mode.refresh).ok())
            .and_then(|millihertz| 1_000_000_000_000_u64.checked_div(millihertz))
            .map(Duration::from_nanos);
        let mut feedback = self.take_presentation(output, None);
        presented(&mut feedback, Blank::estimated(), refresh);
    }
}

delegate_presentation!(State);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refresh_is_exact() {
        // CEA 1920 × 1080 at 60 Hz, then at 59.94 Hz.
        let nanos = |clock| {
            refresh_of(clock, (2200, 1125), 0, false, false)
                .unwrap()
                .as_nanos()
        };
        assert_eq!(nanos(148_500), 16_666_666);
        assert_eq!(nanos(148_352), 16_683_293);
    }

    #[test]
    fn interlaced_and_doubled_modes_count_as_the_kernel_does() {
        let plain = refresh_of(74_250, (2200, 1125), 0, false, false).unwrap();
        let interlaced = refresh_of(74_250, (2200, 1125), 0, true, false).unwrap();
        let doubled = refresh_of(74_250, (2200, 1125), 0, false, true).unwrap();
        assert_eq!(interlaced, plain / 2);
        assert_eq!(doubled, plain * 2);
    }

    #[test]
    fn a_mode_without_timings_has_no_refresh() {
        assert_eq!(refresh_of(0, (2200, 1125), 0, false, false), None);
        assert_eq!(refresh_of(148_500, (0, 0), 0, false, false), None);
    }

    #[test]
    fn the_kernels_timestamp_is_passed_on() {
        let time = Duration::from_millis(1234);
        let blank = Blank::of(Some(&DrmEventMetadata {
            time: DrmEventTime::Monotonic(time),
            sequence: 7,
        }));
        assert_eq!((blank.time, blank.sequence), (time, 7));
        assert!(blank.flags.contains(Kind::HwClock));
    }

    #[test]
    fn a_driver_without_timestamps_claims_no_hardware_clock() {
        let blank = Blank::of(Some(&DrmEventMetadata {
            time: DrmEventTime::Monotonic(Duration::ZERO),
            sequence: 7,
        }));
        assert!(!blank.time.is_zero());
        assert!(!blank.flags.contains(Kind::HwClock));
    }
}
