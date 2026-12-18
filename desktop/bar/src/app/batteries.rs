//! The devices' batteries in the bar (lot PH-02), as iOS's « Batteries » widget: the phone, the
//! earbuds with their left, right and case, the mice, keyboards, controllers and pens, from
//! `system_services::batteries` (UPower, BlueZ, the earbuds' service, the phones' programs).
//! The popup of the earbuds' battery (lot EB-10) lists them all; without earbuds, the lowest
//! device shows there with its glyph. See `docs/batteries.md`.

use std::collections::HashMap;
use std::time::Duration;

use iced::futures::stream::{self, BoxStream};
use iced::futures::{FutureExt, StreamExt};
use sherlock_ui::earbuds::{DeviceRow, Part as LookPart};
use sherlock_ui::panels::Glyph;
use system_services::batteries::{self, Device, Kind, Part};

/// Bursts of the sources' signals are read once, this long after the first.
const SETTLE: Duration = Duration::from_millis(300);

/// The glyph of a kind of device.
pub fn glyph(kind: Kind) -> Glyph {
    sherlock_ui::earbuds::glyph_of(kind.id())
}

/// A device as a line of the list: earbuds by part, the rest by their one level.
pub fn row(device: &Device) -> DeviceRow {
    let parts: Vec<(&str, u8, bool)> = device
        .levels
        .iter()
        .map(|l| (l.part.id(), l.percent, l.charging))
        .collect();
    DeviceRow::of(device.kind.id(), &device.name, &parts)
}

/// Where a battery is warned of at most once on its way down (lot PH-03).
pub const WARN_AT: [u8; 2] = [20, 10];
/// Above this, or charging, a battery can be warned of again.
const REARM: u8 = 25;

/// A low battery to warn of: the device's name, the part of earbuds or none, the level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    pub name: String,
    pub part: Option<LookPart>,
    pub level: u8,
}

/// The batteries already warned of, by device and part, with the lowest threshold passed.
#[derive(Debug, Default)]
pub struct Warned(HashMap<(String, Part), u8>);

impl Warned {
    /// What to warn of in `devices`: each battery that went under 20 %, then under 10 %, once
    /// each, never while it charges, nor the case of earbuds.
    pub fn check(&mut self, devices: &[Device]) -> Vec<Warning> {
        let mut warnings = Vec::new();
        let mut seen = Vec::new();
        for device in devices {
            for level in device.levels.iter().filter(|l| l.part != Part::Case) {
                let key = (device.id.clone(), level.part);
                seen.push(key.clone());
                if level.charging || level.percent > REARM {
                    self.0.remove(&key);
                    continue;
                }
                let Some(&threshold) = WARN_AT.iter().rev().find(|t| level.percent <= **t) else {
                    continue;
                };
                if self.0.get(&key).is_some_and(|warned| *warned <= threshold) {
                    continue;
                }
                self.0.insert(key, threshold);
                let part = match level.part {
                    Part::Left => Some(LookPart::Left),
                    Part::Right => Some(LookPart::Right),
                    _ => None,
                };
                warnings.push(Warning {
                    name: device.name.clone(),
                    part,
                    level: level.percent,
                });
            }
        }
        // A device gone and back later starts again.
        self.0.retain(|key, _| seen.contains(key));
        warnings
    }
}

/// Sends the notification of `warning`.
pub async fn notify(warning: Warning) {
    let (title, body) =
        sherlock_ui::earbuds::low_battery(&warning.name, warning.part, warning.level);
    let sent = match crate::bus::session().await {
        Ok(bus) => system_services::notify::send(&bus, "SherlockOS", &title, &body)
            .await
            .map(|_| ())
            .map_err(|p| p.to_string()),
        Err(error) => Err(error.to_string()),
    };
    match sent {
        Ok(()) => tracing::info!(name = %warning.name, level = warning.level, "a battery runs low"),
        Err(error) => tracing::warn!(%error, "the low battery not notified"),
    }
}

/// The device the bar shows without earbuds: the one with the lowest level.
pub fn lowest(devices: &[Device]) -> Option<(Glyph, u8, bool)> {
    devices
        .iter()
        .filter_map(|d| d.lowest().map(|l| (d, l)))
        .min_by_key(|(_, l)| l.percent)
        .map(|(d, l)| (glyph(d.kind), l.percent, d.charging()))
}

/// The devices now, then again at each change of a source.
pub fn watch() -> BoxStream<'static, Vec<Device>> {
    stream::once(async {
        let session = crate::bus::session().await.ok()?;
        let system = system_services::bus::system().await.ok()?;
        Some((system, session))
    })
    .flat_map(|buses| {
        let Some((system, session)) = buses else {
            return stream::empty().boxed();
        };
        let first = {
            let (system, session) = (system.clone(), session.clone());
            stream::once(async move { batteries::read(&system, &session).await })
        };
        let rest = stream::once(async move {
            let changes = match batteries::changes(&system, &session).await {
                Ok(changes) => changes,
                Err(error) => {
                    tracing::warn!(%error, "the devices' batteries not followed");
                    stream::pending().boxed()
                }
            };
            stream::unfold(
                (changes, system, session),
                |(mut changes, system, session)| async move {
                    changes.next().await?;
                    async_io::Timer::after(SETTLE).await;
                    while changes.next().now_or_never().flatten().is_some() {}
                    let devices = batteries::read(&system, &session).await;
                    Some((devices, (changes, system, session)))
                },
            )
        })
        .flatten();
        first.chain(rest).boxed()
    })
    .boxed()
}

#[cfg(test)]
mod tests {
    use system_services::batteries::{Level, Origin};

    use super::*;

    fn device(name: &str, kind: Kind, levels: &[(Part, u8, bool)]) -> Device {
        Device {
            id: name.to_owned(),
            name: name.to_owned(),
            kind,
            levels: levels
                .iter()
                .map(|&(part, percent, charging)| Level {
                    part,
                    percent,
                    charging,
                })
                .collect(),
            origin: Origin::UPower,
            bluez: None,
        }
    }

    #[test]
    fn a_battery_is_warned_of_at_20_then_10_once_each() {
        let mouse = |percent, charging| {
            vec![device(
                "MX",
                Kind::Mouse,
                &[(Part::Main, percent, charging)],
            )]
        };
        let mut warned = Warned::default();
        assert!(warned.check(&mouse(50, false)).is_empty());
        let at20 = warned.check(&mouse(19, false));
        assert_eq!(at20.len(), 1);
        assert_eq!((at20[0].level, at20[0].part), (19, None));
        assert!(warned.check(&mouse(15, false)).is_empty(), "once at 20");
        assert_eq!(warned.check(&mouse(9, false)).len(), 1, "again at 10");
        assert!(warned.check(&mouse(5, false)).is_empty());
        // Charged a little, unplugged: not again before it is above 25.
        assert!(warned.check(&mouse(9, true)).is_empty());
        assert_eq!(
            warned.check(&mouse(8, false)).len(),
            1,
            "re-armed by charging"
        );
        assert!(warned.check(&mouse(22, false)).is_empty());
        // Gone, then back low: warned again.
        assert!(warned.check(&[]).is_empty());
        assert_eq!(warned.check(&mouse(8, false)).len(), 1);
        // At the start already under 10: one warning, not two.
        let mut fresh = Warned::default();
        assert_eq!(fresh.check(&mouse(7, false)).len(), 1);
    }

    #[test]
    fn earbuds_are_warned_of_by_side_never_for_their_case() {
        let pods = device(
            "AirPods",
            Kind::Earbuds,
            &[
                (Part::Left, 18, false),
                (Part::Right, 40, false),
                (Part::Case, 5, false),
            ],
        );
        let warnings = Warned::default().check(&[pods]);
        assert_eq!(
            warnings,
            vec![Warning {
                name: String::from("AirPods"),
                part: Some(LookPart::Left),
                level: 18
            }]
        );
    }

    #[test]
    fn earbuds_by_part_the_others_by_their_level() {
        let pods = device(
            "AirPods",
            Kind::Earbuds,
            &[
                (Part::Left, 82, false),
                (Part::Right, 15, false),
                (Part::Case, 60, true),
            ],
        );
        let line = row(&pods);
        assert_eq!(line.glyph, Glyph::Earbuds);
        assert_eq!(
            line.parts,
            vec![
                (Some(LookPart::Left), 82, false),
                (Some(LookPart::Right), 15, false),
                (Some(LookPart::Case), 60, true),
            ]
        );
        let mouse = device("MX", Kind::Mouse, &[(Part::Main, 40, false)]);
        assert_eq!(row(&mouse).parts, vec![(None, 40, false)]);
        assert_eq!(lowest(&[pods, mouse]), Some((Glyph::Earbuds, 15, true)));
        assert_eq!(lowest(&[]), None);
    }
}
