//! Moves a whole model, in plan and in height, by what everything is placed
//! from. The elements of a model may start from many placements, and some from
//! none.

use std::collections::{BTreeMap, HashMap, HashSet};

use clareza_geometry::placement::object_placement;
use clareza_i18n::t;
use clareza_model::EntityId;
use clareza_step::OwnedValue;
use glam::{DAffine3, DMat3, DMat4, DVec3};

use crate::EditError;
use crate::context::PatchBuilder;
use crate::spatial::{axis2_matrix, clean_zero, dir_vec3};

/// The movement: turns in plan around the origin of the file (radians,
/// counterclockwise) and then moves (m).
pub fn motion(angle: f64, shift: DVec3) -> DAffine3 {
    let turn = match angle == 0.0 {
        true => DMat3::IDENTITY,
        false => DMat3::from_rotation_z(angle),
    };
    DAffine3::from_mat3_translation(turn, shift)
}

struct Mover<'a, 'm> {
    pb: &'a mut PatchBuilder<'m>,
    /// In the unit of the file.
    motion: DMat4,
    turns: bool,
    /// What earlier operations of the batch refer to: it is never changed in
    /// place.
    used: HashSet<EntityId>,
    /// Directions created here, by their exact values.
    directions: HashMap<[u64; 3], EntityId>,
    /// A placement with only the movement, for what has another way of being
    /// placed.
    base: Option<EntityId>,
}

pub(crate) fn move_model(
    pb: &mut PatchBuilder<'_>,
    angle: f64,
    shift: DVec3,
) -> Result<(), EditError> {
    if !angle.is_finite() || !shift.is_finite() {
        return Err(EditError::InvalidValue(t!("edit-err-coordinates").into()));
    }
    let shift = shift / pb.model.units().length_scale;
    let used = pb.changed_refs();
    let mut mover = Mover {
        motion: DMat4::from(motion(angle, shift)),
        turns: angle != 0.0,
        used,
        directions: HashMap::new(),
        base: None,
        pb,
    };
    // What has no placement, and the grids that place others, are read before
    // anything moves.
    let loose = mover.unplaced();
    mover.lost_grid_placements()?;
    mover.local_placements()?;
    mover.linear_placements()?;
    for id in loose {
        let base = mover.new_base()?;
        mover.put(id, "ObjectPlacement", OwnedValue::Ref(base))?;
    }
    Ok(())
}

impl Mover<'_, '_> {
    fn value(&self, id: EntityId, name: &str) -> Option<OwnedValue> {
        let at = self.pb.attr_idx(id, name)?;
        self.pb.get_args(id).ok()?.get(at).cloned()
    }

    /// Only if it exists: what refers to nothing is read as empty.
    fn entity(&self, id: EntityId, name: &str) -> Option<EntityId> {
        match self.value(id, name)? {
            OwnedValue::Ref(id) => self.pb.class_name(id).map(|_| id),
            _ => None,
        }
    }

    fn put(&mut self, id: EntityId, name: &str, value: OwnedValue) -> Result<(), EditError> {
        let mut args = self.pb.get_args(id)?;
        let at = self.pb.attr_idx(id, name).filter(|&i| i < args.len());
        let at = at.ok_or_else(|| EditError::UnknownAttribute {
            class: self.pb.class_name(id).unwrap_or_default().to_owned(),
            attr: name.to_owned(),
        })?;
        args[at] = value;
        self.pb.set_args(id, args);
        Ok(())
    }

    /// Only these refer to it: it can change in place.
    fn is_only_of(&self, id: EntityId, owners: &[EntityId]) -> bool {
        !self.used.contains(&id)
            && (self.pb.model.entity(id))
                .is_some_and(|e| (e.referenced_by()).all(|(r, _)| owners.contains(&r.id())))
    }

    /// What is drawn, or places others, straight from the coordinates of the
    /// file.
    fn unplaced(&self) -> Vec<EntityId> {
        let all = self.pb.live_instances_of("IfcProduct", true);
        let given = |id, name| !matches!(self.value(id, name), None | Some(OwnedValue::Null));
        (all.into_iter())
            .filter(|&id| self.entity(id, "ObjectPlacement").is_none())
            .filter(|&id| {
                let own = ["IfcGrid", "IfcAlignment"]
                    .iter()
                    .any(|c| self.pb.is_a(id, c));
                own || given(id, "Representation")
            })
            .collect()
    }

    /// Placed by axes that no grid has, or by a grid and something else that
    /// would both move: they become ordinary placements.
    fn lost_grid_placements(&mut self) -> Result<(), EditError> {
        let all = self.pb.live_instances_of("IfcGridPlacement", true);
        if all.is_empty() {
            return Ok(());
        }
        let grids = self.pb.model.instances_of("IfcGrid", true);
        // Of each axis, whether its grid has a placement.
        let mut axes: HashMap<EntityId, bool> = HashMap::new();
        for g in &grids {
            let placed = g.get_entity("ObjectPlacement").is_some();
            for list in ["UAxes", "VAxes", "WAxes"] {
                axes.extend(g.get_entities(list).iter().map(|a| (a.id(), placed)));
            }
        }
        for id in all {
            let Some(e) = self.pb.model.entity(id) else {
                continue;
            };
            let crossing = e.get_entity("PlacementLocation");
            let axis = crossing.and_then(|c| c.get_entities("IntersectingAxes").first().copied());
            let grid = axis.and_then(|a| axes.get(&a.id()));
            let parent = self.entity(id, "PlacementRelTo").is_some();
            // Its grid moves, or what it is relative to: one of them.
            if grid.is_some_and(|placed| *placed || !parent) || grid.is_none() && parent {
                continue;
            }
            // What cannot be read is not drawn either.
            let Ok(now) = object_placement(e) else {
                continue;
            };
            let axis = self.new_axis(self.motion * now)?;
            let args = self.pb.build_args(
                "IfcLocalPlacement",
                &[("RelativePlacement", OwnedValue::Ref(axis))],
            )?;
            self.pb.set_class(id, "IFCLOCALPLACEMENT", args);
        }
        Ok(())
    }

    fn local_placements(&mut self) -> Result<(), EditError> {
        // By what places them, which many can share.
        let mut roots: BTreeMap<EntityId, Vec<EntityId>> = BTreeMap::new();
        let mut odd = Vec::new();
        for id in self.pb.live_instances_of("IfcLocalPlacement", true) {
            let has_parent = self.entity(id, "PlacementRelTo").is_some();
            if has_parent || Some(id) == self.base {
                continue;
            }
            // Made just now, from a grid placement.
            let made = self.pb.model.entity(id);
            if made.is_some_and(|e| !e.is_a("IfcLocalPlacement")) {
                continue;
            }
            match self.entity(id, "RelativePlacement") {
                Some(axis) => roots.entry(axis).or_default().push(id),
                None => odd.push(id),
            }
        }
        for (axis, roots) in roots {
            let Some(now) = axis2_matrix(self.pb, axis) else {
                odd.extend(roots);
                continue;
            };
            let moved = self.moved_axis(axis, &roots, self.motion * now)?;
            if moved != axis {
                for root in roots {
                    self.put(root, "RelativePlacement", OwnedValue::Ref(moved))?;
                }
            }
        }
        // Placed in a way we do not read: what is above them moves.
        for id in odd {
            let base = self.shared_base()?;
            self.put(id, "PlacementRelTo", OwnedValue::Ref(base))?;
        }
        Ok(())
    }

    /// Along a curve that starts from the coordinates of the file.
    fn linear_placements(&mut self) -> Result<(), EditError> {
        for id in self.pb.live_instances_of("IfcLinearPlacement", true) {
            if self.entity(id, "PlacementRelTo").is_none() {
                let base = self.shared_base()?;
                self.put(id, "PlacementRelTo", OwnedValue::Ref(base))?;
            }
        }
        Ok(())
    }

    /// The movement as a placement.
    fn new_base(&mut self) -> Result<EntityId, EditError> {
        let axis = self.new_axis(self.motion)?;
        let relative = ("RelativePlacement", OwnedValue::Ref(axis));
        let args = self.pb.build_args("IfcLocalPlacement", &[relative])?;
        Ok(self.pb.insert("IFCLOCALPLACEMENT", args))
    }

    fn shared_base(&mut self) -> Result<EntityId, EditError> {
        if self.base.is_none() {
            self.base = Some(self.new_base()?);
        }
        self.base.ok_or(EditError::EntityNotFound(0))
    }

    /// The axis system, there or in a new one if it is not only of `owners`.
    fn moved_axis(
        &mut self,
        axis: EntityId,
        owners: &[EntityId],
        to: DMat4,
    ) -> Result<EntityId, EditError> {
        let solid = self.pb.is_a(axis, "IfcAxis2Placement3D");
        if !solid || !self.is_only_of(axis, owners) {
            // Without a turn, it keeps the directions it has.
            let given = (solid && !self.turns).then(|| {
                ["Axis", "RefDirection"].map(|n| self.value(axis, n).unwrap_or(OwnedValue::Null))
            });
            let made = match given {
                Some([z, x]) => {
                    let at = self.new_point(to)?;
                    self.insert_axis(at, z, x)?
                }
                None => self.new_axis(to)?,
            };
            return Ok(made);
        }
        match self.entity(axis, "Location") {
            Some(point) if self.is_only_of(point, &[axis]) => {
                self.put(point, "Coordinates", numbers(to.w_axis.truncate()))?;
            }
            _ => {
                let point = self.new_point(to)?;
                self.put(axis, "Location", OwnedValue::Ref(point))?;
            }
        }
        if self.turns {
            let (x, z) = (to.x_axis.truncate(), to.z_axis.truncate());
            for (name, to) in [("Axis", z), ("RefDirection", x)] {
                let now = self.entity(axis, name);
                if now.and_then(|d| dir_vec3(self.pb, d)) == Some(to) {
                    continue;
                }
                match now.filter(|&d| self.is_only_of(d, &[axis])) {
                    Some(d) => self.put(d, "DirectionRatios", numbers(to))?,
                    None => {
                        let d = self.direction(to)?;
                        self.put(axis, name, OwnedValue::Ref(d))?;
                    }
                }
            }
        }
        Ok(axis)
    }

    fn new_axis(&mut self, to: DMat4) -> Result<EntityId, EditError> {
        let at = self.new_point(to)?;
        let (x, z) = (to.x_axis.truncate(), to.z_axis.truncate());
        let (z, x) = match x == DVec3::X && z == DVec3::Z {
            true => (OwnedValue::Null, OwnedValue::Null),
            false => (
                OwnedValue::Ref(self.direction(z)?),
                OwnedValue::Ref(self.direction(x)?),
            ),
        };
        self.insert_axis(at, z, x)
    }

    fn insert_axis(
        &mut self,
        at: EntityId,
        z: OwnedValue,
        x: OwnedValue,
    ) -> Result<EntityId, EditError> {
        let args = self.pb.build_args(
            "IfcAxis2Placement3D",
            &[
                ("Location", OwnedValue::Ref(at)),
                ("Axis", z),
                ("RefDirection", x),
            ],
        )?;
        Ok(self.pb.insert("IFCAXIS2PLACEMENT3D", args))
    }

    fn new_point(&mut self, to: DMat4) -> Result<EntityId, EditError> {
        let at = ("Coordinates", numbers(to.w_axis.truncate()));
        let args = self.pb.build_args("IfcCartesianPoint", &[at])?;
        Ok(self.pb.insert("IFCCARTESIANPOINT", args))
    }

    fn direction(&mut self, to: DVec3) -> Result<EntityId, EditError> {
        let key = to.to_array().map(f64::to_bits);
        if let Some(id) = self.directions.get(&key) {
            return Ok(*id);
        }
        let args = (self.pb).build_args("IfcDirection", &[("DirectionRatios", numbers(to))])?;
        let id = self.pb.insert("IFCDIRECTION", args);
        self.directions.insert(key, id);
        Ok(id)
    }
}

fn numbers(v: DVec3) -> OwnedValue {
    let all = v.to_array().map(|v| OwnedValue::Real(clean_zero(v)));
    OwnedValue::List(all.to_vec())
}
