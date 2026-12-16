//! What the bar says in the session's log about its own surface (lot Q-300): asked for before
//! any screen, put on one, configured at a size, its screen gone, closed. When the bar does not
//! show, these lines and the compositor's (`anchored surface parked`, `bar watchdog`) tell where
//! it stopped. Each line is written once per change, with the target `bar`:
//!
//! ```text
//! INFO bar: no output yet: the compositor puts the bar on the main screen once one is lit
//! INFO bar: on output eDP-1
//! INFO bar: surface configured 1264x36 on eDP-1
//! WARN bar: configure 0x36: nothing can be drawn at that size, waiting for another
//! WARN bar: no output: its screen went, the compositor puts the bar on the next one
//! WARN bar: the compositor closed the bar's surface: the bar stops, the session starts it again
//! ```

use std::fmt;

/// The bar's surface as the bar knows it.
#[derive(Debug, Default)]
pub struct Lifecycle {
    output: Option<String>,
    size: Option<(u32, u32)>,
}

/// A line of the log about the surface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    NoOutputYet,
    OnOutput(String),
    OutputGone,
    Configured {
        width: u32,
        height: u32,
        output: Option<String>,
    },
    ZeroConfigure {
        width: u32,
        height: u32,
    },
    Closed,
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoOutputYet => write!(
                f,
                "no output yet: the compositor puts the bar on the main screen once one is lit"
            ),
            Self::OnOutput(name) => write!(f, "on output {name}"),
            Self::OutputGone => write!(
                f,
                "no output: its screen went, the compositor puts the bar on the next one"
            ),
            Self::Configured {
                width,
                height,
                output,
            } => {
                let output = output.as_deref().unwrap_or("an output not named yet");
                write!(f, "surface configured {width}x{height} on {output}")
            }
            Self::ZeroConfigure { width, height } => write!(
                f,
                "configure {width}x{height}: nothing can be drawn at that size, waiting for another"
            ),
            Self::Closed => write!(
                f,
                "the compositor closed the bar's surface: the bar stops, the session starts it again"
            ),
        }
    }
}

impl Note {
    /// Writes the line, a warning when the bar cannot show.
    pub fn log(&self) {
        match self {
            Self::OutputGone | Self::ZeroConfigure { .. } | Self::Closed => {
                tracing::warn!(target: "bar", "{self}");
            }
            _ => tracing::info!(target: "bar", "{self}"),
        }
    }
}

impl Lifecycle {
    /// The surface was created, on the screen `output` if already known.
    pub fn created(&mut self, output: Option<&str>) -> Note {
        self.size = None;
        match output {
            Some(name) => {
                self.output = Some(name.to_owned());
                Note::OnOutput(name.to_owned())
            }
            None => {
                self.output = None;
                Note::NoOutputYet
            }
        }
    }

    /// The screen of the surface is now `output`: a line if it changed.
    pub fn output(&mut self, output: Option<&str>) -> Option<Note> {
        if self.output.as_deref() == output {
            return None;
        }
        self.output = output.map(str::to_owned);
        // On another screen, its first size there is written again.
        self.size = None;
        Some(match output {
            Some(name) => Note::OnOutput(name.to_owned()),
            None => Note::OutputGone,
        })
    }

    /// The surface is configured at `width` × `height` (logical): a line for its first size on
    /// a screen, and for a size of 0. The sizes of the bar's own shape animation (its margins
    /// sliding, lot Q-300b) are not written: they filled the log at every change.
    pub fn configured(&mut self, width: f32, height: f32) -> Option<Note> {
        let size = (
            width.max(0.0).round() as u32,
            height.max(0.0).round() as u32,
        );
        let (width, height) = size;
        if width == 0 || height == 0 {
            if self.size == Some(size) {
                return None;
            }
            self.size = Some(size);
            return Some(Note::ZeroConfigure { width, height });
        }
        let first = self.size.is_none_or(|(w, h)| w == 0 || h == 0);
        self.size = Some(size);
        first.then(|| Note::Configured {
            width,
            height,
            output: self.output.clone(),
        })
    }

    /// The compositor closed the surface.
    pub fn closed(&mut self) -> Note {
        *self = Self::default();
        Note::Closed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_before_any_screen_says_it_waits_then_where_it_is() {
        let mut life = Lifecycle::default();
        let created = life.created(None);
        assert_eq!(
            created.to_string(),
            "no output yet: the compositor puts the bar on the main screen once one is lit"
        );
        let on = life.output(Some("eDP-1")).unwrap();
        assert_eq!(on.to_string(), "on output eDP-1");
        assert_eq!(life.output(Some("eDP-1")), None, "said once");
        let configured = life.configured(1264.0, 36.0).unwrap();
        assert_eq!(
            configured.to_string(),
            "surface configured 1264x36 on eDP-1"
        );
        assert_eq!(life.configured(1264.0, 36.0), None, "said once");
        // The margins sliding: nothing more.
        assert_eq!(life.configured(1270.0, 36.0), None);
        assert_eq!(life.configured(1280.0, 36.0), None);
        // On another screen: its first size there.
        life.output(Some("HDMI-A-1"));
        assert_eq!(
            life.configured(1904.0, 36.0)
                .map(|n| n.to_string())
                .as_deref(),
            Some("surface configured 1904x36 on HDMI-A-1")
        );
    }

    #[test]
    fn a_configure_of_zero_and_a_screen_gone_are_warnings() {
        let mut life = Lifecycle::default();
        life.created(Some("HDMI-A-1"));
        assert_eq!(
            life.configured(0.0, 36.0),
            Some(Note::ZeroConfigure {
                width: 0,
                height: 36
            })
        );
        assert_eq!(life.output(None), Some(Note::OutputGone));
        assert_eq!(
            life.closed().to_string(),
            "the compositor closed the bar's surface: the bar stops, the session starts it again"
        );
    }
}
