use glam::{DMat4, DVec3};

/// Working triangle mesh, in `f64`.
///
/// Triangles counterclockwise as seen from outside (normal pointing out of the
/// solid).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// Adds a vertex and returns its index.
    pub fn push_vertex(&mut self, p: DVec3) -> u32 {
        self.positions.push(p);
        (self.positions.len() - 1) as u32
    }

    pub fn push_triangle(&mut self, a: u32, b: u32, c: u32) {
        self.triangles.push([a, b, c]);
    }

    /// Adds a quad `a b c d` (counterclockwise) as two triangles.
    pub fn push_quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.triangles.push([a, b, c]);
        self.triangles.push([a, c, d]);
    }

    /// Appends another mesh to this one.
    pub fn append(&mut self, other: &Mesh) {
        let base = self.positions.len() as u32;
        self.positions.extend_from_slice(&other.positions);
        self.triangles.extend(
            other
                .triangles
                .iter()
                .map(|t| [t[0] + base, t[1] + base, t[2] + base]),
        );
    }

    /// Applies a transformation to all vertices. If the transformation mirrors
    /// (negative determinant), flips the triangles to keep the normals pointing
    /// out.
    pub fn transform(&mut self, m: &DMat4) {
        for p in &mut self.positions {
            *p = m.transform_point3(*p);
        }
        if m.determinant() < 0.0 {
            self.flip();
        }
    }

    pub fn transformed(mut self, m: &DMat4) -> Self {
        self.transform(m);
        self
    }

    /// Flips the orientation of all triangles.
    pub fn flip(&mut self) {
        for t in &mut self.triangles {
            t.swap(1, 2);
        }
    }

    /// Signed volume (positive for a closed mesh with outward normals).
    /// Translates by the first position to avoid numerical cancellation far
    /// from the origin.
    pub fn signed_volume(&self) -> f64 {
        let Some(&origin) = self.positions.first() else {
            return 0.0;
        };
        self.triangles
            .iter()
            .map(|t| {
                let [a, b, c] = t.map(|i| self.positions[i as usize] - origin);
                a.dot(b.cross(c)) / 6.0
            })
            .sum()
    }

    /// Bounding box `(min, max)`, or `None` if empty. With triangles, only the
    /// vertices they actually use count (orphan vertices are ignored).
    pub fn bounds(&self) -> Option<(DVec3, DVec3)> {
        if !self.triangles.is_empty() {
            let mut it = self
                .triangles
                .iter()
                .flatten()
                .filter_map(|&i| self.positions.get(i as usize));
            let first = *it.next()?;
            return Some(it.fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))));
        }
        let first = *self.positions.first()?;
        Some(
            self.positions
                .iter()
                .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))),
        )
    }

    /// Removes degenerate triangles (area ~0) and invalid indices.
    pub fn remove_degenerate(&mut self) {
        let n = self.positions.len() as u32;
        let pos = &self.positions;
        self.triangles.retain(|t| {
            if t.iter().any(|&i| i >= n) || t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
                return false;
            }
            let [a, b, c] = t.map(|i| pos[i as usize]);
            (b - a).cross(c - a).length_squared() > 1e-20
        });
    }
}

#[cfg(test)]
#[path = "mesh_tests.rs"]
mod tests;
