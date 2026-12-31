//! IFC classes for whoever reads: their names, and what changing the class of
//! some elements does.

use std::collections::BTreeMap;

use clareza_edit::{ClassTarget, ReclassPlan};
use clareza_i18n::t;

use crate::scene::ModelId;

/// Name of the most common classes, in the language of the program (plural, for
/// groups).
pub fn class_label(class: &str) -> String {
    let s = match class {
        "IfcWall" | "IfcWallStandardCase" => t!("class-wall"),
        "IfcCurtainWall" => t!("class-curtain-wall"),
        "IfcSlab" => t!("class-slab"),
        "IfcRoof" => t!("class-roof"),
        "IfcChimney" => t!("class-chimney"),
        "IfcDoor" => t!("class-door"),
        "IfcWindow" => t!("class-window"),
        "IfcColumn" => t!("class-column"),
        "IfcBeam" => t!("class-beam"),
        "IfcMember" => t!("class-member"),
        "IfcPlate" => t!("class-plate"),
        "IfcStair" => t!("class-stair"),
        "IfcStairFlight" => t!("class-stair-flight"),
        "IfcRamp" => t!("class-ramp"),
        "IfcRailing" => t!("class-railing"),
        "IfcCovering" => t!("class-covering"),
        "IfcFooting" => t!("class-footing"),
        "IfcPile" => t!("class-pile"),
        "IfcSpace" => t!("class-space"),
        "IfcFurnishingElement" | "IfcFurniture" => t!("class-furniture"),
        "IfcBuildingElementProxy" => t!("class-proxy"),
        "IfcPipeSegment" => t!("class-pipe"),
        "IfcPipeFitting" => t!("class-pipe-fitting"),
        "IfcDuctSegment" => t!("class-duct"),
        "IfcDuctFitting" => t!("class-duct-fitting"),
        "IfcCableCarrierSegment" => t!("class-cable-tray"),
        "IfcCableCarrierFitting" => t!("class-cable-tray-fitting"),
        "IfcFlowTerminal" | "IfcSanitaryTerminal" | "IfcAirTerminal" => t!("class-terminal"),
        "IfcValve" => t!("class-valve"),
        "IfcFlowController" => t!("class-controller"),
        "IfcLightFixture" => t!("class-light"),
        "IfcGeographicElement" => t!("class-landscape"),
        "IfcOpeningElement" => t!("class-opening"),
        "IfcReinforcingBar" => t!("class-rebar"),
        "IfcGrid" => t!("class-grid"),
        "IfcTransportElement" => t!("class-transport"),
        "IfcDistributionElement" => t!("class-distribution"),
        "IfcElectricAppliance" => t!("class-appliance"),
        "IfcMechanicalFastener" => t!("class-fastener"),
        "IfcAnnotation" => t!("class-annotation"),
        "IfcDiscreteAccessory" => t!("class-accessory"),
        "IfcElementAssembly" => t!("class-assembly"),
        "IfcBuildingElementPart" => t!("class-part"),
        "IfcReinforcingMesh" => t!("class-mesh"),
        "IfcReferent" => t!("class-referent"),
        "IfcBearing" => t!("class-bearing"),
        "IfcCourse" => t!("class-course"),
        "IfcProtectiveDevice" => t!("class-protective"),
        "IfcShadingDevice" => t!("class-shading"),
        "IfcTank" | "IfcFlowStorageDevice" => t!("class-tank"),
        "IfcAlignment" => t!("class-alignment"),
        "IfcSignal" => t!("class-signal"),
        "IfcFlowSegment" => t!("class-flow-segment"),
        "IfcFlowFitting" => t!("class-flow-fitting"),
        "IfcFlowMovingDevice" => t!("class-flow-moving"),
        "IfcVirtualElement" => t!("class-virtual"),
        "IfcGeotechnicalStratum" => t!("class-stratum"),
        _ => return class.strip_prefix("Ifc").unwrap_or(class).to_string(),
    };
    s.to_string()
}

/// Summary of the plans of all models, as `(is warning, text)` lines.
pub fn describe(plans: &[(ModelId, ReclassPlan)], class: &str) -> Vec<(bool, String)> {
    let sum = |f: fn(&ReclassPlan) -> usize| plans.iter().map(|(_, p)| f(p)).sum::<usize>();
    let mut out = Vec::new();
    let mut line = |n: usize, warn: bool, text: &dyn Fn(usize) -> String| {
        if n > 0 {
            out.push((warn, text(n)));
        }
    };
    line(sum(|p| p.already), false, &|n| {
        t!("reclass-already", n = n, class = class)
    });
    line(sum(|p| p.types_converted), false, &|n| {
        t!("reclass-types-converted", n = n)
    });
    line(sum(|p| p.types_copied), false, &|n| {
        t!("reclass-types-copied", n = n)
    });
    line(sum(|p| p.psets_renamed), false, &|n| {
        t!("reclass-psets-renamed", n = n)
    });
    let mut lost: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, p) in plans {
        for (a, n) in &p.lost {
            *lost.entry(a).or_default() += n;
        }
    }
    for (a, n) in lost {
        line(n, true, &|n| t!("reclass-lost", n = n, a = a));
    }
    let mut lost: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, p) in plans {
        for (a, n) in &p.lost_in_types {
            *lost.entry(a).or_default() += n;
        }
    }
    for (a, n) in lost {
        line(n, true, &|n| t!("reclass-lost-types", n = n, a = a));
    }
    line(sum(|p| p.blocked.len()), true, &|n| {
        t!("reclass-blocked", n = n)
    });
    out
}

/// Classes that exist in the schema of all the selected models.
pub fn common_targets(mut lists: impl Iterator<Item = Vec<ClassTarget>>) -> Vec<ClassTarget> {
    let mut out = lists.next().unwrap_or_default();
    for l in lists {
        // `PredefinedType` varies with the schema: only the common values work,
        // and a different list is left with no options (the current value is
        // kept).
        out.retain_mut(|t| {
            let Some(o) = l.iter().find(|o| o.class == t.class) else {
                return false;
            };
            if o.predefined != t.predefined {
                t.predefined = &[];
            }
            true
        });
    }
    out
}

#[cfg(test)]
#[path = "classes_tests.rs"]
mod tests;
