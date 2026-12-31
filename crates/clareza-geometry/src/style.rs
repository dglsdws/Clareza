//! Colors: item style (`IfcStyledItem`), material color and default color per
//! class.

use std::collections::HashSet;

use clareza_i18n::t;
use clareza_model::Entity;

use crate::build::body_representations;
use crate::items::has_no_surface;

/// Linear RGBA color in `0..=1`; alpha = 1 − transparency.
pub type Rgba = [f32; 4];

/// A color and the style (`IfcSurfaceStyle`, `IfcCurveStyle`) that gives it.
type Styled<'m> = (Rgba, Entity<'m>);

/// Color assigned directly to a geometric item (`StyledByItem`).
pub fn item_color(item: Entity<'_>) -> Option<Rgba> {
    item_style(item).map(|(color, _)| color)
}

fn item_style(item: Entity<'_>) -> Option<Styled<'_>> {
    item.referrers_via_name("IfcStyledItem", "Item")
        .into_iter()
        .find_map(styled_item)
}

/// Color of an `IfcStyledItem`.
fn styled_item(styled: Entity<'_>) -> Option<Styled<'_>> {
    styled
        .get_entities("Styles")
        .into_iter()
        .find_map(|s| style_color_at(s, Paint::Surface, 0))
}

/// Who gives the color that an element has on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorFrom {
    /// The style of the shape in the file.
    Style,
    Material,
    /// Nobody in the file: the default for the class.
    Class,
}

impl ColorFrom {
    pub fn label(self) -> &'static str {
        match self {
            Self::Style => t!("geo-color-style"),
            Self::Material => t!("geo-color-material"),
            Self::Class => t!("geo-color-class"),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColorOrigin {
    pub from: ColorFrom,
    /// Of the style or of the material.
    pub name: Option<String>,
    pub color: Rgba,
}

impl ColorOrigin {
    pub fn bytes(&self) -> [u8; 4] {
        self.color
            .map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
    }
}

/// Where the colors of the shape of a product come from, each one once. Empty
/// without surfaces.
pub fn color_origins(product: Entity<'_>) -> Vec<ColorOrigin> {
    /// More items than anyone reads the styles of.
    const MAX_ITEMS: usize = 2_000;
    fn walk<'m>(
        rep: Entity<'m>,
        inherited: Option<Styled<'m>>,
        depth: usize,
        left: &mut usize,
        found: &mut Vec<Option<Styled<'m>>>,
    ) {
        for item in rep.get_entities("Items") {
            if *left == 0 || depth > 16 {
                return;
            }
            *left -= 1;
            let style = item_style(item).or(inherited);
            if item.is_a("IfcMappedItem") {
                let rep = (item.get_entity("MappingSource"))
                    .and_then(|s| s.get_entity("MappedRepresentation"));
                if let Some(rep) = rep {
                    walk(rep, style, depth + 1, left, found);
                }
            } else if !has_no_surface(item) && !found.contains(&style) {
                found.push(style);
            }
        }
    }
    let mut found = Vec::new();
    if !product.is_a("IfcAnnotation") {
        for rep in body_representations(product) {
            walk(rep, None, 0, &mut MAX_ITEMS.clone(), &mut found);
        }
    }
    let mut out = Vec::new();
    for style in found {
        let origin = |from, color, name: Option<String>| ColorOrigin {
            from,
            name: name.filter(|n| !n.trim().is_empty()),
            color,
        };
        let one = match (style, material_style(product)) {
            (Some((color, style)), _) => origin(ColorFrom::Style, color, style.get_str("Name")),
            (None, Some((color, material))) => {
                origin(ColorFrom::Material, color, material.get_str("Name"))
            }
            (None, None) => origin(ColorFrom::Class, default_color(product), None),
        };
        if !out.contains(&one) {
            out.push(one);
        }
    }
    out
}

/// Color of an item drawn as a line: that of the curve style or, without one,
/// the surface style.
pub fn line_color(item: Entity<'_>) -> Option<Rgba> {
    let styled = item.referrers_via_name("IfcStyledItem", "Item");
    [Paint::Curve, Paint::Surface]
        .into_iter()
        .find_map(|paint| {
            (styled.iter())
                .flat_map(|s| s.get_entities("Styles"))
                .find_map(|s| style_color_at(s, paint, 0))
                .map(|(color, _)| color)
        })
}

/// The same item usually carries both styles: that of the faces and that of the
/// edges.
#[derive(Clone, Copy, PartialEq)]
enum Paint {
    Surface,
    Curve,
}

/// `IfcPresentationStyleAssignment` (IFC2x3) or `IfcPresentationStyle` directly
/// (IFC4).
fn style_color_at(s: Entity<'_>, paint: Paint, depth: usize) -> Option<Styled<'_>> {
    // An assignment only holds styles; in a malformed file it can hold itself.
    if depth > 2 {
        return None;
    }
    if s.is_a("IfcPresentationStyleAssignment") {
        s.get_entities("Styles")
            .into_iter()
            .find_map(|s| style_color_at(s, paint, depth + 1))
    } else if s.is_a("IfcSurfaceStyle") && paint == Paint::Surface {
        s.get_entities("Styles")
            .into_iter()
            .find_map(surface_style_element_color)
            .map(|color| (color, s))
    } else if s.is_a("IfcCurveStyle") && paint == Paint::Curve {
        curve_color(s.get_entity("CurveColour")?).map(|color| (color, s))
    } else if s
        .class()
        .eq_ignore_ascii_case("IfcPresentationStyleAssignment")
    {
        // Removed from the final IFC4.3, but the drafts still use it.
        (s.args().first()?.as_list()?.iter())
            .filter_map(|v| s.model().entity(v.as_ref_id()?))
            .find_map(|s| style_color_at(s, paint, depth + 1))
    } else {
        None
    }
}

/// Color of a curve style: `IfcColourRgb` or one of the named colors.
fn curve_color(c: Entity<'_>) -> Option<Rgba> {
    if c.is_a("IfcColourRgb") {
        let [r, g, b] = ["Red", "Green", "Blue"].map(|k| c.get_f64(k));
        return Some([r? as f32, g? as f32, b? as f32, 1.0]);
    }
    let [r, g, b] = match c.get_str("Name")?.to_ascii_lowercase().as_str() {
        "black" => [0.0, 0.0, 0.0],
        "red" => [1.0, 0.0, 0.0],
        "green" => [0.0, 1.0, 0.0],
        "blue" => [0.0, 0.0, 1.0],
        "yellow" => [1.0, 1.0, 0.0],
        "magenta" => [1.0, 0.0, 1.0],
        "cyan" => [0.0, 1.0, 1.0],
        "white" => [1.0, 1.0, 1.0],
        _ => return None,
    };
    Some([r, g, b, 1.0])
}

/// Line color when the IFC defines none.
pub fn default_line_color(product: Entity<'_>) -> Rgba {
    if product.is_a("IfcAlignment") {
        [0.8, 0.16, 0.24, 1.0]
    } else {
        [0.05, 0.42, 0.48, 1.0]
    }
}

/// `IfcSurfaceStyleShading` / `IfcSurfaceStyleRendering`.
fn surface_style_element_color(s: Entity<'_>) -> Option<Rgba> {
    if !s.is_a("IfcSurfaceStyleShading") {
        return None;
    }
    let c = s.get_entity("SurfaceColour")?;
    let rgb = [c.get_f64("Red")?, c.get_f64("Green")?, c.get_f64("Blue")?];
    let transparency = s.get_f64("Transparency").unwrap_or(0.0).clamp(0.0, 1.0);
    Some([
        rgb[0] as f32,
        rgb[1] as f32,
        rgb[2] as f32,
        (1.0 - transparency) as f32,
    ])
}

/// Color of the material associated with the product (or its type), via
/// `IfcMaterialDefinitionRepresentation` → `IfcStyledItem`.
pub fn material_color(product: Entity<'_>) -> Option<Rgba> {
    material_style(product).map(|(color, _)| color)
}

/// The color and its `IfcMaterial`.
fn material_style(product: Entity<'_>) -> Option<Styled<'_>> {
    fn from(e: Entity<'_>) -> Option<Styled<'_>> {
        e.inverse("HasAssociations")
            .into_iter()
            .filter(|r| r.is_a("IfcRelAssociatesMaterial"))
            .filter_map(|r| r.get_entity("RelatingMaterial"))
            .flat_map(materials_of)
            .find_map(|m| Some((single_material_color(m)?, m)))
    }
    from(product).or_else(|| type_object(product).and_then(from))
}

fn type_object(product: Entity<'_>) -> Option<Entity<'_>> {
    product
        .inverse("IsTypedBy")
        .into_iter()
        .chain(product.inverse("IsDefinedBy"))
        .filter(|r| r.is_a("IfcRelDefinesByType"))
        .find_map(|r| r.get_entity("RelatingType"))
}

/// Simple materials (`IfcMaterial`) inside sets, layers, profiles etc.
fn materials_of(m: Entity<'_>) -> Vec<Entity<'_>> {
    let (mut out, mut seen) = (Vec::new(), HashSet::new());
    let mut next = vec![m];
    while let Some(m) = next.pop() {
        // In a malformed file a set can contain itself.
        if !seen.insert(m.id()) {
            continue;
        }
        if m.is_a("IfcMaterial") {
            out.push(m);
            continue;
        }
        for attr in [
            "ForLayerSet",
            "ForProfileSet",
            // IfcMaterialLayer, IfcMaterialProfile, IfcMaterialConstituent
            "Material",
        ] {
            next.extend(m.get_entity(attr));
        }
        for attr in [
            "MaterialLayers",
            "MaterialProfiles",
            "MaterialConstituents",
            "Materials",
        ] {
            next.extend(m.get_entities(attr).into_iter().rev());
        }
    }
    out
}

fn single_material_color(material: Entity<'_>) -> Option<Rgba> {
    material
        .referrers_via_name("IfcMaterialDefinitionRepresentation", "RepresentedMaterial")
        .into_iter()
        .flat_map(|r| r.get_entities("Representations"))
        .flat_map(|r| r.get_entities("Items"))
        .filter(|i| i.is_a("IfcStyledItem"))
        .find_map(styled_item)
        .map(|(color, _)| color)
}

/// Default color per class, when the IFC defines none.
pub fn default_color(product: Entity<'_>) -> Rgba {
    const TABLE: &[(&str, Rgba)] = &[
        ("IfcWindow", [0.55, 0.75, 0.92, 0.35]),
        ("IfcPlate", [0.6, 0.78, 0.92, 0.5]),
        ("IfcDoor", [0.62, 0.47, 0.33, 1.0]),
        ("IfcSpace", [0.45, 0.65, 1.0, 0.2]),
        ("IfcSpatialZone", [0.62, 0.55, 0.88, 0.15]),
        ("IfcExternalSpatialElement", [0.62, 0.55, 0.88, 0.15]),
        ("IfcWall", [0.88, 0.87, 0.84, 1.0]),
        ("IfcSlab", [0.72, 0.72, 0.72, 1.0]),
        ("IfcRoof", [0.66, 0.42, 0.36, 1.0]),
        ("IfcCovering", [0.8, 0.8, 0.78, 1.0]),
        ("IfcBeam", [0.74, 0.71, 0.66, 1.0]),
        ("IfcColumn", [0.74, 0.71, 0.66, 1.0]),
        ("IfcMember", [0.7, 0.68, 0.64, 1.0]),
        ("IfcFooting", [0.6, 0.58, 0.55, 1.0]),
        ("IfcPile", [0.6, 0.58, 0.55, 1.0]),
        ("IfcRailing", [0.55, 0.56, 0.6, 1.0]),
        ("IfcStair", [0.68, 0.68, 0.7, 1.0]),
        ("IfcStairFlight", [0.68, 0.68, 0.7, 1.0]),
        ("IfcRamp", [0.68, 0.68, 0.7, 1.0]),
        ("IfcFurnishingElement", [0.8, 0.65, 0.45, 1.0]),
        ("IfcPipeSegment", [0.3, 0.55, 0.85, 1.0]),
        ("IfcPipeFitting", [0.3, 0.55, 0.85, 1.0]),
        ("IfcDuctSegment", [0.72, 0.74, 0.8, 1.0]),
        ("IfcDuctFitting", [0.72, 0.74, 0.8, 1.0]),
        ("IfcCableCarrierSegment", [0.95, 0.75, 0.2, 1.0]),
        ("IfcCableCarrierFitting", [0.95, 0.75, 0.2, 1.0]),
        ("IfcCableSegment", [0.95, 0.6, 0.15, 1.0]),
        ("IfcFlowSegment", [0.3, 0.55, 0.85, 1.0]),
        ("IfcFlowFitting", [0.3, 0.55, 0.85, 1.0]),
        ("IfcDistributionElement", [0.45, 0.7, 0.52, 1.0]),
        ("IfcGeographicElement", [0.55, 0.7, 0.45, 1.0]),
        ("IfcSite", [0.55, 0.7, 0.45, 1.0]),
    ];
    TABLE
        .iter()
        .find(|(class, _)| product.is_a(class))
        .map(|(_, c)| *c)
        .unwrap_or([0.8, 0.8, 0.8, 1.0])
}
