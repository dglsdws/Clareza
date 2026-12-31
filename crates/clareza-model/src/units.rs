//! Project units (`IfcProject.UnitsInContext`) and conversion to SI
//! (International System, used by the IDS 1.0 standard and engineering
//! calculations).

use std::collections::{BTreeSet, HashMap};

use crate::display::symbol_of;
use crate::entity::Entity;
use crate::model::IfcModel;

/// Linear conversion from a model unit to the corresponding SI unit: `si_value
/// = value * scale + offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitConversion {
    pub scale: f64,
    pub offset: f64,
}

impl UnitConversion {
    pub const IDENTITY: Self = Self {
        scale: 1.0,
        offset: 0.0,
    };

    pub fn to_si(self, value: f64) -> f64 {
        value * self.scale + self.offset
    }

    pub fn is_identity(self) -> bool {
        self.scale == 1.0 && self.offset == 0.0
    }
}

/// Units declared in the project.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectUnits {
    /// Factor that converts the project's length unit to meters.
    pub length_scale: f64,
    /// `true` if the declared length unit had an invalid factor (zero, negative
    /// or not finite) and `length_scale` fell back to 1 (meters).
    pub length_scale_invalid: bool,
    /// Uppercase `UnitType` (`LENGTHUNIT`, `VOLUMETRICFLOWRATEUNIT`…) → display
    /// symbol.
    symbols: HashMap<String, String>,
    /// `UnitType` → linear conversion to the corresponding SI unit (`m`, `m²`,
    /// `kg`, `K`, `N`, `Pa`, `W`, `m³/s`…).
    conversions: HashMap<String, UnitConversion>,
}

impl Default for ProjectUnits {
    fn default() -> Self {
        Self {
            length_scale: 1.0,
            length_scale_invalid: false,
            symbols: HashMap::new(),
            conversions: HashMap::new(),
        }
    }
}

impl ProjectUnits {
    /// Unit symbol for a `UnitType` (e.g. `"LENGTHUNIT"` → `"mm"`).
    pub fn symbol(&self, unit_type: &str) -> Option<&str> {
        self.symbols
            .get(&unit_type.to_ascii_uppercase())
            .map(String::as_str)
    }

    /// Every declared unit, in alphabetical order of its `UnitType`: symbol and
    /// conversion, when they are known.
    pub fn declared(&self) -> Vec<(&str, Option<&str>, Option<UnitConversion>)> {
        let names: BTreeSet<&String> = self.symbols.keys().chain(self.conversions.keys()).collect();
        (names.into_iter())
            .map(|n| (n.as_str(), self.symbol(n), self.conversion(n)))
            .collect()
    }

    /// Full conversion (`scale` and `offset`) from a `UnitType` to the SI unit.
    pub fn conversion(&self, unit_type: &str) -> Option<UnitConversion> {
        self.conversions
            .get(&unit_type.to_ascii_uppercase())
            .copied()
    }

    /// Multiplicative factor that converts values of a `UnitType` to the SI
    /// unit (e.g. `"VOLUMEUNIT"` in ft³ → 0.0283; `"PLANEANGLEUNIT"` in degrees
    /// → π/180). `None` if the project does not declare the unit.
    pub fn scale(&self, unit_type: &str) -> Option<f64> {
        self.conversion(unit_type).map(|c| c.scale)
    }
}

/// Unit type (`IfcUnitEnum` or `IfcDerivedUnitEnum`) corresponding to an IFC
/// measure type (`IFCLENGTHMEASURE`, `IFCFORCEMEASURE`, `IFCPOWERMEASURE`, …).
pub fn measure_unit_type(measure: &str) -> Option<&'static str> {
    match measure.to_ascii_uppercase().as_str() {
        // Base units / IfcUnitEnum (29 types)
        "IFCLENGTHMEASURE" | "IFCPOSITIVELENGTHMEASURE" | "IFCNONNEGATIVELENGTHMEASURE" => {
            Some("LENGTHUNIT")
        }
        "IFCAREAMEASURE" => Some("AREAUNIT"),
        "IFCVOLUMEMEASURE" => Some("VOLUMEUNIT"),
        "IFCPLANEANGLEMEASURE" | "IFCPOSITIVEPLANEANGLEMEASURE" => Some("PLANEANGLEUNIT"),
        "IFCSOLIDANGLEMEASURE" => Some("SOLIDANGLEUNIT"),
        "IFCMASSMEASURE" => Some("MASSUNIT"),
        "IFCTIMEMEASURE" => Some("TIMEUNIT"),
        "IFCTHERMODYNAMICTEMPERATUREMEASURE" => Some("THERMODYNAMICTEMPERATUREUNIT"),
        "IFCAMOUNTOFSUBSTANCEMEASURE" => Some("AMOUNTOFSUBSTANCEUNIT"),
        "IFCELECTRICCURRENTMEASURE" => Some("ELECTRICCURRENTUNIT"),
        "IFCELECTRICVOLTAGEMEASURE" => Some("ELECTRICVOLTAGEUNIT"),
        "IFCELECTRICCAPACITANCEMEASURE" => Some("ELECTRICCAPACITANCEUNIT"),
        "IFCELECTRICCHARGEMEASURE" => Some("ELECTRICCHARGEUNIT"),
        "IFCELECTRICCONDUCTANCEMEASURE" => Some("ELECTRICCONDUCTANCEUNIT"),
        "IFCELECTRICRESISTANCEMEASURE" => Some("ELECTRICRESISTANCEUNIT"),
        "IFCENERGYMEASURE" => Some("ENERGYUNIT"),
        "IFCFORCEMEASURE" => Some("FORCEUNIT"),
        "IFCFREQUENCYMEASURE" => Some("FREQUENCYUNIT"),
        "IFCILLUMINANCEMEASURE" => Some("ILLUMINANCEUNIT"),
        "IFCINDUCTANCEMEASURE" => Some("INDUCTANCEUNIT"),
        "IFCLUMINOUSFLUXMEASURE" => Some("LUMINOUSFLUXUNIT"),
        "IFCLUMINOUSINTENSITYMEASURE" => Some("LUMINOUSINTENSITYUNIT"),
        "IFCMAGNETICFLUXDENSITYMEASURE" => Some("MAGNETICFLUXDENSITYUNIT"),
        "IFCMAGNETICFLUXMEASURE" => Some("MAGNETICFLUXUNIT"),
        "IFCPOWERMEASURE" => Some("POWERUNIT"),
        "IFCPRESSUREMEASURE" => Some("PRESSUREUNIT"),
        "IFCRADIOACTIVITYMEASURE" => Some("RADIOACTIVITYUNIT"),
        "IFCABSORBEDDOSEMEASURE" => Some("ABSORBEDDOSEUNIT"),
        "IFCDOSEEQUIVALENTMEASURE" => Some("DOSEEQUIVALENTUNIT"),

        // Derived units / IfcDerivedUnitEnum
        "IFCVOLUMETRICFLOWRATEMEASURE" => Some("VOLUMETRICFLOWRATEUNIT"),
        "IFCLINEARVELOCITYMEASURE" => Some("LINEARVELOCITYUNIT"),
        "IFCANGULARVELOCITYMEASURE" => Some("ANGULARVELOCITYUNIT"),
        "IFCACCELERATIONMEASURE" => Some("ACCELERATIONUNIT"),
        "IFCTHERMALTRANSMITTANCEMEASURE" => Some("THERMALTRANSMITTANCEUNIT"),
        "IFCTHERMALCONDUCTIVITYMEASURE" => Some("THERMALCONDUCTANCEUNIT"),
        "IFCTHERMALRESISTANCEMEASURE" => Some("THERMALRESISTANCEUNIT"),
        "IFCSPECIFICHEATCAPACITYMEASURE" => Some("SPECIFICHEATCAPACITYUNIT"),
        "IFCHEATFLUXDENSITYMEASURE" => Some("HEATFLUXDENSITYUNIT"),
        "IFCPLANARFORCEMEASURE" => Some("PLANARFORCEUNIT"),
        "IFCLINEARFORCEMEASURE" => Some("LINEARFORCEUNIT"),
        "IFCLINEARMOMENTMEASURE" => Some("LINEARMOMENTUNIT"),
        "IFCLINEARSTIFFNESSMEASURE" => Some("LINEARSTIFFNESSUNIT"),
        "IFCMASSDENSITYMEASURE" => Some("MASSDENSITYUNIT"),
        "IFCMASSFLOWRATEMEASURE" => Some("MASSFLOWRATEUNIT"),
        "IFCMASSPERLENGTHMEASURE" => Some("MASSPERLENGTHUNIT"),
        "IFCAREADENSITYMEASURE" => Some("AREADENSITYUNIT"),
        "IFCDYNAMICVISCOSITYMEASURE" => Some("DYNAMICVISCOSITYUNIT"),
        "IFCKINEMATICVISCOSITYMEASURE" => Some("KINEMATICVISCOSITYUNIT"),
        "IFCMODULUSOFELASTICITYMEASURE" => Some("MODULUSOFELASTICITYUNIT"),
        "IFCMOMENTOFINERTIAMEASURE" => Some("MOMENTOFINERTIAUNIT"),
        "IFCSECTIONMODULUSMEASURE" => Some("SECTIONMODULUSUNIT"),
        "IFCROTATIONALFREQUENCYMEASURE" => Some("ROTATIONALFREQUENCYUNIT"),
        "IFCSOUNDPOWERMEASURE" => Some("SOUNDPOWERUNIT"),
        "IFCSOUNDPRESSUREMEASURE" => Some("SOUNDPRESSUREUNIT"),
        "IFCTORQUEMEASURE" => Some("TORQUEUNIT"),
        "IFCTEMPERATUREGRADIENTMEASURE" => Some("TEMPERATUREGRADIENTUNIT"),
        _ => None,
    }
}

fn prefix_factor(prefix: &str) -> f64 {
    match prefix {
        "EXA" => 1e18,
        "PETA" => 1e15,
        "TERA" => 1e12,
        "GIGA" => 1e9,
        "MEGA" => 1e6,
        "KILO" => 1e3,
        "HECTO" => 1e2,
        "DECA" => 1e1,
        "DECI" => 1e-1,
        "CENTI" => 1e-2,
        "MILLI" => 1e-3,
        "MICRO" => 1e-6,
        "NANO" => 1e-9,
        "PICO" => 1e-12,
        "FEMTO" => 1e-15,
        "ATTO" => 1e-18,
        _ => 1.0,
    }
}

fn prefix_symbol(prefix: &str) -> &'static str {
    match prefix {
        "EXA" => "E",
        "PETA" => "P",
        "TERA" => "T",
        "GIGA" => "G",
        "MEGA" => "M",
        "KILO" => "k",
        "HECTO" => "h",
        "DECA" => "da",
        "DECI" => "d",
        "CENTI" => "c",
        "MILLI" => "m",
        "MICRO" => "µ",
        "NANO" => "n",
        "PICO" => "p",
        "FEMTO" => "f",
        "ATTO" => "a",
        _ => "",
    }
}

/// Base symbol of an SI unit and the exponent (2 for m², 3 for m³).
fn base_symbol(name: &str) -> Option<(&'static str, u8)> {
    Some(match name {
        "METRE" => ("m", 1),
        "SQUARE_METRE" => ("m", 2),
        "CUBIC_METRE" => ("m", 3),
        "GRAM" => ("g", 1),
        "SECOND" => ("s", 1),
        "RADIAN" => ("rad", 1),
        "STERADIAN" => ("sr", 1),
        "AMPERE" => ("A", 1),
        "KELVIN" => ("K", 1),
        "MOLE" => ("mol", 1),
        "CANDELA" => ("cd", 1),
        "HERTZ" => ("Hz", 1),
        "NEWTON" => ("N", 1),
        "PASCAL" => ("Pa", 1),
        "JOULE" => ("J", 1),
        "WATT" => ("W", 1),
        "LUMEN" => ("lm", 1),
        "LUX" => ("lx", 1),
        "VOLT" => ("V", 1),
        "OHM" => ("Ω", 1),
        "COULOMB" => ("C", 1),
        "FARAD" => ("F", 1),
        "WEBER" => ("Wb", 1),
        "TESLA" => ("T", 1),
        "HENRY" => ("H", 1),
        "SIEMENS" => ("S", 1),
        "BECQUEREL" => ("Bq", 1),
        "GRAY" => ("Gy", 1),
        "SIEVERT" => ("Sv", 1),
        "DEGREE_CELSIUS" => ("°C", 1),
        _ => return None,
    })
}

fn superscript(n: u8) -> &'static str {
    match n {
        2 => "²",
        3 => "³",
        _ => "",
    }
}

fn si_symbol(unit: &Entity<'_>) -> Option<String> {
    let name = unit.get_enum("Name")?;
    let prefix = unit.get_enum("Prefix").unwrap_or("");
    match base_symbol(name) {
        Some((sym, exp)) => Some(format!(
            "{}{}{}",
            prefix_symbol(prefix),
            sym,
            superscript(exp)
        )),
        None => Some(name.to_lowercase()),
    }
}

/// Prefix factor of an SI unit (without exponent or `GRAM` adjustment).
fn si_prefix_scale(unit: &Entity<'_>) -> f64 {
    unit.get_enum("Prefix").map_or(1.0, prefix_factor)
}

/// Exponent of the SI prefix for the unit type (mm² → 1e-3², mm³ → 1e-3³).
fn prefix_power(unit_type: &str, name: &str) -> i32 {
    if unit_type == "AREAUNIT" || name == "SQUARE_METRE" {
        2
    } else if unit_type == "VOLUMEUNIT" || name == "CUBIC_METRE" {
        3
    } else {
        1
    }
}

/// Full conversion (`scale` and `offset`) from an explicit unit (`IfcSIUnit`,
/// `IfcConversionBasedUnit`, `IfcConversionBasedUnitWithOffset` or
/// `IfcDerivedUnit`) to the SI unit of its type. `None` if the file does not
/// say one that makes sense.
pub fn unit_conversion_to_si(unit: &Entity<'_>) -> Option<UnitConversion> {
    conversion(unit, &mut { MAX_PARTS })
        .filter(|c| c.scale.is_finite() && c.scale > 0.0 && c.offset.is_finite())
}

/// Units that a unit can be made of. In a malformed file a unit can be made of
/// itself, or of ten that are made of another ten, and so on.
const MAX_PARTS: usize = 64;

/// Multiplicative factor from an explicit unit to the SI unit of its type
/// (e.g.: US foot → 0.3048006 m; kilonewton → 1000 N; L/s → 0.001 m³/s).
pub fn unit_to_si(unit: &Entity<'_>) -> Option<f64> {
    unit_conversion_to_si(unit).map(|c| c.scale)
}

fn conversion(unit: &Entity<'_>, left: &mut usize) -> Option<UnitConversion> {
    *left = left.checked_sub(1)?;
    if unit.is_a("IfcSIUnit") {
        let unit_type = unit.get_enum("UnitType").unwrap_or("");
        let name = unit.get_enum("Name").unwrap_or("");
        let power = prefix_power(unit_type, name);
        let mut scale = si_prefix_scale(unit).powi(power);
        // In SI (and in IDS 1.0), the base unit of mass is the kilogram (`kg`),
        // represented in IFC as `IFCSIUNIT(*, .MASSUNIT., .KILO., .GRAM.)`.
        if name == "GRAM" {
            scale *= 1e-3;
        }
        // In SI, thermodynamic temperature is in kelvin (`K = °C + 273.15`).
        let offset = if name == "DEGREE_CELSIUS" {
            273.15
        } else {
            0.0
        };
        Some(UnitConversion { scale, offset })
    } else if unit.is_a("IfcConversionBasedUnit") {
        let mwu = unit.get_entity("ConversionFactor")?;
        let value = mwu.get_f64("ValueComponent").unwrap_or(1.0);
        let base = (mwu.get_entity("UnitComponent"))
            .and_then(|u| conversion(&u, left))
            .unwrap_or(UnitConversion {
                // Without parts left, the unit is made of itself.
                scale: if *left == 0 { f64::NAN } else { 1.0 },
                offset: 0.0,
            });
        let conv_offset = unit.get_f64("ConversionOffset").unwrap_or(0.0);
        Some(UnitConversion {
            scale: value * base.scale,
            // The offset is in the conversion's base unit: it also goes through
            // that unit's scale before reaching SI.
            offset: conv_offset * base.scale + base.offset,
        })
    } else if unit.is_a("IfcDerivedUnit") {
        let elements = unit.get_entities("Elements");
        if elements.is_empty() {
            return None;
        }
        let mut scale = 1.0f64;
        for el in elements {
            let sub_unit = el.get_entity("Unit")?;
            let exp = el.get("Exponent")?.as_i64()? as i32;
            // In derived units (e.g.: W/(m²·°C)), the temperature term is a
            // difference (Δ°C == ΔK), so only `scale` goes into the product.
            let sub = conversion(&sub_unit, left)?;
            scale *= sub.scale.powi(exp);
        }
        Some(UnitConversion { scale, offset: 0.0 })
    } else {
        None
    }
}

/// Display symbol of an explicit unit (`IfcSIUnit`, `IfcConversionBasedUnit`,
/// `IfcDerivedUnit`, `IfcMonetaryUnit`).
pub fn unit_symbol(unit: &Entity<'_>) -> Option<String> {
    symbol_with(unit, &mut { MAX_PARTS })
}

fn symbol_with(unit: &Entity<'_>, left: &mut usize) -> Option<String> {
    *left = left.checked_sub(1)?;
    if unit.is_a("IfcSIUnit") {
        si_symbol(unit)
    } else if unit.is_a("IfcConversionBasedUnit") {
        let name = unit.get_str("Name")?;
        let unit_type = unit.get_enum("UnitType").unwrap_or("");
        Some(symbol_of(&name, unit_type, unit_to_si(unit)))
    } else if unit.is_a("IfcMonetaryUnit") {
        unit.get_str("Currency")
            .or_else(|| unit.get_enum("Currency").map(str::to_string))
    } else if unit.is_a("IfcDerivedUnit") {
        unit.get_str("UserDefinedType")
            .filter(|s| !s.is_empty())
            .or_else(|| derived_symbol(unit, left))
    } else {
        None
    }
}

fn derived_symbol(unit: &Entity<'_>, left: &mut usize) -> Option<String> {
    let elements = unit.get_entities("Elements");
    if elements.is_empty() {
        return None;
    }
    let mut parts = Vec::with_capacity(elements.len());
    for el in elements {
        let sym = el.get_entity("Unit").and_then(|u| symbol_with(&u, left))?;
        let exp = el.get("Exponent")?.as_i64()?;
        if exp == 1 {
            parts.push(sym);
        } else {
            parts.push(format!("{sym}^{exp}"));
        }
    }
    Some(parts.join("·"))
}

impl IfcModel {
    /// Project units. Without `IfcProject` or without units: meters, factor 1.
    pub fn units(&self) -> ProjectUnits {
        let mut units = ProjectUnits::default();
        let Some(assign) = self.project().and_then(|p| p.get_entity("UnitsInContext")) else {
            return units;
        };
        for unit in assign.get_entities("Units") {
            let Some(unit_type) = unit.get_enum("UnitType") else {
                continue;
            };
            let conv = unit_conversion_to_si(&unit);
            if unit_type == "LENGTHUNIT"
                && !units.conversions.contains_key(unit_type)
                && !units.length_scale_invalid
            {
                match conv {
                    Some(c) => units.length_scale = c.scale,
                    None => units.length_scale_invalid = true,
                }
            }
            if let Some(c) = conv {
                units.conversions.entry(unit_type.to_string()).or_insert(c);
            }
            if let Some(symbol) = unit_symbol(&unit) {
                units.symbols.entry(unit_type.to_string()).or_insert(symbol);
            }
        }
        units
    }
}

#[cfg(test)]
#[path = "units_tests.rs"]
mod tests;
