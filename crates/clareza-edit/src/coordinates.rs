//! Where the project is: georeference, location of the site and true north.

use clareza_federation::georef::{MapConversion, read_map_conversion};
use clareza_i18n::t;
use clareza_model::{EntityId, unit_to_si};
use clareza_step::OwnedValue;

use crate::EditError;
use crate::context::PatchBuilder;
use crate::pset::{PropScalar, PropValue, PropertyScope, set_property};

const MAP: &str = "ePset_MapConversion";
const CRS: &str = "ePset_ProjectedCRS";

/// What to change; `None` leaves unchanged. Lengths in meters, angles in
/// degrees. In the last four, an inner `None` clears.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Coordinates {
    /// `EPSG:31983`
    pub crs: Option<String>,
    pub eastings: Option<f64>,
    pub northings: Option<f64>,
    pub height: Option<f64>,
    /// Of the X axis of the file, counterclockwise from East.
    pub rotation: Option<f64>,
    /// Beyond the conversion of units.
    pub scale: Option<f64>,
    pub latitude: Option<Option<f64>>,
    pub longitude: Option<Option<f64>>,
    /// Of the site.
    pub elevation: Option<Option<f64>>,
    /// Clockwise from the Y axis of the file.
    pub true_north: Option<Option<f64>>,
}

impl Coordinates {
    fn numbers(&self) -> impl Iterator<Item = f64> {
        [
            self.eastings,
            self.northings,
            self.height,
            self.rotation,
            self.scale,
            self.latitude.flatten(),
            self.longitude.flatten(),
            self.elevation.flatten(),
            self.true_north.flatten(),
        ]
        .into_iter()
        .flatten()
    }

    fn on_map(&self) -> bool {
        self.crs.is_some()
            || [
                self.eastings,
                self.northings,
                self.height,
                self.rotation,
                self.scale,
            ]
            .iter()
            .any(Option::is_some)
    }
}

fn invalid(why: impl Into<String>) -> EditError {
    EditError::InvalidValue(why.into())
}

pub(crate) fn set_coordinates(
    pb: &mut PatchBuilder<'_>,
    to: &Coordinates,
) -> Result<(), EditError> {
    if to.numbers().any(|v| !v.is_finite()) || to.scale.is_some_and(|s| s <= 0.0) {
        return Err(invalid(t!("edit-err-coordinates")));
    }
    let out = |v: Option<Option<f64>>, max: f64| v.flatten().is_some_and(|v| v.abs() > max);
    if out(to.latitude, 90.0) || out(to.longitude, 180.0) {
        return Err(invalid(t!("edit-err-latitude")));
    }
    if to.crs.as_ref().is_some_and(|c| c.trim().is_empty()) {
        return Err(invalid(t!("edit-err-crs")));
    }
    if to.on_map() {
        set_map(pb, to)?;
    }
    set_site(pb, to)?;
    match to.true_north {
        Some(north) => set_true_north(pb, north),
        None => Ok(()),
    }
}

/// Puts a value in an attribute, by its name.
fn put(
    pb: &PatchBuilder<'_>,
    id: EntityId,
    args: &mut [OwnedValue],
    name: &str,
    value: OwnedValue,
) -> Result<(), EditError> {
    let at = pb.attr_idx(id, name).filter(|&i| i < args.len());
    let at = at.ok_or_else(|| EditError::UnknownAttribute {
        class: pb.class_name(id).unwrap_or_default().to_owned(),
        attr: name.to_owned(),
    })?;
    args[at] = value;
    Ok(())
}

// ------------------------------------------------------------- georeference

fn set_map(pb: &mut PatchBuilder<'_>, to: &Coordinates) -> Result<(), EditError> {
    let now = read_map_conversion(pb.model);
    match &now {
        Some(m) if m.source == "IfcMapConversion" => return change_conversion(pb, m, to),
        Some(m) if m.source == "IfcRigidOperation" => return change_rigid(pb, m, to),
        Some(_) => return change_sets(pb, now.as_ref(), to),
        None => {}
    }
    // Something else says where the model is: two answers would be worse.
    let known = pb.schema.entity_idx("IfcMapConversion").is_some();
    if known && !(pb.live_instances_of("IfcCoordinateOperation", true)).is_empty() {
        return Err(invalid(t!("edit-err-other-georef")));
    }
    if to.crs.is_none() || to.eastings.is_none() || to.northings.is_none() {
        return Err(invalid(t!("edit-err-new-georef")));
    }
    match known {
        true => create_conversion(pb, to),
        false => change_sets(pb, None, to),
    }
}

fn axis(degrees: f64) -> (f64, f64) {
    let (sin, cos) = degrees.to_radians().sin_cos();
    // A quarter turn leaves 6e-17.
    let clean = |v: f64| if v.abs() < 1e-15 { 0.0 } else { v };
    (clean(cos), clean(sin))
}

fn change_conversion(
    pb: &mut PatchBuilder<'_>,
    now: &MapConversion,
    to: &Coordinates,
) -> Result<(), EditError> {
    let first = pb.get_args(now.id)?;
    let source = pb.attr_idx(now.id, "SourceCRS");
    // The same conversion for each context (3D and plan).
    let same = |args: &[OwnedValue]| {
        args.len() == first.len()
            && (args.iter().zip(&first).enumerate()).all(|(i, (a, b))| Some(i) == source || a == b)
    };
    let all = pb.live_instances_of("IfcMapConversion", true);
    let all: Vec<EntityId> = (all.into_iter())
        .filter(|&id| pb.get_args(id).is_ok_and(|a| same(&a)))
        .collect();
    let written = pb.model.entity(now.id).and_then(|e| e.get_f64("Scale"));
    // How much the scale of the file weighs in the one shown.
    let weight = now.extra_scale / written.unwrap_or(1.0);
    for id in all {
        let mut args = pb.get_args(id)?;
        for (name, v) in [
            ("Eastings", to.eastings),
            ("Northings", to.northings),
            ("OrthogonalHeight", to.height),
        ] {
            if let Some(v) = v {
                put(pb, id, &mut args, name, OwnedValue::Real(v / now.map_unit))?;
            }
        }
        if let Some(degrees) = to.rotation {
            let (x, y) = axis(degrees);
            put(pb, id, &mut args, "XAxisAbscissa", OwnedValue::Real(x))?;
            put(pb, id, &mut args, "XAxisOrdinate", OwnedValue::Real(y))?;
        }
        if let Some(scale) = to.scale {
            if !weight.is_normal() {
                return Err(invalid(t!("edit-err-coordinates")));
            }
            put(pb, id, &mut args, "Scale", OwnedValue::Real(scale / weight))?;
        }
        pb.set_args(id, args);
    }
    match &to.crs {
        Some(name) => name_crs(pb, now.id, name),
        None => Ok(()),
    }
}

/// The name of the coordinate system an operation leads to.
fn name_crs(pb: &mut PatchBuilder<'_>, operation: EntityId, name: &str) -> Result<(), EditError> {
    let name = OwnedValue::String(name.trim().to_owned());
    let mut args = pb.get_args(operation)?;
    let at = pb.attr_idx(operation, "TargetCRS");
    if let Some(OwnedValue::Ref(crs)) = at.and_then(|i| args.get(i))
        && pb.is_a(*crs, "IfcCoordinateReferenceSystem")
    {
        let crs = *crs;
        let mut args = pb.get_args(crs)?;
        put(pb, crs, &mut args, "Name", name)?;
        pb.set_args(crs, args);
        return Ok(());
    }
    let crs = pb.build_args("IfcProjectedCRS", &[("Name", name)])?;
    let crs = pb.insert("IfcProjectedCRS", crs);
    put(pb, operation, &mut args, "TargetCRS", OwnedValue::Ref(crs))?;
    pb.set_args(operation, args);
    Ok(())
}

/// It only moves: it has nowhere to write a rotation.
fn change_rigid(
    pb: &mut PatchBuilder<'_>,
    now: &MapConversion,
    to: &Coordinates,
) -> Result<(), EditError> {
    let turned = to.rotation.is_some_and(|r| r.abs() > 1e-9);
    if turned || to.scale.is_some_and(|s| (s - 1.0).abs() > 1e-12) {
        return Err(invalid(t!("edit-err-rigid")));
    }
    let mut args = pb.get_args(now.id)?;
    let length = |v: f64| {
        let v = Box::new(OwnedValue::Real(v / now.map_unit));
        OwnedValue::Typed("IFCLENGTHMEASURE".into(), v)
    };
    if let Some(v) = to.eastings {
        put(pb, now.id, &mut args, "FirstCoordinate", length(v))?;
    }
    if let Some(v) = to.northings {
        put(pb, now.id, &mut args, "SecondCoordinate", length(v))?;
    }
    if let Some(v) = to.height {
        let v = OwnedValue::Real(v / now.map_unit);
        put(pb, now.id, &mut args, "Height", v)?;
    }
    pb.set_args(now.id, args);
    match &to.crs {
        Some(name) => name_crs(pb, now.id, name),
        None => Ok(()),
    }
}

/// Without a georeference in the file: a new one, in meters.
fn create_conversion(pb: &mut PatchBuilder<'_>, to: &Coordinates) -> Result<(), EditError> {
    let context = main_contexts(pb).first().copied();
    let context = context.ok_or_else(|| invalid(t!("edit-err-no-context")))?;
    let real = |v: Option<f64>, other: f64| OwnedValue::Real(v.unwrap_or(other));
    let units = pb.live_instances_of("IfcSIUnit", false);
    let is_metre = |id: &EntityId| {
        let unit = pb.model.entity(*id);
        unit.is_some_and(|u| {
            u.get_enum("UnitType") == Some("LENGTHUNIT") && unit_to_si(&u) == Some(1.0)
        })
    };
    let metre = match units.iter().find(|id| is_metre(id)) {
        Some(id) => *id,
        None => {
            let args = pb.build_args(
                "IfcSIUnit",
                &[
                    ("UnitType", OwnedValue::Enum("LENGTHUNIT".into())),
                    ("Name", OwnedValue::Enum("METRE".into())),
                ],
            )?;
            pb.insert("IfcSIUnit", args)
        }
    };
    let name = to.crs.as_deref().unwrap_or_default().trim().to_owned();
    let crs = pb.build_args(
        "IfcProjectedCRS",
        &[
            ("Name", OwnedValue::String(name)),
            ("MapUnit", OwnedValue::Ref(metre)),
        ],
    )?;
    let crs = pb.insert("IfcProjectedCRS", crs);
    let (x, y) = axis(to.rotation.unwrap_or(0.0));
    let unit = pb.model.units().length_scale;
    let args = pb.build_args(
        "IfcMapConversion",
        &[
            ("SourceCRS", OwnedValue::Ref(context)),
            ("TargetCRS", OwnedValue::Ref(crs)),
            ("Eastings", real(to.eastings, 0.0)),
            ("Northings", real(to.northings, 0.0)),
            ("OrthogonalHeight", real(to.height, 0.0)),
            ("XAxisAbscissa", OwnedValue::Real(x)),
            ("XAxisOrdinate", OwnedValue::Real(y)),
            // From the unit of the project to the meter.
            ("Scale", OwnedValue::Real(to.scale.unwrap_or(1.0) * unit)),
        ],
    )?;
    pb.insert("IfcMapConversion", args);
    Ok(())
}

/// In property sets of the site, as IFC2x3 has no entity for it.
fn change_sets(
    pb: &mut PatchBuilder<'_>,
    now: Option<&MapConversion>,
    to: &Coordinates,
) -> Result<(), EditError> {
    let site = first_site(pb)?;
    // The set that is there may be written in another case.
    let info = pb.model.element_info(site);
    let own = |set: &str| {
        let sets = info.iter().flat_map(|i| &i.property_sets);
        let found = sets.into_iter().find(|s| s.name.eq_ignore_ascii_case(set));
        found.map_or(set.to_owned(), |s| s.name.clone())
    };
    let (map, crs) = (own(MAP), own(CRS));
    let mut set = |set: &str, name: &str, ty: &str, scalar: PropScalar| {
        let has = info.as_ref().and_then(|i| {
            let set = (i.property_sets.iter()).find(|s| s.name == set)?;
            (set.properties.iter()).find(|p| p.name.eq_ignore_ascii_case(name))
        });
        let (name, value) = match has {
            Some(p) => (p.name.as_str(), PropValue::Keep(scalar)),
            None => {
                let ifc_type = ty.to_owned();
                (name, PropValue::Typed { ifc_type, scalar })
            }
        };
        set_property(pb, site, set, name, &value, PropertyScope::OccurrenceOnly)
    };
    let unit = now.map_or(1.0, |m| m.map_unit);
    let height = to.height.or(now.is_none().then_some(0.0));
    for (name, v) in [
        ("Eastings", to.eastings),
        ("Northings", to.northings),
        ("OrthogonalHeight", height),
    ] {
        if let Some(v) = v {
            set(&map, name, "IFCLENGTHMEASURE", PropScalar::Real(v / unit))?;
        }
    }
    if let Some(degrees) = to.rotation {
        let (x, y) = axis(degrees);
        set(&map, "XAxisAbscissa", "IFCREAL", PropScalar::Real(x))?;
        set(&map, "XAxisOrdinate", "IFCREAL", PropScalar::Real(y))?;
    }
    if let Some(scale) = to.scale {
        set(&map, "Scale", "IFCREAL", PropScalar::Real(scale))?;
    }
    if let Some(name) = &to.crs {
        let text = |s: &str| PropScalar::String(s.to_owned());
        set(&crs, "Name", "IFCLABEL", text(name.trim()))?;
        if now.is_none() {
            set(&crs, "MapUnit", "IFCLABEL", text("METRE"))?;
        }
    }
    Ok(())
}

// --------------------------------------------------------- site and true north

fn first_site(pb: &PatchBuilder<'_>) -> Result<EntityId, EditError> {
    let first = (pb.model.instances_of("IfcSite", true).first()).map(|s| s.id());
    first.ok_or_else(|| invalid(t!("edit-err-no-site")))
}

/// Degrees, minutes, seconds and millionths of a second, all with the sign.
fn compound(degrees: f64) -> OwnedValue {
    let sign = if degrees < 0.0 { -1 } else { 1 };
    let all = (degrees.abs() * 3.6e9).round() as i64;
    let seconds = all / 1_000_000;
    let parts = [
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60,
        all % 1_000_000,
    ];
    OwnedValue::List(parts.map(|p| OwnedValue::Integer(sign * p)).to_vec())
}

fn set_site(pb: &mut PatchBuilder<'_>, to: &Coordinates) -> Result<(), EditError> {
    if to.latitude.is_none() && to.longitude.is_none() && to.elevation.is_none() {
        return Ok(());
    }
    let site = first_site(pb)?;
    let unit = pb.model.units().length_scale;
    let mut args = pb.get_args(site)?;
    for (name, v) in [("RefLatitude", to.latitude), ("RefLongitude", to.longitude)] {
        if let Some(v) = v {
            let v = v.map_or(OwnedValue::Null, compound);
            put(pb, site, &mut args, name, v)?;
        }
    }
    if let Some(v) = to.elevation {
        let v = v.map_or(OwnedValue::Null, |v| OwnedValue::Real(v / unit));
        put(pb, site, &mut args, "RefElevation", v)?;
    }
    pb.set_args(site, args);
    Ok(())
}

/// The contexts that are not a part of another, the 3D ones first.
fn main_contexts(pb: &PatchBuilder<'_>) -> Vec<EntityId> {
    let mut all = pb.live_instances_of("IfcGeometricRepresentationContext", false);
    let flat = |id: &EntityId| {
        let args = pb.get_args(*id).unwrap_or_default();
        let at = pb.attr_idx(*id, "CoordinateSpaceDimension");
        at.and_then(|i| args.get(i)) == Some(&OwnedValue::Integer(2))
    };
    all.sort_by_key(|id| (flat(id), *id));
    all
}

fn set_true_north(pb: &mut PatchBuilder<'_>, north: Option<f64>) -> Result<(), EditError> {
    let all = main_contexts(pb);
    let of = |pb: &PatchBuilder<'_>, id: EntityId| {
        let at = pb.attr_idx(id, "TrueNorth")?;
        match pb.get_args(id).ok()?.get(at)? {
            OwnedValue::Ref(d) => Some(*d),
            _ => None,
        }
    };
    let mut chosen: Vec<EntityId> = (all.iter().copied())
        .filter(|&id| of(pb, id).is_some())
        .collect();
    if chosen.is_empty() {
        if north.is_none() {
            return Ok(());
        }
        let first = all.first().copied();
        chosen.push(first.ok_or_else(|| invalid(t!("edit-err-no-context")))?);
    }
    let new = match north {
        Some(degrees) => {
            let (y, x) = axis(degrees);
            let ratios = OwnedValue::List(vec![OwnedValue::Real(x), OwnedValue::Real(y)]);
            let args = pb.build_args("IfcDirection", &[("DirectionRatios", ratios)])?;
            OwnedValue::Ref(pb.insert("IfcDirection", args))
        }
        None => OwnedValue::Null,
    };
    for id in chosen {
        let old = of(pb, id);
        let mut args = pb.get_args(id)?;
        put(pb, id, &mut args, "TrueNorth", new.clone())?;
        pb.set_args(id, args);
        if let Some(old) = old.filter(|&d| pb.referrer_count(d) == 0) {
            pb.delete(old);
        }
    }
    Ok(())
}
