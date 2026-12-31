//! Elements that an edit took out of a model. They leave the scene, and come
//! back with the same mesh when the edit is undone: reading the file again
//! would take much longer.

use std::collections::{HashMap, HashSet};

use glam::{DAffine3, DVec3};

use clareza_geometry::ElementMesh;
use clareza_model::EntityId;

use crate::index::ElementRecord;
use crate::scene::{Scene, ViewState, box_meshless, drawn_parts, transform_elements};

/// An element out of the scene, as it was when it left.
pub(crate) struct Taken {
    /// Its position among the elements of the model.
    at: usize,
    mesh: ElementMesh,
    exact: Option<ElementMesh>,
    record: ElementRecord,
    meshless: bool,
    /// Where the model and the scene were.
    placement: DAffine3,
    origin: DVec3,
}

/// From each global index before to the one now. `None`: it left.
pub type Moves = Vec<Option<usize>>;

enum Slot {
    /// Position before.
    Old(usize),
    Back(Box<Taken>),
}

impl Scene {
    /// Takes out the elements that the model at `pos` no longer has, and puts
    /// back the ones it has again.
    pub(crate) fn follow_elements(&mut self, pos: usize) {
        let (geometry, records) = (&mut self.geometry, &mut self.index.records);
        let m = &mut self.models[pos];
        let range = m.range.clone();
        let has = |id: EntityId| m.model.entity(id).is_some();
        let leaving = (geometry.elements[range.clone()].iter()).any(|e| !has(e.id));
        let returning = m.taken.iter().any(|t| has(t.mesh.id));
        if !leaving && !returning {
            return;
        }

        let old_len = geometry.elements.len();
        let mut order: Vec<Slot> = (0..range.len()).map(Slot::Old).collect();
        // The last to leave comes back first: each one lands where it was.
        for t in std::mem::take(&mut m.taken).into_iter().rev() {
            match has(t.mesh.id) {
                true => order.insert(t.at.min(order.len()), Slot::Back(Box::new(t))),
                false => m.taken.push(t),
            }
        }
        m.taken.reverse();

        let mut meshes: Vec<Option<ElementMesh>> = (geometry.elements.splice(range.clone(), []))
            .map(Some)
            .collect();
        let mut rows: Vec<Option<ElementRecord>> =
            records.splice(range.clone(), []).map(Some).collect();
        let mut exact: Option<Vec<Option<ElementMesh>>> = m
            .exact
            .take()
            .map(|all| all.into_iter().map(Some).collect());
        let (placement, origin) = (m.placement, geometry.origin);
        let mut moves: Moves = (0..old_len)
            .map(|i| (!range.contains(&i)).then_some(i))
            .collect();
        let (mut now, mut now_rows) = (Vec::new(), Vec::new());
        let mut now_exact = exact.as_ref().map(|_| Vec::new());
        let mut out = Vec::new();
        for (at, slot) in order.into_iter().enumerate() {
            match slot {
                Slot::Old(i) => {
                    let (Some(mesh), Some(record)) = (meshes[i].take(), rows[i].take()) else {
                        continue;
                    };
                    let read = exact.as_mut().and_then(|all| all[i].take());
                    if m.model.entity(mesh.id).is_none() {
                        out.push(Taken {
                            at,
                            exact: read,
                            record,
                            meshless: m.meshless.remove(&mesh.id).is_some(),
                            placement,
                            origin,
                            mesh,
                        });
                        continue;
                    }
                    moves[range.start + i] = Some(range.start + now.len());
                    now.push(mesh);
                    now_rows.push(record);
                    if let (Some(all), Some(read)) = (&mut now_exact, read) {
                        all.push(read);
                    }
                }
                Slot::Back(mut t) => {
                    if t.meshless {
                        m.meshless.insert(t.mesh.id, Vec::new());
                    }
                    if let Some(all) = &mut now_exact {
                        let read = t.exact.take().unwrap_or_else(|| {
                            let mut read = [t.mesh.clone()];
                            let back = t.placement.inverse();
                            transform_elements(&mut read, back, t.origin, m.origin);
                            let [read] = read;
                            read
                        });
                        all.push(read);
                    }
                    if (t.placement, t.origin) != (placement, origin) {
                        let step = placement * t.placement.inverse();
                        let one = std::slice::from_mut(&mut t.mesh);
                        transform_elements(one, step, t.origin, origin);
                    }
                    now.push(t.mesh);
                    now_rows.push(t.record);
                }
            }
        }
        // Back to front: coming back, the first one is the first to land.
        out.reverse();
        m.taken.extend(out);
        m.exact = now_exact;

        let len = now.len();
        m.triangles = now.iter().map(ElementMesh::triangle_count).sum();
        m.range = range.start..range.start + len;
        m.geometry_index = (now.iter().enumerate())
            .map(|(i, e)| (e.id, range.start + i))
            .collect();
        let drawn: HashSet<EntityId> = (now.iter().map(|e| e.id))
            .filter(|id| !m.meshless.contains_key(id))
            .collect();
        for (&id, parts) in &mut m.meshless {
            *parts = m
                .model
                .entity(id)
                .map_or(vec![], |e| drawn_parts(e, &drawn));
        }
        let at: HashMap<EntityId, usize> = now.iter().enumerate().map(|(i, e)| (e.id, i)).collect();
        box_meshless(&mut now, &m.meshless, |id| at.get(&id).copied());
        geometry.elements.splice(range.start..range.start, now);
        records.splice(range.start..range.start, now_rows);
        for (i, r) in records.iter_mut().enumerate().skip(range.start) {
            r.geom_idx = i;
        }
        let shift = |i: usize| i - range.len() + len;
        for to in moves[range.end..].iter_mut().flatten() {
            *to = shift(*to);
        }
        for m in &mut self.models[pos + 1..] {
            m.range = shift(m.range.start)..shift(m.range.end);
            m.geometry_index.values_mut().for_each(|i| *i = shift(*i));
        }
        self.moves = Some(match self.moves.take() {
            Some(first) => (first.into_iter()).map(|i| moves[i?]).collect(),
            None => moves,
        });
    }

    /// Where the elements went since the last call. `None`: they are all where
    /// they were.
    pub fn take_moves(&mut self) -> Option<Moves> {
        self.moves.take()
    }
}

impl ViewState {
    /// The elements changed places.
    pub fn follow(&mut self, moves: &Moves, scene: &Scene) {
        let go = |set: &mut HashSet<usize>| {
            *set = (set.iter().filter_map(|&i| *moves.get(i)?)).collect();
        };
        go(&mut self.selected);
        go(&mut self.hidden);
        go(&mut self.superseded);
        if let Some(all) = &mut self.isolated {
            go(all);
            // With none of them left, the whole scene would be hidden.
            if all.is_empty() {
                self.isolated = None;
                self.focus = false;
            }
        }
        self.primary = (self.primary)
            .filter(|k| (scene.model(k.model)).is_some_and(|m| m.model.entity(k.id).is_some()));
        self.meshless = scene.meshless();
        self.hidden_models = scene.hidden_ranges();
        self.dirty = true;
    }
}
