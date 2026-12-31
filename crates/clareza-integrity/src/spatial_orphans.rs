//! Check of the spatial structure (`IfcProject`, elements outside the tree) and
//! orphan entities (not referenced by any other instance).

use clareza_i18n::t;
use std::collections::HashSet;

use clareza_model::{Entity, EntityId, IfcModel};

use crate::{Category, Finding, Severity};

pub fn check(model: &IfcModel, check_spatial: bool, check_orphans: bool, out: &mut Vec<Finding>) {
    if check_spatial {
        check_spatial_structure(model, out);
    }
    if check_orphans {
        check_orphan_entities(model, out);
    }
}

fn check_spatial_structure(model: &IfcModel, out: &mut Vec<Finding>) {
    let projects = model.instances_of("IfcProject", true);
    if projects.is_empty() {
        out.push(Finding {
            severity: Severity::Error,
            category: Category::Spatial,
            code: "NO_PROJECT",
            entity: None,
            class: Some("IfcProject".into()),
            rule: None,
            line: None,
            message: t!("integrity-no-project").into(),
        });
    } else if projects.len() > 1 {
        let ids: Vec<String> = projects.iter().map(|p| format!("#{}", p.id())).collect();
        out.push(Finding {
            severity: Severity::Error,
            category: Category::Spatial,
            code: "MULTIPLE_PROJECTS",
            entity: Some(projects[1].id()),
            class: Some("IfcProject".into()),
            rule: None,
            line: None,
            message: t!(
                "integrity-projects",
                n = projects.len(),
                ids = ids.join(", ")
            ),
        });
    }

    // Collects everything reachable from the IfcProject(s) through
    // decomposition, nesting (IfcRelNests) and spatial containment.
    let mut visited: HashSet<EntityId> = HashSet::new();
    let mut stack: Vec<Entity<'_>> = projects;
    while let Some(cur) = stack.pop() {
        if !visited.insert(cur.id()) {
            continue;
        }
        for rel in cur.referrers_via_name("IfcRelAggregates", "RelatingObject") {
            stack.extend(rel.get_entities("RelatedObjects"));
        }
        for rel in cur.referrers_via_name("IfcRelNests", "RelatingObject") {
            stack.extend(rel.get_entities("RelatedObjects"));
        }
        for rel in cur.referrers_via_name("IfcRelContainedInSpatialStructure", "RelatingStructure")
        {
            stack.extend(rel.get_entities("RelatedElements"));
        }
        // Openings (IfcRelVoidsElement) and their fillings (IfcRelFillsElement)
        // are part of the host element.
        for rel in cur.referrers_via_name("IfcRelVoidsElement", "RelatingBuildingElement") {
            if let Some(op) = rel.get_entity("RelatedOpeningElement") {
                stack.push(op);
            }
        }
        for rel in cur.referrers_via_name("IfcRelFillsElement", "RelatingOpeningElement") {
            if let Some(fill) = rel.get_entity("RelatedBuildingElement") {
                stack.push(fill);
            }
        }
        // Projections (`IfcProjectionElement`), surface features
        // (`IfcSurfaceFeature`) and distribution ports belong to the host
        // element through their own relationships.
        for rel in cur.referrers_via_name("IfcRelProjectsElement", "RelatingElement") {
            if let Some(feat) = rel.get_entity("RelatedFeatureElement") {
                stack.push(feat);
            }
        }
        for rel in cur.referrers_via_name("IfcRelAdheresToElement", "RelatingElement") {
            stack.extend(rel.get_entities("RelatedSurfaceFeatures"));
        }
        for rel in cur.referrers_via_name("IfcRelConnectsPortToElement", "RelatedElement") {
            if let Some(port) = rel.get_entity("RelatingPort") {
                stack.push(port);
            }
        }
    }

    // Spatial elements or building elements/products disconnected from the
    // tree.
    for e in model.instances_of("IfcProduct", true) {
        if visited.contains(&e.id()) {
            continue;
        }
        // Openings without a host or purely auxiliary annotation/grid elements:
        if e.is_a("IfcFeatureElementSubtraction") {
            // If it was not reached, it may be a loose opening without
            // IfcRelVoidsElement.
            if e.referrers_via_name("IfcRelVoidsElement", "RelatedOpeningElement")
                .is_empty()
            {
                out.push(Finding {
                    severity: Severity::Warning,
                    category: Category::Spatial,
                    code: "UNPLACED_PRODUCT",
                    entity: Some(e.id()),
                    class: Some(e.class().to_owned()),
                    rule: None,
                    line: None,
                    message: t!("integrity-loose-opening").into(),
                });
            }
            continue;
        }
        if e.is_a("IfcSpatialElement") || e.is_a("IfcSpatialStructureElement") {
            out.push(Finding {
                severity: Severity::Warning,
                category: Category::Spatial,
                code: "UNPLACED_SPATIAL",
                entity: Some(e.id()),
                class: Some(e.class().to_owned()),
                rule: None,
                line: None,
                message: t!("integrity-spatial-outside", class = e.class()),
            });
            continue;
        }
        // The parts and the loads of an analysis model are in its groups, not
        // in a storey.
        if (e.is_a("IfcStructuralItem") || e.is_a("IfcStructuralActivity"))
            && !(e.referrers_via_name("IfcRelAssignsToGroup", "RelatedObjects")).is_empty()
        {
            continue;
        }
        // Space boundary: being linked to the spaces is enough.
        if e.is_a("IfcVirtualElement")
            && !(e.referrers_via_name("IfcRelSpaceBoundary", "RelatedBuildingElement")).is_empty()
        {
            continue;
        }
        if e.is_a("IfcElement") || e.get("Representation").is_some_and(|v| !v.is_null()) {
            out.push(Finding {
                severity: Severity::Warning,
                category: Category::Spatial,
                code: "UNPLACED_PRODUCT",
                entity: Some(e.id()),
                class: Some(e.class().to_owned()),
                rule: None,
                line: None,
                message: t!("integrity-unplaced", class = e.class()),
            });
        }
    }
}

fn check_orphan_entities(model: &IfcModel, out: &mut Vec<Finding>) {
    for pos in 0..model.len() {
        let e = model.entity_at(pos);
        if e.referenced_by().next().is_some() {
            continue;
        }
        if is_valid_root_entity(&e) {
            continue;
        }
        out.push(Finding {
            severity: Severity::Warning,
            category: Category::Spatial,
            code: "ORPHAN_ENTITY",
            entity: Some(e.id()),
            class: Some(e.class().to_owned()),
            rule: None,
            line: None,
            message: t!("integrity-orphan").to_string(),
        });
    }
}

/// Entities that legitimately sit at the root of the graph (no other instance
/// needs to point to them in a valid IFC).
fn is_valid_root_entity(e: &Entity<'_>) -> bool {
    e.is_a("IfcProject")
        || e.is_a("IfcContext")
        || e.is_a("IfcRelationship")
        || e.is_a("IfcResourceLevelRelationship")
        || e.is_a("IfcCoordinateOperation")
        || e.is_a("IfcGeometricRepresentationSubContext")
        || e.is_a("IfcShapeAspect")
        || e.is_a("IfcStyledItem")
        || e.is_a("IfcPresentationLayerAssignment")
        || e.is_a("IfcMaterialDefinitionRepresentation")
        || e.is_a("IfcMaterialClassificationRelationship")
        || e.is_a("IfcExtendedProperties")
        || e.is_a("IfcMaterialProperties")
        || e.is_a("IfcProfileProperties")
        || e.is_a("IfcTextureCoordinate")
        || e.is_a("IfcIndexedColourMap")
        || e.is_a("IfcExternalReferenceRelationship")
        || e.is_a("IfcResourceApprovalRelationship")
        || e.is_a("IfcResourceConstraintRelationship")
        || e.is_a("IfcPropertyDependencyRelationship")
        || e.is_a("IfcOrganizationRelationship")
        || e.is_a("IfcDocumentInformationRelationship")
        || e.is_a("IfcApprovalRelationship")
}
