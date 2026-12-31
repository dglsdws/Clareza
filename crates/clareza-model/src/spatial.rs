//! Spatial structure: project → site → building → storey → elements.

use std::collections::HashSet;

use clareza_step::EntityId;

use crate::entity::Entity;
use crate::model::IfcModel;

/// Node of the model tree. Holds no reference to the model, so the UI can keep
/// it independently of the model.
#[derive(Debug, Clone, PartialEq)]
pub struct SpatialNode {
    pub id: EntityId,
    pub class: String,
    pub name: Option<String>,
    /// `LongName` of spatial elements (e.g. "Pavimento Térreo").
    pub long_name: Option<String>,
    /// Storey elevation (`IfcBuildingStorey.Elevation`), in project units.
    pub elevation: Option<f64>,
    pub is_spatial: bool,
    pub children: Vec<SpatialNode>,
}

impl SpatialNode {
    /// Display text: the name, or the long name, or the class.
    pub fn label(&self) -> String {
        match (&self.name, &self.long_name) {
            (Some(n), Some(l)) if !n.is_empty() && !l.is_empty() && n != l => format!("{n} — {l}"),
            (Some(n), _) if !n.is_empty() => n.clone(),
            (_, Some(l)) if !l.is_empty() => l.clone(),
            _ => self.class.clone(),
        }
    }

    /// Number of nodes in the subtree, including this one.
    pub fn count(&self) -> usize {
        1 + self.children.iter().map(SpatialNode::count).sum::<usize>()
    }

    /// Walks the subtree depth-first.
    pub fn walk<'a>(&'a self, f: &mut impl FnMut(&'a SpatialNode)) {
        f(self);
        for c in &self.children {
            c.walk(f);
        }
    }
}

/// Complete spatial tree.
#[derive(Debug, Clone, Default)]
pub struct SpatialTree {
    /// Root (`IfcProject`), if there is one.
    pub root: Option<SpatialNode>,
    /// Products with geometry that are nowhere in the spatial structure.
    pub unplaced: Vec<EntityId>,
}

impl IfcModel {
    /// Builds the spatial tree from the `IfcProject`, following decompositions
    /// (`IfcRelAggregates`) and containments
    /// (`IfcRelContainedInSpatialStructure`).
    pub fn spatial_tree(&self) -> SpatialTree {
        let mut visited = HashSet::new();
        let root = self.project().map(|p| build_node(p, 1, &mut visited));

        let unplaced = self
            .instances_of("IfcProduct", true)
            .into_iter()
            .filter(|e| !visited.contains(&e.id()))
            .filter(|e| !e.is_a("IfcFeatureElementSubtraction"))
            .filter(|e| e.get("Representation").is_some_and(|v| !v.is_null()))
            .map(|e| e.id())
            .collect();

        SpatialTree { root, unplaced }
    }
}

/// Real models stay below 20 levels. The tree is walked recursively everywhere,
/// so thousands of nested sites would overflow the stack.
const MAX_LEVELS: usize = 64;

fn build_node(e: Entity<'_>, level: usize, visited: &mut HashSet<EntityId>) -> SpatialNode {
    visited.insert(e.id());

    let mut spatial_children = Vec::new();
    let mut element_children = Vec::new();

    let mut add = |node: SpatialNode| {
        if node.is_spatial {
            spatial_children.push(node);
        } else {
            element_children.push(node);
        }
    };

    if level + 1 < MAX_LEVELS {
        for child in children_of(e) {
            if !visited.contains(&child.id()) {
                add(build_node(child, level + 1, visited));
            }
        }
    } else {
        // Last level: everything below comes side by side, so nothing is lost.
        let mut queue = children_of(e);
        while let Some(child) = queue.pop() {
            if visited.insert(child.id()) {
                queue.extend(children_of(child));
                add(node_of(child, Vec::new()));
            }
        }
    }

    // Storeys by elevation; elements by class and name.
    spatial_children.sort_by(|a, b| {
        a.elevation
            .unwrap_or(f64::NEG_INFINITY)
            .total_cmp(&b.elevation.unwrap_or(f64::NEG_INFINITY))
            .then_with(|| a.label().cmp(&b.label()))
    });
    element_children.sort_by(|a, b| {
        a.class
            .cmp(&b.class)
            .then_with(|| a.label().cmp(&b.label()))
    });
    spatial_children.extend(element_children);
    node_of(e, spatial_children)
}

/// Aggregations (`IsDecomposedBy`), IFC4+ nestings (`IsNestedBy`, IfcRelNests)
/// and, for a place, what it contains.
fn children_of(e: Entity<'_>) -> Vec<Entity<'_>> {
    let mut out = Vec::new();
    for inv in ["IsDecomposedBy", "IsNestedBy"] {
        for rel in e.inverse(inv) {
            out.extend(rel.get_entities("RelatedObjects"));
        }
    }
    if is_spatial(e) {
        for rel in e.inverse("ContainsElements") {
            out.extend(rel.get_entities("RelatedElements"));
        }
    }
    out
}

fn is_spatial(e: Entity<'_>) -> bool {
    e.is_a("IfcSpatialElement") || e.is_a("IfcSpatialStructureElement")
}

fn node_of(e: Entity<'_>, children: Vec<SpatialNode>) -> SpatialNode {
    let is_spatial = is_spatial(e);
    SpatialNode {
        id: e.id(),
        class: e.class().to_string(),
        name: e.name(),
        long_name: if is_spatial {
            e.get_str("LongName")
        } else {
            None
        },
        elevation: if e.is_a("IfcBuildingStorey") {
            e.get_f64("Elevation")
        } else {
            None
        },
        is_spatial,
        children,
    }
}
