//! Conversions (lot A-48): « 5 km en mi », « 72 f to c », « 3,5 go en mo ». A number, its
//! unit, a word that says « into » (`INTO`, in French or English, or an arrow), the unit
//! wanted: the result is copied on Enter, as the calculator's.

use sherlock_ui::launcher::{Glyph, text};

use crate::source::{Action, Hit, Query, Source, Tile};

/// What a unit measures: only units of the same kind convert into each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Length,
    Mass,
    Volume,
    Data,
    Time,
    Speed,
    Temperature,
}

/// A unit: the words that name it, what it measures, and how many of the kind's base unit
/// it is worth (the metre, the kilogram, the litre, the byte, the second, the metre per
/// second). Temperatures go through `to_kelvin` and `from_kelvin`.
struct Unit {
    names: &'static [&'static str],
    /// How it is written in the result.
    symbol: &'static str,
    kind: Kind,
    factor: f64,
}

const UNITS: &[Unit] = &[
    unit(
        &["mm", "millimetre", "millimetres", "millimeter"],
        "mm",
        Kind::Length,
        0.001,
    ),
    unit(
        &["cm", "centimetre", "centimetres", "centimeter"],
        "cm",
        Kind::Length,
        0.01,
    ),
    unit(
        &["m", "metre", "metres", "meter", "meters"],
        "m",
        Kind::Length,
        1.0,
    ),
    unit(
        &["km", "kilometre", "kilometres", "kilometer"],
        "km",
        Kind::Length,
        1000.0,
    ),
    unit(
        &["in", "pouce", "pouces", "inch", "inches", "\""],
        "in",
        Kind::Length,
        0.0254,
    ),
    unit(
        &["ft", "pied", "pieds", "foot", "feet"],
        "ft",
        Kind::Length,
        0.3048,
    ),
    unit(&["yd", "yard", "yards"], "yd", Kind::Length, 0.9144),
    unit(&["mi", "mile", "miles"], "mi", Kind::Length, 1609.344),
    unit(&["mg", "milligramme", "milligram"], "mg", Kind::Mass, 1e-6),
    unit(
        &["g", "gramme", "grammes", "gram", "grams"],
        "g",
        Kind::Mass,
        0.001,
    ),
    unit(
        &["kg", "kilo", "kilos", "kilogramme", "kilogram"],
        "kg",
        Kind::Mass,
        1.0,
    ),
    unit(&["t", "tonne", "tonnes"], "t", Kind::Mass, 1000.0),
    unit(
        &["oz", "once", "onces", "ounce", "ounces"],
        "oz",
        Kind::Mass,
        0.028_349_523_125,
    ),
    unit(
        &["lb", "lbs", "livre", "livres", "pound", "pounds"],
        "lb",
        Kind::Mass,
        0.453_592_37,
    ),
    unit(
        &["ml", "millilitre", "milliliter"],
        "ml",
        Kind::Volume,
        0.001,
    ),
    unit(&["cl", "centilitre"], "cl", Kind::Volume, 0.01),
    unit(
        &["l", "litre", "litres", "liter", "liters"],
        "l",
        Kind::Volume,
        1.0,
    ),
    unit(
        &["gal", "gallon", "gallons"],
        "gal",
        Kind::Volume,
        3.785_411_784,
    ),
    unit(
        &["o", "octet", "octets", "b", "byte", "bytes"],
        "o",
        Kind::Data,
        1.0,
    ),
    unit(&["ko", "kb", "kilooctet"], "ko", Kind::Data, 1e3),
    unit(&["mo", "mb", "megaoctet"], "Mo", Kind::Data, 1e6),
    unit(&["go", "gb", "gigaoctet"], "Go", Kind::Data, 1e9),
    unit(&["to", "tb", "teraoctet"], "To", Kind::Data, 1e12),
    unit(&["kio", "kib"], "Kio", Kind::Data, 1024.0),
    unit(&["mio", "mib"], "Mio", Kind::Data, 1_048_576.0),
    unit(&["gio", "gib"], "Gio", Kind::Data, 1_073_741_824.0),
    unit(&["tio", "tib"], "Tio", Kind::Data, 1_099_511_627_776.0),
    unit(
        &["ms", "milliseconde", "millisecondes"],
        "ms",
        Kind::Time,
        0.001,
    ),
    unit(
        &["s", "seconde", "secondes", "sec", "second", "seconds"],
        "s",
        Kind::Time,
        1.0,
    ),
    unit(&["min", "minute", "minutes"], "min", Kind::Time, 60.0),
    unit(
        &["h", "heure", "heures", "hour", "hours"],
        "h",
        Kind::Time,
        3600.0,
    ),
    unit(
        &["j", "jour", "jours", "d", "day", "days"],
        "j",
        Kind::Time,
        86_400.0,
    ),
    unit(
        &["sem", "semaine", "semaines", "week", "weeks"],
        "sem",
        Kind::Time,
        604_800.0,
    ),
    unit(&["m/s"], "m/s", Kind::Speed, 1.0),
    unit(&["km/h", "kmh"], "km/h", Kind::Speed, 1.0 / 3.6),
    unit(&["mph"], "mph", Kind::Speed, 0.447_04),
    unit(
        &["nd", "noeud", "noeuds", "kn", "knot", "knots"],
        "nd",
        Kind::Speed,
        0.514_444,
    ),
    unit(&["c", "°c", "celsius"], "°C", Kind::Temperature, 0.0),
    unit(&["f", "°f", "fahrenheit"], "°F", Kind::Temperature, 0.0),
    unit(&["k", "kelvin"], "K", Kind::Temperature, 0.0),
];

const fn unit(
    names: &'static [&'static str],
    symbol: &'static str,
    kind: Kind,
    factor: f64,
) -> Unit {
    Unit {
        names,
        symbol,
        kind,
        factor,
    }
}

/// The words between the two units.
const INTO: [&str; 6] = ["en", "in", "to", "vers", "->", "→"];

fn find(name: &str) -> Option<&'static Unit> {
    let name = name.trim().to_lowercase();
    UNITS.iter().find(|u| u.names.contains(&name.as_str()))
}

fn to_kelvin(unit: &Unit, value: f64) -> f64 {
    match unit.symbol {
        "°C" => value + 273.15,
        "°F" => (value - 32.0) * 5.0 / 9.0 + 273.15,
        _ => value,
    }
}

fn from_kelvin(unit: &Unit, kelvin: f64) -> f64 {
    match unit.symbol {
        "°C" => kelvin - 273.15,
        "°F" => (kelvin - 273.15) * 9.0 / 5.0 + 32.0,
        _ => kelvin,
    }
}

/// The number at the start of `text` (a comma or a point before its decimals) and the rest.
fn number(text: &str) -> Option<(f64, &str)> {
    let end = text
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || *c == ',' || (*i == 0 && *c == '-')))
        .map_or(text.len(), |(i, _)| i);
    let value = text[..end].replace(',', ".").parse().ok()?;
    Some((value, &text[end..]))
}

/// `query` converted: the value in the unit wanted, and that unit's symbol. `None` when it is
/// not a conversion, or between units of different kinds.
pub fn convert(query: &str) -> Option<(f64, &'static str)> {
    let words: Vec<&str> = query.split_whitespace().collect();
    let at = words
        .iter()
        .position(|w| INTO.contains(&w.to_lowercase().as_str()))?;
    let (left, right) = (words[..at].join(" "), words[at + 1..].join(" "));
    let (value, from) = number(left.trim())?;
    let (from, to) = (find(from)?, find(&right)?);
    if from.kind != to.kind || std::ptr::eq(from, to) {
        return None;
    }
    let converted = match from.kind {
        Kind::Temperature => from_kelvin(to, to_kelvin(from, value)),
        _ => value * from.factor / to.factor,
    };
    converted.is_finite().then_some((converted, to.symbol))
}

/// The significant digits a conversion shows: « 3,107 mi », not the calculator's twelve.
pub const SHOWN_DIGITS: i32 = 4;

/// `value` rounded to `digits` significant digits.
fn significant(value: f64, digits: i32) -> f64 {
    if value == 0.0 || !value.is_finite() {
        return value;
    }
    let scale = 10f64.powi(digits - 1 - value.abs().log10().floor() as i32);
    (value * scale).round() / scale
}

/// The conversions' source: its one result above the applications, as the calculator's.
pub struct Units;

impl Source for Units {
    fn section(&self) -> &'static str {
        text::CONVERSION.get()
    }

    fn search(&self, query: &Query, limit: usize) -> Vec<Hit> {
        let Some((value, symbol)) = convert(&query.raw).filter(|_| limit > 0) else {
            return Vec::new();
        };
        let separator = match query.raw.contains('.') {
            true => '.',
            false => sherlock_ui::i18n::Region::current().decimal,
        };
        let number = crate::calc::format(significant(value, SHOWN_DIGITS), separator);
        let result = format!("{number}\u{a0}{symbol}");
        vec![Hit {
            title: result.clone(),
            subtitle: Some(text::COPY.get().to_owned()),
            tile: Tile::Glyph(Glyph::Calculator),
            app: None,
            action: Action::Copy(result),
            actions: Vec::new(),
        }]
    }
}

#[cfg(test)]
mod tests {
    use super::convert;

    fn near(query: &str, expected: f64, symbol: &str) {
        let (value, unit) = convert(query).unwrap_or_else(|| panic!("{query}"));
        assert!(
            (value - expected).abs() < 1e-6 * expected.abs().max(1.0),
            "{query}: {value}"
        );
        assert_eq!(unit, symbol, "{query}");
    }

    #[test]
    fn conversions_of_each_kind() {
        near("5 km en mi", 3.106_855_96, "mi");
        near("12 pouces to cm", 30.48, "cm");
        near("72 f en c", 22.222_222, "°C");
        near("0 °c to k", 273.15, "K");
        near("3,5 go en mo", 3500.0, "Mo");
        near("1 gio en mo", 1_073.741_824, "Mo");
        near("90 min en h", 1.5, "h");
        near("100 km/h to mph", 62.137_119, "mph");
        near("2 lb en kg", 0.907_184_74, "kg");
        near("5km en m", 5000.0, "m");
    }

    #[test]
    fn what_is_not_a_conversion() {
        assert_eq!(convert("5 km"), None);
        assert_eq!(convert("5 km en kg"), None, "different kinds");
        assert_eq!(convert("firefox"), None);
        assert_eq!(convert("en route vers paris"), None);
        assert_eq!(convert("5 km en km"), None);
    }
}
