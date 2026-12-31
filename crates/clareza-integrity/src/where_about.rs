//! What the most common `WHERE` rules ask and what their violation causes, in
//! plain words: the code of a rule says nothing to whoever coordinates.

use clareza_i18n::t;

/// `rule` is written `IfcClass.Rule`. `None`: a rule that rarely fails and has
/// no explanation yet.
pub fn rule_about(rule: &str) -> Option<&'static str> {
    let (owner, name) = rule.split_once('.')?;
    // The same rule in many classes.
    match name {
        // In `IfcEvent`, the rule with this name is another one.
        "CorrectTypeAssigned" if owner != "IfcEvent" => return Some(t!("where-type-class")),
        "CorrectPredefinedType" => return Some(t!("where-user-defined")),
        _ => {}
    }
    Some(match rule {
        "IfcProject.WR31"
        | "IfcProject.HasName"
        | "IfcBuildingElementProxy.WR1"
        | "IfcBuildingElementProxy.HasObjectName"
        | "IfcTypeObject.WR1"
        | "IfcTypeObject.NameRequired"
        | "IfcPropertySet.WR31"
        | "IfcPropertySet.ExistsName"
        | "IfcProxy.WR1"
        | "IfcTask.WR3"
        | "IfcTask.HasName" => t!("where-name"),
        "IfcAddress.WR1" | "IfcEvent.CorrectTypeAssigned" => t!("where-user-defined"),
        "IfcDerivedUnit.WR1" => t!("where-derived-unit"),
        "IfcNamedUnit.WR1" => t!("where-unit-dimensions"),
        "IfcUnitAssignment.WR01" => t!("where-unit-repeated"),
        "IfcGeometricRepresentationContext.North2D" => t!("where-north"),
        "IfcDimensionCount.WR1" => t!("where-dimension-count"),
        "IfcCompoundPlaneAngleMeasure.WR1"
        | "IfcCompoundPlaneAngleMeasure.WR2"
        | "IfcCompoundPlaneAngleMeasure.WR3"
        | "IfcCompoundPlaneAngleMeasure.WR4"
        | "IfcCompoundPlaneAngleMeasure.MinutesInRange"
        | "IfcCompoundPlaneAngleMeasure.SecondsInRange"
        | "IfcCompoundPlaneAngleMeasure.MicrosecondsInRange"
        | "IfcCompoundPlaneAngleMeasure.ConsistentSign" => t!("where-angle"),
        "IfcShapeRepresentation.WR24" | "IfcShapeRepresentation.CorrectItemsForType" => {
            t!("where-shape-items")
        }
        "IfcShapeRepresentation.WR23" | "IfcShapeRepresentation.HasRepresentationType" => {
            t!("where-shape-kind")
        }
        "IfcShapeRepresentation.WR21" | "IfcShapeRepresentation.CorrectContext" => {
            t!("where-shape-context")
        }
        "IfcShapeModel.WR11" => t!("where-shape-owner"),
        "IfcProduct.WR1"
        | "IfcProduct.PlacementForShapeRepresentation"
        | "IfcPositioningElement.HasPlacement" => t!("where-position"),
        "IfcAxis2Placement3D.WR5" | "IfcAxis2Placement3D.AxisAndRefDirProvision" => {
            t!("where-axes")
        }
        "IfcArbitraryOpenProfileDef.WR12" | "IfcArbitraryClosedProfileDef.WR1" => {
            t!("where-profile-flat")
        }
        "IfcAdvancedFace.ApplicableEdgeCurves" => t!("where-face-edges"),
        "IfcEdgeLoop.WR1"
        | "IfcEdgeLoop.WR2"
        | "IfcEdgeLoop.IsClosed"
        | "IfcEdgeLoop.IsContinuous" => t!("where-edge-loop"),
        "IfcCompositeCurve.WR41" | "IfcCompositeCurve.CurveContinuous" => t!("where-curve-end"),
        "IfcIndexedPolyCurve.Consecutive" => t!("where-curve-pieces"),
        "IfcDirectrixCurveSweptAreaSolid.DirectrixBounded" => t!("where-path-end"),
        "IfcGridAxis.WR2" => t!("where-grid-axis"),
        "IfcPropertySet.WR32"
        | "IfcPropertySet.UniquePropertyNames"
        | "IfcComplexProperty.WR22" => t!("where-same-property"),
        "IfcObject.UniquePropertySetNames" | "IfcTypeObject.UniquePropertySetNames" => {
            t!("where-same-set")
        }
        "IfcElementQuantity.UniqueQuantityNames"
        | "IfcPhysicalComplexQuantity.UniqueQuantityNames" => t!("where-same-quantity"),
        "IfcPropertyBoundedValue.WR22" => t!("where-range"),
        "IfcQuantityLength.WR22"
        | "IfcQuantityArea.WR22"
        | "IfcQuantityVolume.WR22"
        | "IfcQuantityWeight.WR22"
        | "IfcQuantityTime.WR22"
        | "IfcQuantityCount.WR21" => t!("where-quantity-negative"),
        "IfcPositiveLengthMeasure.WR1"
        | "IfcPositiveRatioMeasure.WR1"
        | "IfcPositivePlaneAngleMeasure.WR1"
        | "IfcPositiveInteger.WR1" => t!("where-positive"),
        "IfcNonNegativeLengthMeasure.NotNegative" => t!("where-not-negative"),
        "IfcOwnerHistory.CorrectChangeAction" => t!("where-change-date"),
        "IfcPerson.WR1" | "IfcPerson.IdentifiablePerson" => t!("where-person"),
        "IfcPostalAddress.WR1" => t!("where-address"),
        "IfcWallStandardCase.WR1" | "IfcWallStandardCase.HasMaterialLayerSetUsage" => {
            t!("where-wall-layers")
        }
        "IfcBuildingElement.MaxOneMaterialAssociation" => t!("where-one-material"),
        "IfcRelAssociatesMaterial.AllowedElements" => t!("where-material-target"),
        "IfcPresentationLayerWithStyle.ApplicableOnlyToItems" => t!("where-layer-items"),
        "IfcSpatialStructureElement.WR41" => t!("where-place-parent"),
        "IfcRelContainedInSpatialStructure.WR31" => t!("where-place-contained"),
        "IfcRelSpaceBoundary.WR1" | "IfcRelSpaceBoundary.CorrectPhysOrVirt" => {
            t!("where-space-boundary")
        }
        _ => return None,
    })
}

#[cfg(test)]
#[path = "where_about_tests.rs"]
mod tests;
