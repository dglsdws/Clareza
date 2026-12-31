//! Geometry of the whole model: picks each product's representation, converts
//! the items in parallel and generates the final meshes in `f32`.

use clareza_i18n::t;
use clareza_model::{Entity, EntityId, IfcModel};
use glam::{DMat4, DVec3};
use rayon::prelude::*;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::GeomError;
use crate::boolean::subtract_all;
use crate::budget::Budget;
use crate::curve::{KernelSettings, with_settings};
use crate::items::{ItemFailure, ItemMesh, representation_items};
use crate::lines::{drawn_by_design, product_lines};
use crate::mesh::Mesh;
use crate::placement::object_placement;
use crate::style::{Rgba, default_color, default_line_color, material_color};

/// Progress of a model conversion (products completed out of `total`).
#[derive(Debug, Default)]
pub struct BuildProgress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
}

/// Part of an element with a single color. Vertices not shared between
/// triangles (flat shading), in meters, relative to [`ModelGeometry::origin`].
#[derive(Debug, Clone, Default)]
pub struct MeshPart {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
    pub color: Rgba,
}

/// Polyline with a single color, in meters, relative to
/// [`ModelGeometry::origin`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinePart {
    pub points: Vec<[f32; 3]>,
    pub color: Rgba,
}

/// Volume of air: drawn, it would cover the building it is in.
pub fn is_volume(e: Entity<'_>) -> bool {
    e.is_a("IfcSpace") || ZONES.iter().any(|z| e.is_a(z))
}

/// Volumes that hold several spaces, or the outside of the building.
const ZONES: [&str; 2] = ["IfcSpatialZone", "IfcExternalSpatialElement"];

/// Geometry of an IFC product.
#[derive(Debug, Clone, Default)]
pub struct ElementMesh {
    pub id: EntityId,
    pub class: String,
    pub parts: Vec<MeshPart>,
    /// Only for those without `parts`: alignment, site line, lot boundary. It
    /// shows and can be selected, but has no volume and is not part of clash.
    pub lines: Vec<LinePart>,
    /// `false` for elements normally hidden ([`is_volume`]).
    pub default_visible: bool,
    /// Very far from the others (a part forgotten at point zero of a model in
    /// map coordinates): left out of the framing.
    pub far_away: bool,
    /// Bounding box (min, max), relative to [`ModelGeometry::origin`].
    pub bounds: ([f32; 3], [f32; 3]),
}

impl ElementMesh {
    /// Volume that holds spaces, instead of being one.
    pub fn is_zone(&self) -> bool {
        ZONES.iter().any(|z| self.class.eq_ignore_ascii_case(z))
    }

    /// There is something to show in 3D: surfaces or lines.
    pub fn is_drawn(&self) -> bool {
        !self.parts.is_empty() || !self.lines.is_empty()
    }

    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.indices.len() / 3).sum()
    }
}

/// Failure to generate the geometry of a product (or of one of its items).
#[derive(Debug, Clone)]
pub struct GeomFailure {
    pub product: EntityId,
    pub product_class: String,
    /// Item that failed; `None` if the failure was in the product (e.g.
    /// placement).
    pub item: Option<EntityId>,
    pub item_class: Option<String>,
    pub error: GeomError,
}

/// Geometry of a model.
#[derive(Debug, Clone, Default)]
pub struct ModelGeometry {
    /// Local origin, in meters, in the file coordinates. Adding it to the mesh
    /// positions gives the real coordinate.
    pub origin: DVec3,
    pub elements: Vec<ElementMesh>,
    pub failures: Vec<GeomFailure>,
    /// Factor applied to convert the file units to meters.
    pub length_scale: f64,
}

impl ModelGeometry {
    /// Changes the origin to `new_origin` (meters), shifting all meshes, so
    /// that several models share the same coordinate system.
    pub fn rebase(&mut self, new_origin: DVec3) {
        let d = (self.origin - new_origin).as_vec3().to_array();
        self.origin = new_origin;
        if d == [0.0; 3] {
            return;
        }
        let shift = |p: &mut [f32; 3]| {
            for (c, dc) in p.iter_mut().zip(d) {
                *c += dc;
            }
        };
        for el in &mut self.elements {
            for part in &mut el.parts {
                part.positions.iter_mut().for_each(shift);
            }
            for line in &mut el.lines {
                line.points.iter_mut().for_each(shift);
            }
            shift(&mut el.bounds.0);
            shift(&mut el.bounds.1);
        }
    }

    pub fn triangle_count(&self) -> usize {
        self.elements.iter().map(ElementMesh::triangle_count).sum()
    }

    /// Bounding box of the elements visible by default, relative to the origin,
    /// without those very far from the others.
    pub fn bounds(&self) -> Option<([f32; 3], [f32; 3])> {
        self.elements
            .iter()
            // Without mesh or parts the box is empty (min > max).
            .filter(|e| e.default_visible && !e.far_away && e.bounds.0[0] <= e.bounds.1[0])
            .map(|e| e.bounds)
            .reduce(|a, b| {
                (
                    [a.0[0].min(b.0[0]), a.0[1].min(b.0[1]), a.0[2].min(b.0[2])],
                    [a.1[0].max(b.1[0]), a.1[1].max(b.1[1]), a.1[2].max(b.1[2])],
                )
            })
    }
}

/// Meshes of a product in the file's global coordinates (file units), by color.
pub struct ProductMeshes {
    pub meshes: Vec<(Mesh, Rgba)>,
    /// Only when there is no mesh.
    pub lines: Vec<(Vec<DVec3>, Rgba)>,
    pub failures: Vec<GeomFailure>,
}

/// Classes that are not drawn (openings are cuts, not objects).
fn skip_product(p: Entity<'_>) -> bool {
    p.is_a("IfcFeatureElementSubtraction") || p.is_a("IfcGrid")
}

/// Picks the main 3D representation: "Body", then "Facetation", then any other
/// that is not clearly 2D/auxiliary.
pub fn body_representations(product: Entity<'_>) -> Vec<Entity<'_>> {
    let Some(shape) = product.get_entity("Representation") else {
        return Vec::new();
    };
    let reps = shape.get_entities("Representations");
    let ident = |r: &Entity<'_>| r.get_str("RepresentationIdentifier").unwrap_or_default();
    for wanted in ["Body", "Facetation"] {
        let found: Vec<_> = reps
            .iter()
            .copied()
            .filter(|r| ident(r).eq_ignore_ascii_case(wanted))
            .collect();
        if !found.is_empty() {
            return detailed_only(found);
        }
    }
    const AUXILIARY: &[&str] = &[
        "Axis",
        "FootPrint",
        "Box",
        "Annotation",
        "Profile",
        "Clearance",
        "Lighting",
        "Reference",
    ];
    reps.into_iter()
        .filter(|r| !AUXILIARY.iter().any(|a| ident(r).eq_ignore_ascii_case(a)))
        .filter(|r| {
            let ty = r.get_str("RepresentationType").unwrap_or_default();
            !matches!(
                ty.as_str(),
                "Curve2D"
                    | "Curve3D"
                    | "Curve"
                    | "Point"
                    | "PointCloud"
                    | "Annotation2D"
                    | "GeometricCurveSet"
                    | "BoundingBox"
            )
        })
        .collect()
}

/// The same element in more than one view (old DDS-CAD writes the box in "model
/// view" and the actual window in "detail view"): only the detailed one. Two
/// shapes in the same view, as Revit writes them, are parts of the element and
/// both count.
fn detailed_only(reps: Vec<Entity<'_>>) -> Vec<Entity<'_>> {
    let detailed = |r: &Entity<'_>| {
        r.get_entity("ContextOfItems")
            .and_then(|c| c.get_str("ContextType"))
            .is_some_and(|t| t.eq_ignore_ascii_case("detail view"))
    };
    if reps.iter().any(detailed) {
        reps.into_iter().filter(detailed).collect()
    } else {
        reps
    }
}

/// Converts a product into meshes (file global coordinates, file units).
pub fn product_meshes(product: Entity<'_>) -> ProductMeshes {
    let mut failures = Vec::new();
    let fail_product = |error: GeomError| GeomFailure {
        product: product.id(),
        product_class: product.class().to_string(),
        item: None,
        item_class: None,
        error,
    };

    let placement = match product.get_entity("ObjectPlacement") {
        Some(p) => match object_placement(p) {
            Ok(m) => m,
            Err(e) => {
                failures.push(fail_product(e));
                return ProductMeshes {
                    meshes: Vec::new(),
                    lines: Vec::new(),
                    failures,
                };
            }
        },
        None => DMat4::IDENTITY,
    };

    let mut items: Vec<ItemMesh> = Vec::new();
    let mut item_failures: Vec<ItemFailure> = Vec::new();
    // From an annotation only the lines matter (markings and site lines).
    if !product.is_a("IfcAnnotation") {
        for rep in body_representations(product) {
            representation_items(rep, &placement, None, &mut items, &mut item_failures, 0);
        }
    }
    let mut lines = Vec::new();
    if items.is_empty() && item_failures.is_empty() {
        let (found, failed) = product_lines(product, &placement);
        let fallback = default_line_color(product);
        lines.extend(
            found
                .into_iter()
                .map(|l| (l.points, l.color.unwrap_or(fallback))),
        );
        item_failures = failed;
    }
    failures.extend(item_failures.into_iter().map(|f| GeomFailure {
        product: product.id(),
        product_class: product.class().to_string(),
        item: Some(f.item),
        item_class: Some(f.class),
        error: f.error,
    }));

    // Color: item style > material > class default. Groups by color.
    let fallback = material_color(product).unwrap_or_else(|| default_color(product));
    let mut meshes: Vec<(Mesh, Rgba)> = Vec::new();
    for ItemMesh { mesh, color } in items {
        let color = color.unwrap_or(fallback);
        match meshes.iter_mut().find(|(_, c)| *c == color) {
            Some((m, _)) => m.append(&mesh),
            None => meshes.push((mesh, color)),
        }
    }
    // Applies opening cuts (`IfcRelVoidsElement` → `IfcOpeningElement`).
    if !meshes.is_empty() {
        let openings = opening_meshes(product);
        crate::take_approximations();
        for (host_mesh, _) in &mut meshes {
            subtract_all(host_mesh, &openings);
        }
        let rough = crate::take_approximations().into_iter();
        failures.extend(rough.map(|what| fail_product(GeomError::Approximate(what))));
        meshes.retain(|(m, _)| !m.is_empty());
    }
    ProductMeshes {
        meshes,
        lines,
        failures,
    }
}

/// `product` and the elements it is part of: an opening linked to a wall also
/// applies to the wall's layers (`IfcBuildingElementPart`).
fn with_owners(product: Entity<'_>) -> Vec<Entity<'_>> {
    const MAX_LEVELS: usize = 8;
    let mut out = vec![product];
    while out.len() < MAX_LEVELS
        && let Some(owner) = out[out.len() - 1]
            .referrers_via_name("IfcRelAggregates", "RelatedObjects")
            .into_iter()
            .find_map(|rel| rel.get_entity("RelatingObject"))
        && owner.is_a("IfcElement")
        && !out.contains(&owner)
    {
        out.push(owner);
    }
    out
}

/// Meshes of the openings (`IfcRelVoidsElement`) associated with `product`, in
/// file global coordinates.
fn opening_meshes(product: Entity<'_>) -> Vec<Mesh> {
    let mut out = Vec::new();
    let voids = with_owners(product)
        .into_iter()
        .flat_map(|e| e.referrers_via_name("IfcRelVoidsElement", "RelatingBuildingElement"));
    for rel in voids {
        let Some(opening) = rel.get_entity("RelatedOpeningElement") else {
            continue;
        };
        let placement = match opening.get_entity("ObjectPlacement") {
            Some(p) => match object_placement(p) {
                Ok(m) => m,
                Err(_) => continue,
            },
            None => DMat4::IDENTITY,
        };
        let mut items = Vec::new();
        let mut ignored_failures = Vec::new();
        for rep in body_representations(opening) {
            representation_items(rep, &placement, None, &mut items, &mut ignored_failures, 0);
        }
        for item in items {
            if !item.mesh.is_empty() {
                out.push(item.mesh);
            }
        }
    }
    out
}

/// Kernel settings for a model: 2 mm chord tolerance (in file units) and the
/// angle unit declared in the project.
pub fn model_settings(model: &IfcModel) -> KernelSettings {
    let units = model.units();
    KernelSettings::new(0.002 / units.length_scale, units.scale("PLANEANGLEUNIT"))
}

/// Generates the geometry of all products in the model, in parallel.
pub fn build_model(model: &IfcModel) -> ModelGeometry {
    build_model_with_progress(model, None)
}

/// Like [`build_model`], adding each completed product to `progress` (the total
/// is stored in `progress.total` before starting).
pub fn build_model_with_progress(
    model: &IfcModel,
    progress: Option<&BuildProgress>,
) -> ModelGeometry {
    let units = model.units();
    let scale = units.length_scale;
    let settings = model_settings(model);
    let to_metres = DMat4::from_scale(DVec3::splat(scale));

    let products: Vec<Entity<'_>> = model
        .instances_of("IfcProduct", true)
        .into_iter()
        .filter(|p| !skip_product(*p))
        .filter(|p| p.get("Representation").is_some_and(|v| !v.is_null()) || drawn_by_design(*p))
        .collect();

    if let Some(pr) = progress {
        pr.total.store(products.len(), Ordering::Relaxed);
    }
    let budget = Budget::for_file(model.step().bytes().len());
    let mut results: Vec<(Entity<'_>, ProductMeshes)> = products
        .par_iter()
        .map(|&p| {
            let r = with_settings(settings, || budget.during(|| product_meshes(p)));
            if let Some(pr) = progress {
                pr.done.fetch_add(1, Ordering::Relaxed);
            }
            (p, r)
        })
        .collect();

    // Infinite/NaN coordinate: the element would be silently discarded; becomes
    // a failure.
    for (p, r) in &mut results {
        if (r.meshes.iter().flat_map(|(m, _)| &m.positions))
            .chain(r.lines.iter().flat_map(|(l, _)| l))
            .any(|v| !v.is_finite())
        {
            r.meshes.clear();
            r.lines.clear();
            r.failures.push(GeomFailure {
                product: p.id(),
                product_class: p.class().to_string(),
                item: None,
                item_class: None,
                error: GeomError::Invalid(t!("geo-not-finite").into()),
            });
        }
    }

    // Origin: center of the bounding box, in meters, without the stray parts
    // far away.
    let boxes: Vec<Option<(DVec3, DVec3)>> = results
        .iter()
        .map(|(_, r)| {
            (r.meshes.iter().filter_map(|(m, _)| m.bounds()))
                .chain(r.lines.iter().flat_map(|(l, _)| l.iter().map(|p| (*p, *p))))
                .map(|(a, b)| (a * scale, b * scale))
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        })
        .collect();
    let far = far_away(&boxes);
    let origin = (boxes.iter().zip(&far))
        .filter(|(_, far)| far.is_none())
        .filter_map(|(b, _)| *b)
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
        .map_or(DVec3::ZERO, |(lo, hi)| ((lo + hi) / 2.0).round());
    let to_local = DMat4::from_translation(-origin) * to_metres;

    let mut failures = Vec::new();
    if units.length_scale_invalid
        && let Some(proj) = model.project()
    {
        failures.push(GeomFailure {
            product: proj.id(),
            product_class: proj.class().to_string(),
            item: None,
            item_class: None,
            error: GeomError::Invalid(t!("geo-bad-length-unit").into()),
        });
    }
    // Class the schema does not have: without this the element would disappear
    // with no warning.
    failures.extend(unknown_products(model));
    let elements: Vec<ElementMesh> = results
        .into_iter()
        .zip(far)
        .filter_map(|((p, r), far)| {
            failures.extend(r.failures);
            failures.extend(far.map(|d| GeomFailure {
                product: p.id(),
                product_class: p.class().to_string(),
                item: None,
                item_class: None,
                error: GeomError::FarAway(t!("geo-far", km = format!("{:.0}", d / 1000.0))),
            }));
            let parts: Vec<MeshPart> = r
                .meshes
                .into_iter()
                .map(|(m, color)| flat_part(&m.transformed(&to_local), color))
                .filter(|part| !part.indices.is_empty())
                .collect();
            let lines: Vec<LinePart> = (r.lines.into_iter())
                .map(|(points, color)| LinePart {
                    points: (points.iter())
                        .map(|p| to_local.transform_point3(*p).as_vec3().to_array())
                        .collect(),
                    color,
                })
                .collect();
            if parts.is_empty() && lines.is_empty() {
                return None;
            }
            let bounds = points_bounds(
                (parts.iter().flat_map(|p| &p.positions))
                    .chain(lines.iter().flat_map(|l| &l.points)),
            );
            Some(ElementMesh {
                id: p.id(),
                class: p.class().to_string(),
                default_visible: !is_volume(p),
                far_away: far.is_some(),
                parts,
                lines,
                bounds,
            })
        })
        .collect();

    ModelGeometry {
        origin,
        elements,
        failures,
        length_scale: scale,
    }
}

/// Distance (m) from each box to the main group, for those separated from it by
/// a huge gap; `None` for the others.
fn far_away(boxes: &[Option<(DVec3, DVec3)>]) -> Vec<Option<f64>> {
    /// Minimum gap (m). A 50 km linear work does not have one like this in the
    /// middle.
    const GAP: f64 = 10_000.0;
    const SAMPLES: usize = 200;
    let none = vec![None; boxes.len()];
    let centers: Vec<DVec3> = boxes
        .iter()
        .flatten()
        .map(|(a, b)| (*a + *b) / 2.0)
        .collect();
    let near = |c: DVec3| {
        (centers.iter())
            .filter(|p| p.distance_squared(c) < GAP * GAP)
            .count()
    };
    let step = centers.len().div_ceil(SAMPLES).max(1);
    let Some(main) = (centers.iter().step_by(step).copied()).max_by_key(|c| near(*c)) else {
        return none;
    };
    let mut dist: Vec<f64> = centers.iter().map(|c| c.distance(main)).collect();
    dist.sort_by(f64::total_cmp);
    let Some(edge) = (dist.windows(2))
        .find(|w| w[1] - w[0] > GAP.max(w[0] * 5.0))
        .map(|w| w[0])
    else {
        return none;
    };
    boxes
        .iter()
        .map(|b| {
            let d = b.map(|(lo, hi)| ((lo + hi) / 2.0).distance(main))?;
            (d > edge).then_some(d)
        })
        .collect()
}

/// Elements with a shape whose class the schema does not know (and has no
/// substitute for).
fn unknown_products(model: &IfcModel) -> Vec<GeomFailure> {
    if model.unknown_classes().is_empty() {
        return Vec::new();
    }
    (0..model.len())
        .map(|pos| model.entity_at(pos))
        .filter(|e| e.def().is_none() && e.record().type_id.is_some())
        .filter(|e| {
            // The first seven attributes of a product end with
            // `Representation`.
            let args = e.args();
            (args.first()).is_some_and(|g| g.untyped().as_str().is_some_and(|g| g.len() == 22))
                && (args.get(6).and_then(|v| v.as_ref_id()))
                    .and_then(|id| model.entity(id))
                    .is_some_and(|r| r.is_a("IfcProductRepresentation"))
        })
        .map(|e| GeomFailure {
            product: e.id(),
            product_class: e.class().to_string(),
            item: None,
            item_class: None,
            error: GeomError::Unsupported(t!("geo-class-not-in-schema").into()),
        })
        .collect()
}

/// Converts to `f32` with per-triangle normals (duplicated vertices).
fn flat_part(mesh: &Mesh, color: Rgba) -> MeshPart {
    let mut part = MeshPart {
        color,
        ..Default::default()
    };
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| mesh.positions[i as usize]);
        let Some(n) = (b - a).cross(c - a).try_normalize() else {
            continue;
        };
        let n = n.as_vec3().to_array();
        for p in [a, b, c] {
            part.indices.push(part.positions.len() as u32);
            part.positions.push(p.as_vec3().to_array());
            part.normals.push(n);
        }
    }
    part
}

fn points_bounds<'a>(points: impl Iterator<Item = &'a [f32; 3]>) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}
