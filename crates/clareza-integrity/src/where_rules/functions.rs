//! Functions (`FUNCTION`) and derived attributes (`DERIVE`) of the IFC schemas
//! used by the WHERE rules. Each follows the official EXPRESS text; where the
//! three schemas differ, the comment says so.
//!
//! `EvalVal::Unknown` here is the standard's "indeterminate" (`?`/UNKNOWN),
//! which does not fail. What the evaluator cannot compute is marked separately,
//! with `gap`.

use std::collections::HashSet;

use clareza_model::{Entity, EntityId, Value};

use super::{EvalCtx, EvalVal, eval_and, value_to_eval};

/// Maximum depth when following references: a malformed file may point to
/// itself.
const MAX_DEPTH: u32 = 32;

type Dims = [i64; 7];

impl<'m> EvalCtx<'m> {
    /// Derived attribute `field` of `e`. `None` if `e` does not have this
    /// attribute.
    pub(super) fn derived(&self, e: &Entity<'m>, field: &str) -> Option<EvalVal> {
        let f = field.to_ascii_uppercase();
        let size = |name: &str| list_len(e, name).map(|n| n as i64);
        let int = |v: Option<i64>| v.map_or(EvalVal::Unknown, EvalVal::Int);
        let minus_one = |v: Option<i64>| v.map(|n| n - 1);
        Some(match f.as_str() {
            "DIM" => int(self.entity_dim(e).map(|d| d as i64)),
            "CLOSEDCURVE" if e.is_a("IfcCompositeCurve") => e
                .get_entities("Segments")
                .last()
                .and_then(|s| s.get_enum("Transition"))
                .map_or(EvalVal::Unknown, |t| {
                    EvalVal::Bool(!t.eq_ignore_ascii_case("DISCONTINUOUS"))
                }),
            "SCL" if e.is_a("IfcCartesianTransformationOperator") => {
                EvalVal::Real(e.get_f64("Scale").unwrap_or(1.0))
            }
            "SCL2" | "SCL3" if e.is_a("IfcCartesianTransformationOperator") => {
                let own = if f == "SCL2" { "Scale2" } else { "Scale3" };
                EvalVal::Real(e.get_f64(own).or_else(|| e.get_f64("Scale")).unwrap_or(1.0))
            }
            "NE" if e.is_a("IfcEdgeLoop") => int(size("EdgeList")),
            "EDGESTART" | "EDGEEND" if e.is_a("IfcOrientedEdge") => {
                self.oriented_edge_end(e, f == "EDGESTART", 0)
            }
            "DIMENSIONS" if e.is_a("IfcSIUnit") => e
                .get_enum("Name")
                .map_or(EvalVal::Unknown, |n| EvalVal::Dims(si_dimensions(n))),
            "Z" if e.is_a("IfcAxis1Placement") => EvalVal::Direction(
                e.get_entity("Axis")
                    .and_then(|a| normalise(&ratios(&a)?))
                    .unwrap_or_else(|| vec![0.0, 0.0, 1.0]),
            ),
            "NUMBEROFHEADINGS" if e.is_a("IfcTable") => {
                // `Rows` is optional since IFC4; without it the count is
                // indeterminate.
                if matches!(e.get("Rows"), None | Some(Value::Null)) {
                    return Some(EvalVal::Unknown);
                }
                let headings = e
                    .get_entities("Rows")
                    .iter()
                    .filter(|r| r.get_enum("IsHeading") == Some("T"))
                    .count();
                EvalVal::Int(headings as i64)
            }
            "UPPERINDEXONKNOTS" => int(size("Knots")),
            "UPPERINDEXONCONTROLPOINTS" => int(minus_one(size("ControlPointsList"))),
            "UUPPER" => int(minus_one(size("ControlPointsList"))),
            "VUPPER" => int(minus_one(match e.get("ControlPointsList") {
                Some(Value::List(rows)) => match rows.first() {
                    Some(Value::List(row)) => Some(row.len() as i64),
                    _ => None,
                },
                _ => None,
            })),
            "KNOTUUPPER" => int(size("UKnots")),
            "KNOTVUPPER" => int(size("VKnots")),
            "BASISSURFACE" => EvalVal::List(
                self.basis_surfaces(e, 0)
                    .into_iter()
                    .map(EvalVal::Entity)
                    .collect(),
            ),
            "TRUENORTH" if e.is_a("IfcGeometricRepresentationSubContext") => {
                match e
                    .get_entity("ParentContext")
                    .and_then(|p| p.get("TrueNorth"))
                {
                    Some(v @ Value::Ref(_)) => value_to_eval(&v),
                    // With no north in the parent context, the system's Y axis
                    // is used, in 2D.
                    _ => EvalVal::Direction(vec![0.0, 1.0]),
                }
            }
            _ => return None,
        })
    }

    /// Dimension (2 or 3) of geometric items: `IfcCurveDim`, `IfcPointDim` etc.
    fn entity_dim(&self, e: &Entity<'m>) -> Option<usize> {
        self.dim_at(e, 0)
    }

    fn dim_at(&self, e: &Entity<'m>, depth: u32) -> Option<usize> {
        if depth > MAX_DEPTH {
            return None;
        }
        let of = |name: &str| e.get_entity(name).and_then(|x| self.dim_at(&x, depth + 1));
        let of_first = |name: &str| {
            e.get_entities(name)
                .first()
                .and_then(|x| self.dim_at(x, depth + 1))
        };
        let any = |classes: &[&str]| classes.iter().any(|c| e.is_a(c));

        if e.is_a("IfcCartesianPoint") {
            return list_len(e, "Coordinates");
        }
        if e.is_a("IfcDirection") {
            return list_len(e, "DirectionRatios");
        }
        if e.is_a("IfcPlacement") {
            return of("Location");
        }
        if any(&[
            "IfcSolidModel",
            "IfcHalfSpaceSolid",
            "IfcCsgPrimitive3D",
            "IfcSurface",
            "IfcTessellatedFaceSet",
            "IfcShellBasedSurfaceModel",
            "IfcFaceBasedSurfaceModel",
            "IfcBoundingBox",
            "IfcSectionedSpine",
            "IfcCartesianPointList3D",
            // Curves with a fixed dimension. Reference ones inherit from
            // `IfcCompositeCurve`.
            "IfcGradientCurve",
            "IfcSegmentedReferenceCurve",
            "IfcOffsetCurve3D",
            "IfcOffsetCurveByDistances",
            "IfcPcurve",
        ]) {
            return Some(3);
        }
        if any(&["IfcCartesianPointList2D", "IfcOffsetCurve2D"]) {
            return Some(2);
        }
        if e.is_a("IfcVector") {
            return of("Orientation");
        }
        if e.is_a("IfcLine") {
            return of("Pnt");
        }
        if any(&["IfcConic", "IfcSpiral"]) {
            return of("Position");
        }
        if e.is_a("IfcPolynomialCurve") {
            let flat = matches!(e.get("CoefficientsZ"), None | Some(Value::Null))
                && of("Position") == Some(2);
            return Some(if flat { 2 } else { 3 });
        }
        if any(&["IfcPolyline", "IfcIndexedPolyCurve"]) {
            return of_first("Points");
        }
        if any(&[
            "IfcTrimmedCurve",
            "IfcPointOnCurve",
            "IfcPointByDistanceExpression",
        ]) {
            return of("BasisCurve");
        }
        if e.is_a("IfcPointOnSurface") {
            return of("BasisSurface");
        }
        if e.is_a("IfcCompositeCurve") {
            return of_first("Segments");
        }
        if any(&["IfcCompositeCurveSegment", "IfcCurveSegment"]) {
            return of("ParentCurve");
        }
        if e.is_a("IfcBSplineCurve") {
            return of_first("ControlPointsList");
        }
        if e.is_a("IfcCartesianTransformationOperator") {
            return of("LocalOrigin");
        }
        if e.is_a("IfcBooleanResult") {
            return of("FirstOperand");
        }
        if e.is_a("IfcGeometricSet") {
            return of_first("Elements");
        }
        None
    }

    /// Start or end vertex of an edge. In `IfcOrientedEdge` it is computed from
    /// the base edge and the orientation.
    fn oriented_edge_end(&self, e: &Entity<'m>, start: bool, depth: u32) -> EvalVal {
        if depth > MAX_DEPTH {
            return EvalVal::Unknown;
        }
        if !e.is_a("IfcOrientedEdge") {
            let name = if start { "EdgeStart" } else { "EdgeEnd" };
            return e
                .get_entity(name)
                .map_or(EvalVal::Unknown, |v| EvalVal::Entity(v.id()));
        }
        let forward = match e.get_enum("Orientation") {
            Some("T") => true,
            Some("F") => false,
            _ => return EvalVal::Unknown,
        };
        match e.get_entity("EdgeElement") {
            Some(base) => self.oriented_edge_end(&base, start == forward, depth + 1),
            None => EvalVal::Unknown,
        }
    }

    /// `IfcGetBasisSurface`: surfaces the curve lies on.
    fn basis_surfaces(&self, e: &Entity<'m>, depth: u32) -> Vec<EntityId> {
        if depth > MAX_DEPTH {
            return Vec::new();
        }
        if e.is_a("IfcPcurve") {
            return e
                .get_entity("BasisSurface")
                .map(|s| s.id())
                .into_iter()
                .collect();
        }
        let mut out: Vec<EntityId> = Vec::new();
        if e.is_a("IfcSurfaceCurve") {
            for s in e
                .get_entities("AssociatedGeometry")
                .iter()
                .filter_map(|g| g.get_entity("BasisSurface"))
            {
                if !out.contains(&s.id()) {
                    out.push(s.id());
                }
            }
        } else if e.is_a("IfcCompositeCurveOnSurface") {
            // Only the surfaces common to all segments.
            for (i, seg) in e.get_entities("Segments").iter().enumerate() {
                let here = seg
                    .get_entity("ParentCurve")
                    .map(|c| self.basis_surfaces(&c, depth + 1))
                    .unwrap_or_default();
                if i == 0 {
                    out = here;
                } else {
                    out.retain(|s| here.contains(s));
                }
            }
        }
        out
    }

    /// Schema function `name` (uppercase). `None` if it is not known.
    pub(super) fn schema_function(&self, name: &str, args: &[EvalVal]) -> Option<EvalVal> {
        let arg = |i: usize| args.get(i).unwrap_or(&EvalVal::Unknown);
        let entity = |i: usize| self.as_entity(arg(i));
        Some(match name {
            "IFCCORRECTLOCALPLACEMENT" => self.correct_local_placement(arg(0), arg(1)),
            "IFCCROSSPRODUCT" => cross_product(self.as_ratios(arg(0)), self.as_ratios(arg(1))),
            "IFCDOTPRODUCT" => dot_product(self.as_ratios(arg(0)), self.as_ratios(arg(1))),
            "IFCSHAPEREPRESENTATIONTYPES" => self.shape_representation(arg(0), arg(1)),
            "IFCTOPOLOGYREPRESENTATIONTYPES" => self.topology_representation(arg(0), arg(1)),
            "IFCCORRECTDIMENSIONS" => self.correct_dimensions(arg(0), arg(1)),
            "IFCCORRECTUNITASSIGNMENT" => self.correct_units(arg(0)),
            "IFCCORRECTFILLAREASTYLE" => self.correct_fill_style(arg(0)),
            "IFCCORRECTOBJECTASSIGNMENT" => self.correct_object_assignment(arg(0), arg(1)),
            "IFCUNIQUEDEFINITIONNAMES" => {
                let Some(relations) = self.as_entities(arg(0)) else {
                    return Some(EvalVal::Unknown);
                };
                unique_pset_names(
                    relations
                        .iter()
                        .flat_map(|r| r.get_entities("RelatingPropertyDefinition")),
                )
            }
            "IFCUNIQUEPROPERTYSETNAMES" => match self.as_entities(arg(0)) {
                Some(sets) => unique_pset_names(sets.into_iter()),
                None => EvalVal::Unknown,
            },
            "IFCUNIQUEPROPERTYNAME"
            | "IFCUNIQUEQUANTITYNAMES"
            | "IFCUNIQUEPROPERTYTEMPLATENAMES" => match self.as_entities(arg(0)) {
                Some(items) => unique_names(&items),
                None => EvalVal::Unknown,
            },
            "IFCLOOPHEADTOTAIL" | "IFCPATHHEADTOTAIL" => {
                let Some(e) = entity(0) else {
                    return Some(EvalVal::Unknown);
                };
                // `IfcPathHeadToTail` starts from UNKNOWN in the official text:
                // it can only fail, it never reaches TRUE.
                let mut ok = if name == "IFCLOOPHEADTOTAIL" {
                    EvalVal::Bool(true)
                } else {
                    EvalVal::Unknown
                };
                for pair in e.get_entities("EdgeList").windows(2) {
                    let end = self.oriented_edge_end(&pair[0], false, 0);
                    let start = self.oriented_edge_end(&pair[1], true, 0);
                    let joined = match (end, start) {
                        (EvalVal::Entity(a), EvalVal::Entity(b)) => EvalVal::Bool(a == b),
                        _ => EvalVal::Unknown,
                    };
                    ok = eval_and(ok, joined);
                }
                ok
            }
            "IFCASSOCIATEDSURFACE" => entity(0)
                .and_then(|c| c.get_entity("BasisSurface"))
                .map_or(EvalVal::Unknown, |s| EvalVal::Entity(s.id())),
            "IFCTAPEREDSWEPTAREAPROFILES" => {
                let (Some(start), Some(end)) = (entity(0), entity(1)) else {
                    return Some(EvalVal::Unknown);
                };
                if end.is_a("IfcDerivedProfileDef") {
                    end.get_entity("ParentProfile")
                        .map_or(EvalVal::Unknown, |p| EvalVal::Bool(p.id() == start.id()))
                } else {
                    EvalVal::Bool(
                        start.is_a("IfcParameterizedProfileDef")
                            && start.class_idx() == end.class_idx(),
                    )
                }
            }
            "IFCCONSECUTIVESEGMENTS" => consecutive_segments(arg(0)),
            "IFCCURVEWEIGHTSPOSITIVE" => match entity(0).and_then(|e| numbers(&e, "WeightsData")) {
                Some(w) => EvalVal::Bool(w.iter().all(|w| *w > 0.0)),
                None => EvalVal::Unknown,
            },
            "IFCSURFACEWEIGHTSPOSITIVE" => {
                let Some(Value::List(rows)) = entity(0).and_then(|e| e.get("WeightsData")) else {
                    return Some(EvalVal::Unknown);
                };
                let positive = |v: &Value<'_>| v.as_f64().is_none_or(|w| w > 0.0);
                EvalVal::Bool(rows.iter().all(|row| match row {
                    Value::List(cols) => cols.iter().all(positive),
                    _ => true,
                }))
            }
            "IFCCONSTRAINTSPARAMBSPLINE" => bspline_constraints(args),
            "IFCVALIDCALENDARDATE" => {
                entity(0).map_or(EvalVal::Unknown, |e| valid_calendar_date(&e))
            }
            "IFCVALIDTIME" => entity(0).map_or(EvalVal::Unknown, |e| {
                let filled = |n: &str| !matches!(e.get(n), None | Some(Value::Null));
                EvalVal::Bool(!filled("SecondComponent") || filled("MinuteComponent"))
            }),
            _ => return None,
        })
    }

    /// `USEDIN(x, 'SCHEMA.CLASSE.ATRIBUTO')`: who points to `x` through this
    /// attribute.
    pub(super) fn used_in(&self, target: &EvalVal, role: &EvalVal) -> EvalVal {
        let (Some(e), EvalVal::Str(role)) = (self.as_entity(target), role) else {
            return EvalVal::Unknown;
        };
        let mut parts = role.split('.').skip(1);
        let (Some(class), Some(attribute)) = (parts.next(), parts.next()) else {
            return EvalVal::Unknown;
        };
        EvalVal::List(
            e.referrers_via_name(class, attribute)
                .into_iter()
                .map(|r| EvalVal::Entity(r.id()))
                .collect(),
        )
    }

    fn as_entity(&self, v: &EvalVal) -> Option<Entity<'m>> {
        match v.unwrap_typed() {
            EvalVal::Entity(id) => self.model.entity(*id),
            _ => None,
        }
    }

    /// The instances of a list. `None` if it is not a list or if some item
    /// could not be read (broken reference, which the reference check reports).
    fn as_entities(&self, v: &EvalVal) -> Option<Vec<Entity<'m>>> {
        match v.unwrap_typed() {
            EvalVal::List(items) => items.iter().map(|i| self.as_entity(i)).collect(),
            _ => None,
        }
    }

    fn as_ratios(&self, v: &EvalVal) -> Option<Vec<f64>> {
        match v {
            EvalVal::Direction(d) => Some(d.clone()),
            other => ratios(&self.as_entity(other)?),
        }
    }

    fn correct_local_placement(&self, axis: &EvalVal, parent: &EvalVal) -> EvalVal {
        if matches!(parent, EvalVal::Null) {
            return EvalVal::Bool(true);
        }
        let (Some(axis), Some(parent)) = (self.as_entity(axis), self.as_entity(parent)) else {
            return EvalVal::Unknown;
        };
        // Placed on a grid axis (`IfcGridPlacement`), the official text does
        // not decide.
        if !parent.is_a("IfcLocalPlacement") {
            return EvalVal::Unknown;
        }
        if axis.is_a("IfcAxis2Placement2D") {
            return EvalVal::Bool(true);
        }
        if axis.is_a("IfcAxis2Placement3D") {
            return parent
                .get_entity("RelativePlacement")
                .and_then(|p| self.entity_dim(&p))
                .map_or(EvalVal::Unknown, |d| EvalVal::Bool(d == 3));
        }
        EvalVal::Unknown
    }

    fn shape_representation(&self, kind: &EvalVal, items: &EvalVal) -> EvalVal {
        let (EvalVal::Str(kind), Some(items)) = (kind.unwrap_typed(), self.as_entities(items))
        else {
            return EvalVal::Unknown;
        };
        let old = self.schema.name.starts_with("IFC2X3");
        let latest = self.schema.name.starts_with("IFC4X3");
        let all = |classes: &[&str]| {
            EvalVal::Bool(items.iter().all(|i| classes.iter().any(|c| i.is_a(c))))
        };
        let all_dim = |class: &str, dim: usize| {
            let mut out = EvalVal::Bool(true);
            for i in &items {
                let ok = if !i.is_a(class) {
                    EvalVal::Bool(false)
                } else {
                    self.entity_dim(i)
                        .map_or(EvalVal::Unknown, |d| EvalVal::Bool(d == dim))
                };
                out = eval_and(out, ok);
            }
            out
        };
        // Types present in all three schemas.
        match kind.as_str() {
            "Curve2D" => return all_dim("IfcCurve", 2),
            "GeometricSet" => {
                return all(&["IfcGeometricSet", "IfcPoint", "IfcCurve", "IfcSurface"]);
            }
            "GeometricCurveSet" => {
                return EvalVal::Bool(items.iter().all(|i| {
                    if i.is_a("IfcGeometricSet") {
                        !i.get_entities("Elements")
                            .iter()
                            .any(|x| x.is_a("IfcSurface"))
                    } else {
                        i.is_a("IfcPoint") || i.is_a("IfcCurve")
                    }
                }));
            }
            "SolidModel" => return all(&["IfcSolidModel"]),
            "Brep" => return all(&["IfcFacetedBrep"]),
            "BoundingBox" => {
                return EvalVal::Bool(items.len() == 1 && items[0].is_a("IfcBoundingBox"));
            }
            "SectionedSpine" => return all(&["IfcSectionedSpine"]),
            "MappedRepresentation" => return all(&["IfcMappedItem"]),
            _ => {}
        }
        if old {
            return match kind.as_str() {
                "Annotation2D" => all(&[
                    "IfcPoint",
                    "IfcCurve",
                    "IfcGeometricCurveSet",
                    "IfcAnnotationFillArea",
                    "IfcDefinedSymbol",
                    "IfcTextLiteral",
                    "IfcDraughtingCallout",
                ]),
                "SurfaceModel" => all(&[
                    "IfcShellBasedSurfaceModel",
                    "IfcFaceBasedSurfaceModel",
                    "IfcFacetedBrep",
                    "IfcFacetedBrepWithVoids",
                ]),
                "SweptSolid" => all(&["IfcSweptAreaSolid"]),
                "CSG" => all(&["IfcBooleanResult"]),
                "Clipping" => all(&["IfcBooleanClippingResult"]),
                "AdvancedSweptSolid" => {
                    all(&["IfcSurfaceCurveSweptAreaSolid", "IfcSweptDiskSolid"])
                }
                _ => EvalVal::Unknown,
            };
        }
        match kind.as_str() {
            "Point" if latest => all(&["IfcPoint", "IfcCartesianPointList"]),
            "Point" => all(&["IfcPoint"]),
            "PointCloud" => all(&["IfcCartesianPointList3D"]),
            "Curve" => all(&["IfcCurve"]),
            "Curve3D" => all_dim("IfcCurve", 3),
            "Segment" if latest => all(&["IfcSegment"]),
            "SectionedSurface" if latest => all(&["IfcSectionedSurface"]),
            "Surface" => all(&["IfcSurface"]),
            "Surface2D" => all_dim("IfcSurface", 2),
            "Surface3D" => all_dim("IfcSurface", 3),
            "FillArea" => all(&["IfcAnnotationFillArea"]),
            "Text" => all(&["IfcTextLiteral"]),
            "AdvancedSurface" => all(&["IfcBSplineSurface"]),
            "Annotation2D" => all(&[
                "IfcPoint",
                "IfcCurve",
                "IfcGeometricCurveSet",
                "IfcAnnotationFillArea",
                "IfcTextLiteral",
            ]),
            "Tessellation" => all(&["IfcTessellatedItem"]),
            "SurfaceOrSolidModel" => all(&[
                "IfcTessellatedItem",
                "IfcShellBasedSurfaceModel",
                "IfcFaceBasedSurfaceModel",
                "IfcSolidModel",
            ]),
            "SurfaceModel" => all(&[
                "IfcTessellatedItem",
                "IfcShellBasedSurfaceModel",
                "IfcFaceBasedSurfaceModel",
            ]),
            "SweptSolid" => EvalVal::Bool(items.iter().all(|i| {
                (i.is_a("IfcExtrudedAreaSolid") || i.is_a("IfcRevolvedAreaSolid"))
                    && !i.is_a("IfcExtrudedAreaSolidTapered")
                    && !i.is_a("IfcRevolvedAreaSolidTapered")
            })),
            "AdvancedSweptSolid" if latest => all(&[
                "IfcSweptAreaSolid",
                "IfcSweptDiskSolid",
                "IfcSectionedSolidHorizontal",
            ]),
            "AdvancedSweptSolid" => all(&["IfcSweptAreaSolid", "IfcSweptDiskSolid"]),
            "CSG" => all(&["IfcBooleanResult", "IfcCsgPrimitive3D", "IfcCsgSolid"]),
            "Clipping" => all(&["IfcCsgSolid", "IfcBooleanClippingResult"]),
            "AdvancedBrep" => all(&["IfcManifoldSolidBrep"]),
            "LightSource" => all(&["IfcLightSource"]),
            // `OTHERWISE : RETURN(?)`: free representation name.
            _ => EvalVal::Unknown,
        }
    }

    fn topology_representation(&self, kind: &EvalVal, items: &EvalVal) -> EvalVal {
        let (EvalVal::Str(kind), Some(items)) = (kind.unwrap_typed(), self.as_entities(items))
        else {
            return EvalVal::Unknown;
        };
        let classes: &[&str] = match kind.as_str() {
            "Vertex" => &["IfcVertex"],
            "Edge" => &["IfcEdge"],
            "Path" => &["IfcPath"],
            "Face" => &["IfcFace"],
            "Shell" => &["IfcOpenShell", "IfcClosedShell"],
            "Undefined" => return EvalVal::Bool(true),
            _ => return EvalVal::Unknown,
        };
        EvalVal::Bool(items.iter().all(|i| classes.iter().any(|c| i.is_a(c))))
    }

    /// The exponents of an `IfcDimensionalExponents`, or the derived ones of
    /// `IfcSIUnit`.
    fn as_dims(&self, v: &EvalVal) -> Option<Dims> {
        if let EvalVal::Dims(d) = v {
            return Some(*d);
        }
        let e = self.as_entity(v)?;
        let args = e.args();
        let mut out = [0; 7];
        for (o, a) in out.iter_mut().zip(&args) {
            *o = a.as_f64()? as i64;
        }
        (args.len() == 7).then_some(out)
    }

    fn correct_dimensions(&self, unit: &EvalVal, dims: &EvalVal) -> EvalVal {
        let (EvalVal::Enum(unit), Some(dims)) = (unit, self.as_dims(dims)) else {
            return EvalVal::Unknown;
        };
        unit_dimensions(unit).map_or(EvalVal::Unknown, |d| EvalVal::Bool(d == dims))
    }

    fn correct_units(&self, units: &EvalVal) -> EvalVal {
        let Some(units) = self.as_entities(units) else {
            return EvalVal::Unknown;
        };
        let mut seen = HashSet::new();
        let mut money = 0;
        for u in &units {
            if u.is_a("IfcMonetaryUnit") {
                money += 1;
                continue;
            }
            let family = u.is_a("IfcDerivedUnit");
            if let Some(t) = u.get_enum("UnitType")
                && t != "USERDEFINED"
                && !seen.insert((family, t))
            {
                return EvalVal::Bool(false);
            }
        }
        EvalVal::Bool(money <= 1)
    }

    fn correct_fill_style(&self, styles: &EvalVal) -> EvalVal {
        let Some(styles) = self.as_entities(styles) else {
            return EvalVal::Unknown;
        };
        let count = |classes: &[&str]| {
            styles
                .iter()
                .filter(|s| classes.iter().any(|c| s.is_a(c)))
                .count()
        };
        let external = count(&["IfcExternallyDefinedHatchStyle"]);
        let hatching = count(&["IfcFillAreaStyleHatching"]);
        let tiles = count(&["IfcFillAreaStyleTiles"]);
        // `IfcColour` is a SELECT of these two.
        let colour = count(&["IfcColourSpecification", "IfcPreDefinedColour"]);
        EvalVal::Bool(
            external <= 1
                && (external == 0 || hatching + tiles + colour == 0)
                && colour <= 1
                && (hatching == 0 || tiles == 0),
        )
    }

    fn correct_object_assignment(&self, kind: &EvalVal, objects: &EvalVal) -> EvalVal {
        let kind = match kind {
            EvalVal::Null => return EvalVal::Bool(true),
            EvalVal::Enum(k) => k.as_str(),
            _ => return EvalVal::Unknown,
        };
        let class = match kind {
            "NOTDEFINED" => return EvalVal::Bool(true),
            "PRODUCT" => "IfcProduct",
            "PROCESS" => "IfcProcess",
            "CONTROL" => "IfcControl",
            "RESOURCE" => "IfcResource",
            "ACTOR" => "IfcActor",
            "GROUP" => "IfcGroup",
            "PROJECT" => "IfcProject",
            _ => return EvalVal::Unknown,
        };
        match self.as_entities(objects) {
            Some(o) => EvalVal::Bool(o.iter().all(|x| x.is_a(class))),
            None => EvalVal::Unknown,
        }
    }
}

fn list_len(e: &Entity<'_>, name: &str) -> Option<usize> {
    match e.get(name)?.untyped() {
        Value::List(l) => Some(l.len()),
        _ => None,
    }
}

fn numbers(e: &Entity<'_>, name: &str) -> Option<Vec<f64>> {
    match e.get(name)?.untyped() {
        Value::List(l) => l.iter().map(|v| v.as_f64()).collect(),
        _ => None,
    }
}

fn ratios(e: &Entity<'_>) -> Option<Vec<f64>> {
    numbers(e, "DirectionRatios")
}

fn normalise(v: &[f64]) -> Option<Vec<f64>> {
    let mag = v.iter().map(|x| x * x).sum::<f64>().sqrt();
    (mag > 0.0).then(|| v.iter().map(|x| x / mag).collect())
}

/// Vector perpendicular to both; the rules only care about its length.
fn cross_product(a: Option<Vec<f64>>, b: Option<Vec<f64>>) -> EvalVal {
    let unit = |v: Option<Vec<f64>>| v.filter(|v| v.len() == 3).and_then(|v| normalise(&v));
    let (Some(a), Some(b)) = (unit(a), unit(b)) else {
        return EvalVal::Unknown;
    };
    let c = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    EvalVal::Vector(c.iter().map(|x| x * x).sum::<f64>().sqrt())
}

fn dot_product(a: Option<Vec<f64>>, b: Option<Vec<f64>>) -> EvalVal {
    let (Some(a), Some(b)) = (a, b) else {
        return EvalVal::Unknown;
    };
    if a.len() != b.len() {
        return EvalVal::Unknown;
    }
    match (normalise(&a), normalise(&b)) {
        (Some(a), Some(b)) => EvalVal::Real(a.iter().zip(&b).map(|(x, y)| x * y).sum()),
        _ => EvalVal::Unknown,
    }
}

/// Equal names among properties or quantities of the same set.
fn unique_names(items: &[Entity<'_>]) -> EvalVal {
    let mut seen = HashSet::new();
    let unique = items
        .iter()
        .filter_map(|e| e.get_str("Name"))
        .all(|n| seen.insert(n));
    EvalVal::Bool(unique)
}

/// Psets with the same name on the same object. Other sets (quantities, for
/// example) are not counted, as in the official text.
fn unique_pset_names<'m>(sets: impl Iterator<Item = Entity<'m>>) -> EvalVal {
    let mut ids = HashSet::new();
    let mut names = HashSet::new();
    for s in sets {
        // It is a SET: the same Pset linked twice counts only once.
        if !ids.insert(s.id()) || !s.is_a("IfcPropertySet") {
            continue;
        }
        if let Some(n) = s.get_str("Name")
            && !names.insert(n)
        {
            return EvalVal::Bool(false);
        }
    }
    EvalVal::Bool(true)
}

/// Each segment starts at the point where the previous one ends.
fn consecutive_segments(segments: &EvalVal) -> EvalVal {
    let EvalVal::List(segments) = segments.unwrap_typed() else {
        return EvalVal::Unknown;
    };
    let ends = |v: &EvalVal| match v.unwrap_typed() {
        EvalVal::List(l) => Some((l.first()?.as_i64()?, l.last()?.as_i64()?)),
        _ => None,
    };
    let Some(ends) = segments.iter().map(ends).collect::<Option<Vec<_>>>() else {
        return EvalVal::Unknown;
    };
    EvalVal::Bool(ends.windows(2).all(|w| w[0].1 == w[1].0))
}

/// `IfcConstraintsParamBSpline(Degree, UpKnots, UpCp, KnotMult, Knots)`.
fn bspline_constraints(args: &[EvalVal]) -> EvalVal {
    let int = |i: usize| args.get(i).and_then(EvalVal::as_i64);
    let list = |i: usize| match args.get(i).map(EvalVal::unwrap_typed) {
        Some(EvalVal::List(l)) => l.iter().map(EvalVal::as_f64).collect::<Option<Vec<_>>>(),
        _ => None,
    };
    let (Some(degree), Some(up_knots), Some(up_cp), Some(mult), Some(knots)) =
        (int(0), int(1), int(2), list(3), list(4))
    else {
        return EvalVal::Unknown;
    };
    let n = up_knots.max(0) as usize;
    if mult.len() < n || knots.len() < n {
        return EvalVal::Unknown;
    }
    let mult: Vec<i64> = mult[..n].iter().map(|m| *m as i64).collect();
    let knots = &knots[..n];
    if degree < 1
        || up_knots < 2
        || up_cp < degree
        || mult.iter().sum::<i64>() != degree + up_cp + 2
    {
        return EvalVal::Bool(false);
    }
    let last = n - 1;
    let multiplicities = mult.iter().enumerate().all(|(i, k)| {
        let max = if i == 0 || i == last {
            degree + 1
        } else {
            degree
        };
        (1..=max).contains(k)
    });
    EvalVal::Bool(multiplicities && knots.windows(2).all(|w| w[1] > w[0]))
}

fn valid_calendar_date(e: &Entity<'_>) -> EvalVal {
    let part = |n: &str| e.get_f64(n).map(|v| v as i64);
    let (Some(day), Some(month), Some(year)) = (
        part("DayComponent"),
        part("MonthComponent"),
        part("YearComponent"),
    ) else {
        return EvalVal::Unknown;
    };
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = match month {
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => 31,
    };
    EvalVal::Bool((1..=days).contains(&day))
}

/// Length in bits of a STEP BINARY value: the first digit says how many bits
/// are unused at the start of the second.
pub(super) fn binary_bits(v: &EvalVal) -> EvalVal {
    let EvalVal::Str(s) = v.unwrap_typed() else {
        return EvalVal::Unknown;
    };
    match s.chars().next().and_then(|c| c.to_digit(4)) {
        Some(unused) if s.is_ascii() => EvalVal::Int((s.len() as i64 - 1) * 4 - i64::from(unused)),
        _ => EvalVal::Unknown,
    }
}

/// `IfcDimensionsForSiUnit`: length, mass, time, current, temperature, amount
/// of substance and luminous intensity.
fn si_dimensions(name: &str) -> Dims {
    match name {
        "METRE" => [1, 0, 0, 0, 0, 0, 0],
        "SQUARE_METRE" => [2, 0, 0, 0, 0, 0, 0],
        "CUBIC_METRE" => [3, 0, 0, 0, 0, 0, 0],
        "GRAM" => [0, 1, 0, 0, 0, 0, 0],
        "SECOND" => [0, 0, 1, 0, 0, 0, 0],
        "AMPERE" => [0, 0, 0, 1, 0, 0, 0],
        "KELVIN" | "DEGREE_CELSIUS" => [0, 0, 0, 0, 1, 0, 0],
        "MOLE" => [0, 0, 0, 0, 0, 1, 0],
        "CANDELA" | "LUMEN" => [0, 0, 0, 0, 0, 0, 1],
        "HERTZ" | "BECQUEREL" => [0, 0, -1, 0, 0, 0, 0],
        "NEWTON" => [1, 1, -2, 0, 0, 0, 0],
        "PASCAL" => [-1, 1, -2, 0, 0, 0, 0],
        "JOULE" => [2, 1, -2, 0, 0, 0, 0],
        "WATT" => [2, 1, -3, 0, 0, 0, 0],
        "COULOMB" => [0, 0, 1, 1, 0, 0, 0],
        "VOLT" => [2, 1, -3, -1, 0, 0, 0],
        "FARAD" => [-2, -1, 4, 2, 0, 0, 0],
        "OHM" => [2, 1, -3, -2, 0, 0, 0],
        "SIEMENS" => [-2, -1, 3, 2, 0, 0, 0],
        "WEBER" => [2, 1, -2, -1, 0, 0, 0],
        "TESLA" => [0, 1, -2, -1, 0, 0, 0],
        "HENRY" => [2, 1, -2, -2, 0, 0, 0],
        "LUX" => [-2, 0, 0, 0, 0, 0, 1],
        "GRAY" | "SIEVERT" => [2, 0, -2, 0, 0, 0, 0],
        // RADIAN, STERADIAN and the OTHERWISE of the official text.
        _ => [0; 7],
    }
}

/// Dimensions that `IfcCorrectDimensions` requires of each unit type.
///
/// The IFC2x3 text has swapped exponents for capacitance, which not even the
/// farad would satisfy; here the value corrected in IFC4 applies, in all three
/// schemas.
fn unit_dimensions(unit: &str) -> Option<Dims> {
    let si = match unit {
        "LENGTHUNIT" => "METRE",
        "MASSUNIT" => "GRAM",
        "TIMEUNIT" => "SECOND",
        "ELECTRICCURRENTUNIT" => "AMPERE",
        "THERMODYNAMICTEMPERATUREUNIT" => "KELVIN",
        "AMOUNTOFSUBSTANCEUNIT" => "MOLE",
        "LUMINOUSINTENSITYUNIT" => "CANDELA",
        "PLANEANGLEUNIT" => "RADIAN",
        "SOLIDANGLEUNIT" => "STERADIAN",
        "AREAUNIT" => "SQUARE_METRE",
        "VOLUMEUNIT" => "CUBIC_METRE",
        "ABSORBEDDOSEUNIT" => "GRAY",
        "RADIOACTIVITYUNIT" => "BECQUEREL",
        "ELECTRICCAPACITANCEUNIT" => "FARAD",
        "DOSEEQUIVALENTUNIT" => "SIEVERT",
        "ELECTRICCHARGEUNIT" => "COULOMB",
        "ELECTRICCONDUCTANCEUNIT" => "SIEMENS",
        "ELECTRICVOLTAGEUNIT" => "VOLT",
        "ELECTRICRESISTANCEUNIT" => "OHM",
        "ENERGYUNIT" => "JOULE",
        "FORCEUNIT" => "NEWTON",
        "FREQUENCYUNIT" => "HERTZ",
        "INDUCTANCEUNIT" => "HENRY",
        "ILLUMINANCEUNIT" => "LUX",
        "LUMINOUSFLUXUNIT" => "LUMEN",
        "MAGNETICFLUXUNIT" => "WEBER",
        "MAGNETICFLUXDENSITYUNIT" => "TESLA",
        "POWERUNIT" => "WATT",
        "PRESSUREUNIT" => "PASCAL",
        _ => return None,
    };
    Some(si_dimensions(si))
}
