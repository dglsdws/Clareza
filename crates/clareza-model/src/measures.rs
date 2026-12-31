//! Measures the file reports for an element, with the same meaning in all
//! classes. In IFC quantities the name changes meaning: `Width` is the width of
//! a door, but the thickness of a wall.

use clareza_i18n::t;
use clareza_step::EntityId;

use crate::entity::Entity;
use crate::properties::type_of;
use crate::units::{ProjectUnits, unit_to_si};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Measure {
    Width,
    Height,
    Length,
    Thickness,
    Area,
    Volume,
}

impl Measure {
    pub const ALL: [Measure; 6] = [
        Measure::Width,
        Measure::Height,
        Measure::Length,
        Measure::Thickness,
        Measure::Area,
        Measure::Volume,
    ];

    /// SI unit in which the measure is given.
    pub fn unit(self) -> &'static str {
        match self {
            Measure::Area => "m²",
            Measure::Volume => "m³",
            _ => "m",
        }
    }

    /// Quantity class, value attribute and unit type.
    fn quantity(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Measure::Area => ("IfcQuantityArea", "AreaValue", "AREAUNIT"),
            Measure::Volume => ("IfcQuantityVolume", "VolumeValue", "VOLUMEUNIT"),
            _ => ("IfcQuantityLength", "LengthValue", "LENGTHUNIT"),
        }
    }
}

fn is_any(e: Entity<'_>, classes: &[&str]) -> bool {
    classes.iter().any(|c| e.is_a(c))
}

/// Doors and windows.
pub fn is_opening_filler(e: Entity<'_>) -> bool {
    is_any(e, &["IfcDoor", "IfcWindow"])
}

/// Quantity names (the preferred one first) and the element's own attribute.
fn names(e: Entity<'_>, m: Measure) -> (&'static [&'static str], Option<&'static str>) {
    let filler = is_opening_filler(e);
    // In these, the `Width` quantity is the thickness. In coverings it should
    // be too, but Revit writes the ceiling width there: it cannot be used.
    let thin = is_any(e, &["IfcWall", "IfcCurtainWall", "IfcPlate"]);
    match m {
        Measure::Width | Measure::Thickness if e.is_a("IfcCovering") => (&[], None),
        Measure::Width if thin => (&[], None),
        Measure::Width => (&["Width"], filler.then_some("OverallWidth")),
        Measure::Height => (&["Height"], filler.then_some("OverallHeight")),
        Measure::Length => (&["Length"], None),
        Measure::Thickness if thin => (&["Width"], None),
        Measure::Thickness if is_any(e, &["IfcSlab", "IfcRoof"]) => (&["Depth"], None),
        Measure::Thickness => (&[], None),
        Measure::Area if is_any(e, &["IfcWall", "IfcCurtainWall"]) => {
            (&["NetSideArea", "GrossSideArea"], None)
        }
        Measure::Area if e.is_a("IfcSpace") => (&["NetFloorArea", "GrossFloorArea"], None),
        Measure::Area => (&["NetArea", "GrossArea", "Area"], None),
        Measure::Volume => (&["NetVolume", "GrossVolume"], None),
    }
}

/// Sum of the material layers (`IfcMaterialLayerSet`) of walls, slabs and
/// coverings, in the file's units.
fn layers_thickness(e: Entity<'_>) -> Option<f64> {
    if !is_any(e, &["IfcWall", "IfcSlab", "IfcRoof", "IfcCovering"]) {
        return None;
    }
    let of = |e: Entity<'_>| {
        e.inverse("HasAssociations")
            .into_iter()
            .filter(|r| r.is_a("IfcRelAssociatesMaterial"))
            .filter_map(|r| r.get_entity("RelatingMaterial"))
            .find_map(|m| {
                let set = m.get_entity("ForLayerSet").unwrap_or(m);
                let layers = set.get_entities("MaterialLayers");
                let all: Option<Vec<f64>> =
                    layers.iter().map(|l| l.get_f64("LayerThickness")).collect();
                all.filter(|v| !v.is_empty()).map(|v| v.iter().sum())
            })
    };
    of(e).or_else(|| of(type_of(e)?))
}

/// Measures reported in the file, in SI, and where they came from
/// (`Qto_DoorBaseQuantities.Width`, `OverallWidth`, material layers). The
/// element's quantities take priority, then those of the type and finally the
/// rest.
pub fn stated_measures(e: Entity<'_>, units: &ProjectUnits) -> Vec<(Measure, f64, String)> {
    let mut sets: Vec<Entity<'_>> = e
        .inverse("IsDefinedBy")
        .into_iter()
        .filter(|r| r.is_a("IfcRelDefinesByProperties"))
        .flat_map(|r| r.get_entities("RelatingPropertyDefinition"))
        .collect();
    if let Some(t) = type_of(e) {
        sets.extend(t.get_entities("HasPropertySets"));
    }
    let quantities: Vec<(String, Entity<'_>)> = sets
        .into_iter()
        .filter(|s| s.is_a("IfcElementQuantity"))
        .flat_map(|s| {
            let set = s.name().unwrap_or_default();
            s.get_entities("Quantities")
                .into_iter()
                .map(move |q| (set.clone(), q))
        })
        .collect();

    let valid = |v: f64| (v.is_finite() && v > 0.0).then_some(v);
    let mut out = Vec::new();
    for m in Measure::ALL {
        let (wanted, attribute) = names(e, m);
        let (class, value, unit_type) = m.quantity();
        let from_quantity = wanted.iter().find_map(|name| {
            quantities.iter().find_map(|(set, q)| {
                if !q.is_a(class) || q.name().as_deref() != Some(name) {
                    return None;
                }
                let scale = q
                    .get_entity("Unit")
                    .and_then(|u| unit_to_si(&u))
                    .or_else(|| units.scale(unit_type))
                    .unwrap_or(1.0);
                Some((valid(q.get_f64(value)? * scale)?, format!("{set}.{name}")))
            })
        });
        let found = from_quantity.or_else(|| {
            let (v, source) = match (attribute, m) {
                (Some(a), _) => (e.get_f64(a)?, a),
                (None, Measure::Thickness) => (layers_thickness(e)?, t!("origin-layers")),
                _ => return None,
            };
            Some((valid(v * units.length_scale)?, source.to_owned()))
        });
        if let Some((v, source)) = found {
            out.push((m, v, source));
        }
    }
    let of = |m: Measure| out.iter().find(|(k, ..)| *k == m).map(|(_, v, _)| *v);
    if is_opening_filler(e)
        && of(Measure::Area).is_none()
        && let (Some(w), Some(h)) = (of(Measure::Width), of(Measure::Height))
    {
        out.push((Measure::Area, w * h, t!("origin-width-height").to_owned()));
    }
    out
}

/// Spaces the file links to a door or window (`IfcRelSpaceBoundary`), and
/// whether the boundary is external. The relationship may be on the hole in the
/// wall.
pub fn stated_rooms(e: Entity<'_>) -> Vec<(EntityId, bool)> {
    let openings = e
        .inverse("FillsVoids")
        .into_iter()
        .filter_map(|r| r.get_entity("RelatingOpeningElement"));
    let mut out: Vec<(EntityId, bool)> = Vec::new();
    for r in std::iter::once(e)
        .chain(openings)
        .flat_map(|e| e.inverse("ProvidesBoundaries"))
    {
        let Some(room) = r.get_entity("RelatingSpace").filter(|s| s.is_a("IfcSpace")) else {
            continue;
        };
        let external = r
            .get_enum("InternalOrExternalBoundary")
            .is_some_and(|v| v.starts_with("EXTERNAL"));
        match out.iter_mut().find(|(id, _)| *id == room.id()) {
            Some(known) => known.1 |= external,
            None => out.push((room.id(), external)),
        }
    }
    out
}

#[cfg(test)]
#[path = "measures_tests.rs"]
mod tests;
