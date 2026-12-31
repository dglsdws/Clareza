//! The unit in which measures are shown. Files, sessions and checks keep the
//! unit each value came in; only what the user reads and types goes through
//! here.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};

use clareza_i18n::{id, text as translated};
use serde::{Deserialize, Serialize};

use crate::format::{decimal_mark, number, parse_number, short_number};

/// Quantity kind of a unit: values are only compared within the same kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Length,
    Area,
    Volume,
    Angle,
    Mass,
    Temperature,
    Flow,
    Pressure,
    Power,
    Transmittance,
    Ratio,
    Time,
    Force,
    Energy,
    Voltage,
    Current,
    Frequency,
}

impl Kind {
    /// The ones with a unit in the settings.
    pub const CHOSEN: [Self; 10] = [
        Self::Length,
        Self::Area,
        Self::Volume,
        Self::Angle,
        Self::Mass,
        Self::Temperature,
        Self::Flow,
        Self::Pressure,
        Self::Power,
        Self::Transmittance,
    ];

    pub fn label(self) -> &'static str {
        translated(match self {
            Self::Length => id!("kind-length"),
            Self::Area => id!("kind-area"),
            Self::Volume => id!("kind-volume"),
            Self::Angle => id!("kind-angle"),
            Self::Mass => id!("kind-mass"),
            Self::Temperature => id!("kind-temperature"),
            Self::Flow => id!("kind-flow"),
            Self::Pressure => id!("kind-pressure"),
            Self::Power => id!("kind-power"),
            Self::Transmittance => id!("kind-transmittance"),
            _ => return "",
        })
    }

    fn of_unit_type(unit_type: &str) -> Option<Self> {
        Some(match unit_type {
            "LENGTHUNIT" => Self::Length,
            "AREAUNIT" => Self::Area,
            "VOLUMEUNIT" => Self::Volume,
            "PLANEANGLEUNIT" => Self::Angle,
            "MASSUNIT" => Self::Mass,
            "THERMODYNAMICTEMPERATUREUNIT" => Self::Temperature,
            "PRESSUREUNIT" => Self::Pressure,
            "POWERUNIT" => Self::Power,
            "TIMEUNIT" => Self::Time,
            "FORCEUNIT" => Self::Force,
            "ENERGYUNIT" => Self::Energy,
            "VOLUMETRICFLOWRATEUNIT" => Self::Flow,
            _ => return None,
        })
    }

    /// Angles and ratios are both ways of writing a slope.
    fn is_slope(self) -> bool {
        matches!(self, Self::Angle | Self::Ratio)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Style {
    Plain,
    /// `12'-6 1/2"`; the decimals are the fraction: 4 is 1/16".
    FeetInches,
    /// `1:50`
    OneTo,
    /// `3:12`, for roofs in the US.
    InTwelve,
}

/// A unit offered to the user.
#[derive(Debug, PartialEq)]
pub struct Unit {
    /// How the choice is saved.
    pub id: &'static str,
    pub symbol: &'static str,
    pub kind: Kind,
    scale: f64,
    offset: f64,
    /// Enough for the everyday, when the user does not choose.
    decimals: u8,
    style: Style,
}

const fn unit(
    id: &'static str,
    symbol: &'static str,
    kind: Kind,
    scale: f64,
    decimals: u8,
) -> Unit {
    Unit {
        id,
        symbol,
        kind,
        scale,
        offset: 0.0,
        decimals,
        style: Style::Plain,
    }
}

const FT: f64 = 0.3048;
const IN: f64 = 0.0254;
const YD: f64 = 0.9144;
const DEG: f64 = PI / 180.0;
const LB: f64 = 0.453_592_37;
const BTU_H: f64 = 0.293_071_070_172;
/// The survey foot the US retired at the end of 2022: read, never offered.
const SURVEY: f64 = 1200.0 / 3937.0;

pub static UNITS: &[Unit] = &[
    unit("mm", "mm", Kind::Length, 1e-3, 0),
    unit("cm", "cm", Kind::Length, 1e-2, 1),
    unit("m", "m", Kind::Length, 1.0, 3),
    unit("km", "km", Kind::Length, 1e3, 3),
    unit("in", "in", Kind::Length, IN, 2),
    unit("ft", "ft", Kind::Length, FT, 3),
    Unit {
        style: Style::FeetInches,
        ..unit("ft_in", "ft-in", Kind::Length, FT, 4)
    },
    unit("mi", "mi", Kind::Length, 1609.344, 3),
    unit("mm2", "mm²", Kind::Area, 1e-6, 0),
    unit("cm2", "cm²", Kind::Area, 1e-4, 1),
    unit("m2", "m²", Kind::Area, 1.0, 2),
    unit("ha", "ha", Kind::Area, 1e4, 4),
    unit("km2", "km²", Kind::Area, 1e6, 4),
    unit("in2", "in²", Kind::Area, IN * IN, 1),
    unit("ft2", "ft²", Kind::Area, FT * FT, 2),
    unit("acre", "acre", Kind::Area, 4_046.856_422_4, 4),
    unit("l", "L", Kind::Volume, 1e-3, 1),
    unit("m3", "m³", Kind::Volume, 1.0, 3),
    unit("ft3", "ft³", Kind::Volume, FT * FT * FT, 2),
    unit("yd3", "yd³", Kind::Volume, YD * YD * YD, 2),
    unit("gal", "gal", Kind::Volume, 3.785_411_784e-3, 1),
    unit("deg", "°", Kind::Angle, DEG, 2),
    unit("rad", "rad", Kind::Angle, 1.0, 4),
    unit("gon", "gon", Kind::Angle, PI / 200.0, 3),
    unit("percent", "%", Kind::Ratio, 1e-2, 2),
    unit("per_mille", "‰", Kind::Ratio, 1e-3, 2),
    Unit {
        style: Style::OneTo,
        ..unit("one_to", "1:n", Kind::Ratio, 1.0, 1)
    },
    Unit {
        style: Style::InTwelve,
        ..unit("in_twelve", "n:12", Kind::Ratio, 1.0, 2)
    },
    unit("g", "g", Kind::Mass, 1e-3, 0),
    unit("kg", "kg", Kind::Mass, 1.0, 2),
    unit("t", "t", Kind::Mass, 1e3, 3),
    unit("lb", "lb", Kind::Mass, LB, 2),
    Unit {
        offset: 273.15,
        ..unit("celsius", "°C", Kind::Temperature, 1.0, 1)
    },
    unit("kelvin", "K", Kind::Temperature, 1.0, 1),
    Unit {
        offset: 273.15 - 32.0 / 1.8,
        ..unit("fahrenheit", "°F", Kind::Temperature, 1.0 / 1.8, 1)
    },
    unit("m3_s", "m³/s", Kind::Flow, 1.0, 4),
    unit("m3_h", "m³/h", Kind::Flow, 1.0 / 3600.0, 1),
    unit("l_s", "L/s", Kind::Flow, 1e-3, 2),
    unit("l_min", "L/min", Kind::Flow, 1e-3 / 60.0, 1),
    unit("cfm", "cfm", Kind::Flow, FT * FT * FT / 60.0, 1),
    unit("gpm", "gpm", Kind::Flow, 3.785_411_784e-3 / 60.0, 2),
    unit("pa", "Pa", Kind::Pressure, 1.0, 1),
    unit("kpa", "kPa", Kind::Pressure, 1e3, 3),
    unit("mpa", "MPa", Kind::Pressure, 1e6, 3),
    unit("bar", "bar", Kind::Pressure, 1e5, 3),
    unit("psi", "psi", Kind::Pressure, 6_894.757_293_168, 3),
    unit("in_h2o", "inH₂O", Kind::Pressure, 249.088_91, 3),
    unit("w", "W", Kind::Power, 1.0, 1),
    unit("kw", "kW", Kind::Power, 1e3, 3),
    unit("hp", "hp", Kind::Power, 745.699_871_582, 2),
    unit("btu_h", "BTU/h", Kind::Power, BTU_H, 0),
    unit("tr", "TR", Kind::Power, BTU_H * 12_000.0, 2),
    unit("w_m2k", "W/(m²·K)", Kind::Transmittance, 1.0, 3),
    unit(
        "btu_hft2f",
        "BTU/(h·ft²·°F)",
        Kind::Transmittance,
        BTU_H / (FT * FT) * 1.8,
        3,
    ),
];

impl Unit {
    pub fn by_id(id: &str) -> Option<&'static Self> {
        UNITS.iter().find(|u| u.id == id)
    }

    /// What can be chosen for a value of this kind. A slope can be an angle or
    /// a ratio in the file, and is read either way.
    pub fn choices(kind: Kind) -> impl Iterator<Item = &'static Self> {
        UNITS
            .iter()
            .filter(move |u| u.kind == kind || (kind.is_slope() && u.kind.is_slope()))
    }

    pub fn label(&self) -> &'static str {
        match self.style {
            Style::FeetInches => "ft-in  (12'-6 1/2\")",
            Style::OneTo => "1:n  (1:20)",
            Style::InTwelve => "n:12  (3:12)",
            Style::Plain => self.symbol,
        }
    }

    /// "Decimals" of this unit is the fraction of an inch.
    pub fn is_fraction(&self) -> bool {
        self.style == Style::FeetInches
    }

    /// Value in this unit; `None` where it does not exist (the slope of a
    /// vertical).
    fn value_of(&self, si: f64, kind: Kind) -> Option<f64> {
        let si = match (kind, self.kind) {
            (Kind::Angle, Kind::Ratio) => {
                let t = si.tan();
                if si.cos().abs() < 1e-9 {
                    return None;
                }
                t
            }
            (Kind::Ratio, Kind::Angle) => si.atan(),
            (a, b) if a == b => si,
            _ => return None,
        };
        Some((si - self.offset) / self.scale)
    }

    fn write(&self, v: f64, decimals: Option<u8>) -> String {
        let places = usize::from(decimals.unwrap_or(self.decimals)).min(9);
        let plain = |v: f64| match decimals {
            Some(_) => number(v, places),
            None => short_number(v, visible(v, places)),
        };
        match self.style {
            Style::FeetInches => {
                let text = feet_inches(v, places.min(6) as u32);
                // Less than the smallest fraction is not zero.
                match text == "0\"" && v.abs() > 1e-9 {
                    true => format!("{}\"", short_number(v * 12.0, visible(v * 12.0, 2))),
                    false => text,
                }
            }
            Style::OneTo if v.abs() < 1e-9 => "0 %".into(),
            Style::OneTo => {
                let sign = if v < 0.0 { "-" } else { "" };
                format!("{sign}1:{}", plain(v.abs().recip()))
            }
            Style::InTwelve => format!("{}:12", plain(v * 12.0)),
            Style::Plain => format!("{} {}", plain(v), self.symbol),
        }
    }
}

/// Decimals that keep a small value from being shown as zero.
fn visible(v: f64, places: usize) -> usize {
    let v = v.abs();
    if v < 1e-9 || v >= 0.5 * 10f64.powi(-(places as i32)) {
        return places;
    }
    ((-v.log10()).ceil() as usize + 1).min(9)
}

/// `12'-6 1/2"`, rounded to 1/2^`fraction` of an inch.
fn feet_inches(feet: f64, fraction: u32) -> String {
    let parts = 1i64 << fraction;
    let total = (feet.abs() * 12.0 * parts as f64).round() as i64;
    let sign = if feet < 0.0 && total > 0 { "-" } else { "" };
    let (ft, rest) = (total / (12 * parts), total % (12 * parts));
    let (inches, mut num) = (rest / parts, rest % parts);
    let mut den = parts;
    while num > 0 && num % 2 == 0 {
        num /= 2;
        den /= 2;
    }
    let inches = match (inches, num) {
        (i, 0) => format!("{i}\""),
        (0, n) if ft == 0 => format!("{n}/{den}\""),
        (i, n) => format!("{i} {n}/{den}\""),
    };
    match ft {
        0 => format!("{sign}{inches}"),
        _ => format!("{sign}{ft}'-{inches}"),
    }
}

/// Reads `12'-6 1/2"`, `6"` and `12'`, in feet.
fn parse_feet_inches(s: &str) -> Option<f64> {
    let s = s.trim().replace('′', "'").replace('″', "\"");
    if !s.contains(['\'', '"']) {
        return None;
    }
    let (negative, s) = match s.strip_prefix(['-', '−']) {
        Some(r) => (true, r.trim_start()),
        None => (false, s.as_str()),
    };
    let positive = |t: &str| parse_number(t).filter(|v| *v >= 0.0);
    let (feet, inches) = match s.split_once('\'') {
        Some((f, rest)) => (
            positive(f)?,
            rest.trim().trim_start_matches('-').trim_start(),
        ),
        None => (0.0, s),
    };
    let inches = match inches.strip_suffix('"') {
        Some(i) => i.trim(),
        None if inches.is_empty() => "0",
        None => return None,
    };
    let fraction = |t: &str| {
        let (a, b) = t.split_once('/')?;
        let (a, b): (u32, u32) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
        (b > 0).then(|| f64::from(a) / f64::from(b))
    };
    let inches = match inches.rsplit_once([' ', '-']) {
        Some((whole, part)) if part.contains('/') => positive(whole)? + fraction(part)?,
        _ if inches.contains('/') => fraction(inches)?,
        _ => positive(inches)?,
    };
    let v = feet + inches / 12.0;
    Some(if negative { -v } else { v })
}

// ------------------------------------------------------------------ reading

/// What a unit measures, and its conversion: `si = value * scale + offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Known {
    pub kind: Kind,
    pub scale: f64,
    pub offset: f64,
}

/// Recognizes a unit by its symbol, by the names programs write for imperial
/// units ("FOOT", "SQUARE FOOT") or by its parts ("m^3·s^-1").
pub fn known_unit(unit: &str) -> Option<Known> {
    use Kind::*;
    let plain = |kind, scale| Known {
        kind,
        scale,
        offset: 0.0,
    };
    // Case matters: mW and MW are different.
    if let Some(u) = (UNITS.iter()).find(|u| u.style == Style::Plain && u.symbol == unit) {
        return Some(Known {
            kind: u.kind,
            scale: u.scale,
            offset: u.offset,
        });
    }
    let (kind, scale) = match unit {
        "dm" => (Length, 1e-1),
        "ft (US survey)" => (Length, SURVEY),
        "ft² (US survey)" => (Area, SURVEY * SURVEY),
        "ft³ (US survey)" => (Volume, SURVEY * SURVEY * SURVEY),
        "mm2" => (Area, 1e-6),
        "cm2" => (Area, 1e-4),
        "dm²" | "dm2" => (Area, 1e-2),
        "m2" => (Area, 1.0),
        "km2" => (Area, 1e6),
        "mm³" | "mm3" => (Volume, 1e-9),
        "cm³" | "cm3" => (Volume, 1e-6),
        "dm³" | "dm3" | "l" => (Volume, 1e-3),
        "m3" => (Volume, 1.0),
        "s" => (Time, 1.0),
        "min" => (Time, 60.0),
        "h" => (Time, 3600.0),
        "N" => (Force, 1.0),
        "kN" => (Force, 1e3),
        "MN" => (Force, 1e6),
        "J" => (Energy, 1.0),
        "kJ" => (Energy, 1e3),
        "MJ" => (Energy, 1e6),
        "MW" => (Power, 1e6),
        "V" => (Voltage, 1.0),
        "kV" => (Voltage, 1e3),
        "mA" => (Current, 1e-3),
        "A" => (Current, 1.0),
        "Hz" => (Frequency, 1.0),
        "kHz" => (Frequency, 1e3),
        "m3/s" => (Flow, 1.0),
        "m3/h" => (Flow, 1.0 / 3600.0),
        "l/s" => (Flow, 1e-3),
        "l/min" => (Flow, 1e-3 / 60.0),
        "CFM" => (Flow, FT * FT * FT / 60.0),
        "GPM" => (Flow, 3.785_411_784e-3 / 60.0),
        "W/m²K" | "W/m2K" | "W/(m2·K)" | "W/m²·K" => (Transmittance, 1.0),
        _ => match unit.to_ascii_lowercase().replace('_', " ").as_str() {
            "inch" | "inches" => (Length, IN),
            "foot" | "feet" => (Length, FT),
            "yd" | "yard" => (Length, YD),
            "mile" => (Length, 1609.344),
            "square inch" | "sq in" | "in2" => (Area, IN * IN),
            "square foot" | "square feet" | "sq ft" | "ft2" => (Area, FT * FT),
            "square yard" | "yd²" | "yd2" => (Area, YD * YD),
            "cubic inch" | "in³" | "in3" => (Volume, IN * IN * IN),
            "cubic foot" | "cubic feet" | "ft3" => (Volume, FT * FT * FT),
            "cubic yard" | "yd3" => (Volume, YD * YD * YD),
            "litre" | "liter" => (Volume, 1e-3),
            "gallon us" => (Volume, 3.785_411_784e-3),
            "pound" => (Mass, LB),
            "min" | "minute" => (Time, 60.0),
            "hour" => (Time, 3600.0),
            "degree" => (Angle, DEG),
            "ft" => (Length, FT),
            "lb" => (Mass, LB),
            "in" => (Length, IN),
            "ft²" => (Area, FT * FT),
            "ft³" => (Volume, FT * FT * FT),
            "in²" => (Area, IN * IN),
            _ => return product(unit),
        },
    };
    Some(plain(kind, scale))
}

/// A unit written as a product of powers, as the file declares it.
fn product(unit: &str) -> Option<Known> {
    if !unit.contains(['·', '^']) {
        return None;
    }
    let (mut dims, mut scale) = ([0i32; 5], 1.0);
    for part in unit.split('·') {
        let (base, exp) = match part.rsplit_once('^') {
            Some((b, e)) => (b, e.parse::<i32>().ok()?),
            None => (part, 1),
        };
        if base.contains('^') {
            return None;
        }
        let k = known_unit(base)?;
        // Length, mass, time, temperature and current.
        let d = match k.kind {
            Kind::Length => [1, 0, 0, 0, 0],
            Kind::Area => [2, 0, 0, 0, 0],
            Kind::Volume => [3, 0, 0, 0, 0],
            Kind::Mass => [0, 1, 0, 0, 0],
            Kind::Time => [0, 0, 1, 0, 0],
            Kind::Temperature => [0, 0, 0, 1, 0],
            Kind::Current => [0, 0, 0, 0, 1],
            Kind::Force => [1, 1, -2, 0, 0],
            Kind::Pressure => [-1, 1, -2, 0, 0],
            Kind::Power => [2, 1, -3, 0, 0],
            Kind::Voltage => [2, 1, -3, 0, -1],
            _ => return None,
        };
        for (total, d) in dims.iter_mut().zip(d) {
            *total += d * exp;
        }
        scale *= k.scale.powi(exp);
    }
    let kind = match dims {
        [1, 0, 0, 0, 0] => Kind::Length,
        [2, 0, 0, 0, 0] => Kind::Area,
        [3, 0, 0, 0, 0] => Kind::Volume,
        [0, 1, 0, 0, 0] => Kind::Mass,
        [3, 0, -1, 0, 0] => Kind::Flow,
        [-1, 1, -2, 0, 0] => Kind::Pressure,
        [2, 1, -3, 0, 0] => Kind::Power,
        [0, 1, -3, -1, 0] => Kind::Transmittance,
        [1, 1, -2, 0, 0] => Kind::Force,
        _ => return None,
    };
    Some(Known {
        kind,
        scale,
        offset: 0.0,
    })
}

/// Symbol for a unit the file defines by a factor. The factor decides, not the
/// name: many files say "FOOT" for the retired US survey foot.
pub(crate) fn symbol_of(name: &str, unit_type: &str, scale: Option<f64>) -> String {
    let Some(kind) = Kind::of_unit_type(unit_type) else {
        return name.to_owned();
    };
    if name.eq_ignore_ascii_case("DEGREE") {
        return "°".into();
    }
    let Some(scale) = scale.filter(|s| s.is_finite() && *s > 0.0) else {
        return name.to_owned();
    };
    let near = |s: f64, limit: f64| ((s - scale) / scale).abs() < limit;
    if kind == Kind::Temperature {
        let fahrenheit = name.to_ascii_lowercase().contains("fahrenheit") || name == "°F";
        return match fahrenheit && near(1.0 / 1.8, 1e-3) {
            true => "°F".into(),
            false => name.to_owned(),
        };
    }
    let extra = [
        ("ft (US survey)", Kind::Length, SURVEY),
        ("ft² (US survey)", Kind::Area, SURVEY * SURVEY),
        ("ft³ (US survey)", Kind::Volume, SURVEY * SURVEY * SURVEY),
        ("yd", Kind::Length, YD),
        ("yd²", Kind::Area, YD * YD),
        ("in³", Kind::Volume, IN * IN * IN),
        ("min", Kind::Time, 60.0),
        ("h", Kind::Time, 3600.0),
    ];
    let offered = (UNITS.iter())
        .filter(|u| u.style == Style::Plain && u.offset == 0.0)
        .map(|u| (u.symbol, u.kind, u.scale));
    let same =
        |limit: f64| (offered.clone().chain(extra)).find(|(_, k, s)| *k == kind && near(*s, limit));
    if let Some((symbol, ..)) = same(5e-7) {
        return symbol.into();
    }
    match known_unit(name) {
        // The factor written with few digits.
        Some(k) if k.kind == kind && near(k.scale, 1e-3) => {
            same(1e-3).map_or_else(|| name.to_owned(), |(symbol, ..)| symbol.into())
        }
        // The name says one thing and the factor another: no conversion.
        Some(_) => format!("{name}?"),
        None => name.to_owned(),
    }
}

/// Number with an optional unit (`"200 mm"`, `"3.5"`, `"12,5 m²"`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quantity<'a> {
    pub number: f64,
    pub unit: &'a str,
}

impl Quantity<'_> {
    /// Value for sorting; an unknown unit stays as it is.
    pub fn si(&self) -> f64 {
        known_unit(self.unit).map_or(self.number, |k| self.number * k.scale + k.offset)
    }
}

/// Reads a value as the index writes it.
pub fn quantity(s: &str) -> Option<Quantity<'_>> {
    let s = s.trim();
    let (num, unit) = match s.split_once(' ') {
        Some((n, u)) => (n, u.trim()),
        None => (s, ""),
    };
    // "nan", "inf" and "1e5" are names, not measures.
    if !num
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
        || (unit.contains(' ') && known_unit(unit).is_none())
        || unit.starts_with(|c: char| c.is_ascii_digit())
    {
        return None;
    }
    let number = parse_number(num)?;
    Some(Quantity { number, unit })
}

/// Reads what a person types: also accepts an attached unit ("900mm"), feet
/// and inches (`12'-6"`) and a fraction or a slope ("1/6", "1:50"), which count
/// as a percentage.
pub fn typed_quantity(s: &str) -> Option<Quantity<'_>> {
    let s = s.trim();
    if let Some(number) = parse_feet_inches(s) {
        return Some(Quantity { number, unit: "ft" });
    }
    let whole = |t: &str| t.trim().parse::<u32>().ok().filter(|n| *n > 0);
    if let Some((a, b)) = s.split_once('/').filter(|(a, _)| whole(a).is_some()) {
        let ratio = f64::from(whole(a)?) / f64::from(whole(b)?);
        // Rounded as in the columns.
        return Some(Quantity {
            number: (ratio * 1000.0).round() / 10.0,
            unit: "%",
        });
    }
    if let Some((a, b)) = s.split_once(':') {
        let (a, b) = (parse_number(a)?, parse_number(b)?);
        return (b > 0.0).then_some(Quantity {
            number: a / b * 100.0,
            unit: "%",
        });
    }
    quantity(s).or_else(|| {
        let at = s.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | '-')))?;
        let (num, unit) = s.split_at(at);
        known_unit(unit.trim())?;
        Some(Quantity {
            unit: unit.trim(),
            ..quantity(num)?
        })
    })
}

/// `value` in `from`, written in `to`. Without a unit it is a ratio.
pub fn convert(value: f64, from: &str, to: &str) -> Option<f64> {
    if from == to {
        return Some(value);
    }
    let known = |u: &str| match u {
        "" => Some(Known {
            kind: Kind::Ratio,
            scale: 1.0,
            offset: 0.0,
        }),
        u => known_unit(u),
    };
    let (a, b) = (known(from)?, known(to)?);
    let si = value * a.scale + a.offset;
    let si = match (a.kind, b.kind) {
        (Kind::Angle, Kind::Ratio) if si.cos().abs() > 1e-9 => si.tan(),
        (Kind::Ratio, Kind::Angle) => si.atan(),
        (x, y) if x == y => si,
        _ => return None,
    };
    Some((si - b.offset) / b.scale)
}

// ------------------------------------------------------------------- choice

/// Unit and decimals chosen by the user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Format {
    pub unit: String,
    /// `None`: what suits the unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u8>,
}

impl Format {
    pub fn new(unit: &str) -> Self {
        Self {
            unit: unit.into(),
            decimals: None,
        }
    }

    pub fn def(&self) -> Option<&'static Unit> {
        Unit::by_id(&self.unit)
    }

    fn write(&self, si: f64, kind: Kind) -> Option<String> {
        let u = self.def()?;
        Some(u.write(u.value_of(si, kind)?, self.decimals))
    }
}

/// The units of the settings. A kind that is not here follows the file.
pub type Defaults = BTreeMap<Kind, Format>;

fn preset(units: [&str; 10]) -> Defaults {
    (Kind::CHOSEN.into_iter().zip(units))
        .map(|(k, u)| (k, Format::new(u)))
        .collect()
}

pub fn si() -> Defaults {
    preset([
        "m", "m2", "m3", "deg", "kg", "celsius", "l_s", "kpa", "kw", "w_m2k",
    ])
}

pub fn imperial() -> Defaults {
    preset([
        "ft_in",
        "ft2",
        "ft3",
        "deg",
        "lb",
        "fahrenheit",
        "cfm",
        "psi",
        "btu_h",
        "btu_hft2f",
    ])
}

/// Unit chosen for one property, in every element that has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    /// Property set; empty for the measures of the program.
    pub set: String,
    pub name: String,
    /// `None`: as in the file, whatever the settings say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<Format>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct State {
    defaults: Defaults,
    choices: Vec<Choice>,
}

static STATE: RwLock<Option<Arc<State>>> = RwLock::new(None);
/// Some property was chosen as a slope: whoever reads a whole table asks this
/// first.
static SLOPES: AtomicBool = AtomicBool::new(false);

thread_local! {
    static HERE: std::cell::RefCell<Option<Arc<State>>> = const { std::cell::RefCell::new(None) };
}

fn state() -> Option<Arc<State>> {
    if let Some(s) = HERE.with_borrow(Clone::clone) {
        return Some(s);
    }
    STATE.read().unwrap_or_else(|e| e.into_inner()).clone()
}

fn change(f: impl FnOnce(&mut State)) {
    // Inside `with_units`, only that state.
    if let Some(here) = HERE.take() {
        let mut next = (*here).clone();
        f(&mut next);
        HERE.set(Some(Arc::new(next)));
        return;
    }
    let mut now = STATE.write().unwrap_or_else(|e| e.into_inner());
    let mut next = now.as_deref().cloned().unwrap_or_default();
    f(&mut next);
    let slope = |c: &Choice| (c.format.as_ref()?.def()).map(|u| u.kind.is_slope());
    let slopes = next.choices.iter().any(|c| slope(c) == Some(true));
    SLOPES.store(slopes, Ordering::Relaxed);
    *now = (next != State::default()).then(|| Arc::new(next));
}

/// The units of the settings, from now on.
pub fn set_defaults(defaults: Defaults) {
    change(|s| s.defaults = defaults);
}

/// The units of the properties, from now on (they come with the session).
pub fn set_choices(choices: Vec<Choice>) {
    change(|s| s.choices = choices);
}

pub fn choices() -> Vec<Choice> {
    state().map_or_else(Vec::new, |s| s.choices.clone())
}

/// The choice made for a property, if there is one.
pub fn choice(set: &str, name: &str) -> Option<Choice> {
    let s = state()?;
    let found = s.choices.iter().find(|c| c.set == set && c.name == name);
    found.cloned()
}

/// Changes the unit of a property; `None` goes back to the settings.
pub fn choose(set: &str, name: &str, format: Option<Option<Format>>) {
    change(|s| {
        s.choices.retain(|c| !(c.set == set && c.name == name));
        if let Some(format) = format {
            s.choices.push(Choice {
                set: set.into(),
                name: name.into(),
                format,
            });
        }
    });
}

/// Runs `f` with these units on this thread only (tests).
pub fn with_units<R>(defaults: Defaults, choices: Vec<Choice>, f: impl FnOnce() -> R) -> R {
    struct Back(Option<Arc<State>>);
    impl Drop for Back {
        fn drop(&mut self) {
            HERE.set(self.0.take());
        }
    }
    let _back = Back(HERE.replace(Some(Arc::new(State { defaults, choices }))));
    f()
}

/// How a property is shown: `None` as in the file.
fn format_for(state: &State, set: &str, name: &str, kind: Kind) -> Option<Format> {
    match (state.choices.iter()).find(|c| c.name == name && c.set == set) {
        Some(c) => c.format.clone(),
        None => state.defaults.get(&kind).cloned(),
    }
}

/// The unit in use for a property of this kind, if it is not the file's.
pub fn format_of(set: &str, name: &str, kind: Kind) -> Option<Format> {
    format_for(&*state()?, set, name, kind)
}

/// What a value measures. A number without a unit may be a slope.
pub fn kind_of(text: &str) -> Option<Kind> {
    if let Some(q) = quantity(text) {
        return match q.unit {
            "" => Some(Kind::Ratio),
            u => known_unit(u).map(|k| k.kind),
        };
    }
    let (_, unit) = body_and_unit(text)?;
    known_unit(unit).map(|k| k.kind)
}

/// Properties whose number without a unit counts as a slope.
pub fn slopes() -> Vec<(String, String)> {
    let is_slope = |c: &Choice| {
        let unit = c.format.as_ref().and_then(Format::def);
        unit.is_some_and(|u| u.kind.is_slope())
    };
    (choices().into_iter())
        .filter(is_slope)
        .map(|c| (c.set, c.name))
        .collect()
}

/// How the value `text` (number and unit of the file) of a property is shown.
/// A text that is not a measure stays as it is.
pub fn show<'a>(set: &str, name: &str, text: &'a str) -> Cow<'a, str> {
    let Some(state) = state() else {
        return Cow::Borrowed(text);
    };
    shown(&state, set, name, text).map_or(Cow::Borrowed(text), Cow::Owned)
}

/// A text that ends with a measure in parentheses, such as the thickness of a
/// material.
pub fn show_in_parentheses(name: &str, text: &str) -> String {
    let convert = || {
        let (rest, last) = text.strip_suffix(')')?.rsplit_once('(')?;
        let at = last.find(|c: char| c.is_ascii_digit())?;
        let (label, value) = last.split_at(at);
        Some(format!("{rest}({label}{})", show("", name, value)))
    };
    convert().unwrap_or_else(|| text.to_owned())
}

fn shown(state: &State, set: &str, name: &str, text: &str) -> Option<String> {
    // Most of a table is not a measure.
    if !text.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '-' | '≥' | '≤' | '−')) {
        return None;
    }
    if let Some(q) = quantity(text) {
        let k = source(state, set, name, q.unit)?;
        return format_for(state, set, name, k.kind)?.write(q.number * k.scale + k.offset, k.kind);
    }
    several(state, set, name, text)
}

/// The unit a value came in. A number without one only counts as a ratio for
/// whoever asked to see it as a slope.
fn source(state: &State, set: &str, name: &str, unit: &str) -> Option<Known> {
    if !unit.is_empty() {
        return known_unit(unit);
    }
    let chosen = (state.choices.iter()).find(|c| c.name == name && c.set == set)?;
    let kind = chosen.format.as_ref()?.def()?.kind;
    kind.is_slope().then_some(Known {
        kind: Kind::Ratio,
        scale: 1.0,
        offset: 0.0,
    })
}

/// Lists and ranges: "1 – 2 m", "≥ 1 m", "0,5; 1 m".
fn body_and_unit(text: &str) -> Option<(&str, &str)> {
    let (at, unit) = (text.match_indices(' '))
        .map(|(i, _)| (i, text[i..].trim()))
        .find(|(_, u)| known_unit(u).is_some())?;
    let body = &text[..at];
    let number = |c: char| c.is_ascii_digit() || matches!(c, '.' | ',' | '-');
    let list = |c: char| number(c) || matches!(c, ' ' | ';' | '–' | '≥' | '≤');
    (body.contains(|c: char| c.is_ascii_digit()) && body.chars().all(list)).then_some((body, unit))
}

fn several(state: &State, set: &str, name: &str, text: &str) -> Option<String> {
    let (body, unit) = body_and_unit(text)?;
    let k = known_unit(unit)?;
    let format = format_for(state, set, name, k.kind)?;
    let mut out = String::new();
    for (n, word) in body.split(' ').enumerate() {
        if n > 0 {
            out.push(' ');
        }
        let value = word.trim_end_matches([';', ',']);
        match parse_number(value) {
            Some(v) => {
                out.push_str(&format.write(v * k.scale + k.offset, k.kind)?);
                out.push_str(&word[value.len()..]);
            }
            None => out.push_str(word),
        }
    }
    Some(out)
}

/// The value of a property for a spreadsheet: the number in the unit of the
/// screen, without rounding, and its unit.
pub fn exact(set: &str, name: &str, text: &str) -> Option<(f64, String)> {
    let q = quantity(text)?;
    let as_is = || Some((q.number, q.unit.to_owned()));
    let Some(state) = state() else {
        return as_is();
    };
    let Some(k) = source(&state, set, name, q.unit) else {
        return as_is();
    };
    let Some(u) = format_for(&state, set, name, k.kind).and_then(|f| f.def()) else {
        return as_is();
    };
    // A spreadsheet has no feet and inches nor "1:50" as a number.
    let (scale, symbol) = match u.style {
        Style::Plain => (1.0, u.symbol),
        Style::FeetInches => (1.0, "ft"),
        Style::OneTo | Style::InTwelve => (100.0, "%"),
    };
    match u.value_of(q.number * k.scale + k.offset, k.kind) {
        Some(v) => Some((trim(v * scale), symbol.to_owned())),
        None => as_is(),
    }
}

/// Without the noise of the conversion (0.30000000000000004).
fn trim(v: f64) -> f64 {
    format!("{v:.11e}").parse().unwrap_or(v)
}

/// The value in the unit of the screen, without rounding: for a filter, that
/// has to find it again.
pub fn exact_text(set: &str, name: &str, text: &str) -> String {
    match (quantity(text), exact(set, name, text)) {
        (Some(q), Some((v, unit))) if unit != q.unit => format!("{} {unit}", decimal_mark(v)),
        _ => text.to_owned(),
    }
}

/// A number the file gives without a unit, as a percentage, if the user said
/// that the property is a slope.
pub fn as_ratio(set: &str, name: &str, text: &str) -> Option<String> {
    if !SLOPES.load(Ordering::Relaxed) && HERE.with_borrow(Option::is_none) {
        return None;
    }
    let q = quantity(text).filter(|q| q.unit.is_empty())?;
    source(&*state()?, set, name, "")?;
    Some(format!("{} %", decimal_mark(trim(q.number * 100.0))))
}

/// Completes a number typed alone with the unit in which the property is
/// shown; its values come in `unit`. Whoever types a unit keeps it.
pub fn complete(set: &str, name: &str, unit: &str, typed: &str) -> String {
    let typed = typed.trim();
    if !typed_quantity(typed).is_some_and(|q| q.unit.is_empty()) {
        return typed.to_owned();
    }
    let shown = state().and_then(|s| {
        let k = source(&s, set, name, unit)?;
        format_for(&s, set, name, k.kind)?.def()
    });
    let symbol = match shown.map(|u| (u.style, u.symbol)) {
        Some((Style::OneTo, _)) => return format!("1:{typed}"),
        Some((Style::InTwelve, _)) => return format!("{typed}:12"),
        Some((Style::FeetInches, _)) => "ft",
        Some((Style::Plain, symbol)) => symbol,
        None => unit,
    };
    format!("{typed} {symbol}").trim_end().to_owned()
}

/// The number the file must keep for what was typed in the field of a property
/// whose unit in the file is `unit`. `Err`: another kind of measure.
pub fn typed_value(set: &str, name: &str, unit: &str, typed: &str) -> Option<Result<f64, String>> {
    let text = complete(set, name, unit, typed);
    let q = typed_quantity(&text)?;
    Some(match convert(q.number, q.unit, unit) {
        Some(v) => Ok(trim(v)),
        None => Err(q.unit.to_owned()),
    })
}

/// A measure of the program, in SI, with the unit of the settings; without
/// one, in `unit`.
pub fn measure(kind: Kind, si: f64, unit: &str, decimals: usize) -> String {
    chosen(kind, si).unwrap_or_else(|| {
        let scale = known_unit(unit).map_or(1.0, |k| k.scale);
        format!("{} {unit}", number(si / scale, decimals))
    })
}

/// The same, only if the settings have a unit for it.
pub fn chosen(kind: Kind, si: f64) -> Option<String> {
    state()?.defaults.get(&kind)?.write(si, kind)
}

/// Length in meters, millimeter by millimeter.
pub fn metres(v: f64) -> String {
    measure(Kind::Length, v, "m", 3)
}

/// Offsets and elevations: always with the sign.
pub fn signed_metres(v: f64) -> String {
    match metres(v) {
        s if s.starts_with('-') => s,
        s => format!("+{s}"),
    }
}

/// Point or size, in meters.
pub fn point<const N: usize>(v: [f64; N], decimals: usize, sep: &str) -> String {
    if chosen(Kind::Length, 0.0).is_none() {
        return format!("{} m", crate::format::numbers(v, decimals, sep));
    }
    v.map(|v| measure(Kind::Length, v, "m", decimals)).join(sep)
}

/// Length typed in a field that keeps it in `unit`.
pub fn typed_length(text: &str, unit: &str) -> Option<f64> {
    match typed_value("", "", unit, text) {
        Some(v) => v.ok(),
        None => parse_number(text),
    }
}

#[cfg(test)]
#[path = "display_tests.rs"]
mod tests;
