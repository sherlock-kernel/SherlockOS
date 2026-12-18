//! The devices' batteries in the bar (lot PH-02), as iOS's « Batteries » widget: the phone, the
//! earbuds with their left, right and case, the mice, keyboards, controllers and pens, from
//! `system_services::batteries` (UPower, BlueZ, the earbuds' service, the phones' programs).
//! The popup of the earbuds' battery (lot EB-10) lists them all; without earbuds, the lowest
//! device shows there with its glyph. See `docs/batteries.md`.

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
    match kind {
        Kind::Phone | Kind::Tablet | Kind::Watch => Glyph::Phone,
        Kind::Earbuds => Glyph::Earbuds,
        Kind::Headphones | Kind::Headset | Kind::Speaker => Glyph::Headphones,
        Kind::Mouse | Kind::Touchpad | Kind::Pen => Glyph::Mouse,
        Kind::Keyboard | Kind::Remote => Glyph::Keyboard,
        Kind::Gamepad => Glyph::Gamepad,
        Kind::Computer => Glyph::Computer,
        Kind::Other => Glyph::Bluetooth,
    }
}

/// A device as a line of the list: earbuds by part, the rest by their one level.
pub fn row(device: &Device) -> DeviceRow {
    let parts = device
        .levels
        .iter()
        .map(|level| {
            let part = match level.part {
                Part::Main => None,
                Part::Left => Some(LookPart::Left),
                Part::Right => Some(LookPart::Right),
                Part::Case => Some(LookPart::Case),
            };
            (part, level.percent, level.charging)
        })
        .collect();
    DeviceRow {
        glyph: glyph(device.kind),
        name: device.name.clone(),
        parts,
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
