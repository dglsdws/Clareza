//! Compact AABB BVH (both for elements and for the triangles of each mesh) to
//! speed up Hard and Soft tests from O(N·M) to O(N log M).

use glam::Vec3;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub const EMPTY: Self = Self {
        min: Vec3::splat(f32::INFINITY),
        max: Vec3::splat(f32::NEG_INFINITY),
    };

    #[inline]
    pub fn from_min_max(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    #[inline]
    pub fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    #[inline]
    pub fn center(self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    /// Squared minimum distance between two AABBs (`0.0` if they touch or
    /// overlap).
    #[inline]
    pub fn distance_sq(self, other: Self) -> f32 {
        let d = (self.min - other.max)
            .max(other.min - self.max)
            .max(Vec3::ZERO);
        d.length_squared()
    }
}

#[derive(Debug, Clone)]
struct Node {
    bounds: Aabb,
    /// When `count > 0`, it is a leaf covering `indices[first..first + count]`.
    /// When `count == 0`, it is an inner node with children `first` and `first
    /// + 1`.
    first: u32,
    count: u32,
}

/// Linear binary BVH (top-down, split at the median of the longest axis).
#[derive(Debug, Clone)]
pub(crate) struct Bvh {
    nodes: Vec<Node>,
    indices: Vec<u32>,
}

impl Node {
    const EMPTY: Self = Self {
        bounds: Aabb::EMPTY,
        first: 0,
        count: 0,
    };
}

const LEAF_MAX: usize = 4;

impl Bvh {
    pub fn build(items: &[(u32, Aabb)]) -> Self {
        if items.is_empty() {
            return Self {
                nodes: Vec::new(),
                indices: Vec::new(),
            };
        }
        let mut work: Vec<(u32, Aabb, Vec3)> =
            items.iter().map(|&(id, b)| (id, b, b.center())).collect();
        let mut nodes = Vec::with_capacity(items.len() * 2);
        let mut indices = Vec::with_capacity(items.len());
        nodes.push(Node::EMPTY);
        fill_node(0, &mut work, &mut nodes, &mut indices);
        Self { nodes, indices }
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Visits every item whose AABB satisfies `aabb.distance_sq(query) <=
    /// max_dist_sq`.
    pub fn query_within(&self, query: Aabb, max_dist_sq: f32, mut f: impl FnMut(u32)) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = [0u32; 64];
        let mut sp = 1usize;
        stack[0] = 0;

        while sp > 0 {
            sp -= 1;
            let n = &self.nodes[stack[sp] as usize];
            if n.bounds.distance_sq(query) > max_dist_sq {
                continue;
            }
            if n.count > 0 {
                let start = n.first as usize;
                let end = start + n.count as usize;
                for &idx in &self.indices[start..end] {
                    f(idx);
                }
            } else if sp + 2 <= stack.len() {
                stack[sp] = n.first;
                stack[sp + 1] = n.first + 1;
                sp += 2;
            }
        }
    }

    /// Dual BVH-vs-BVH traversal (pruned by a maximum distance `max_dist_sq`
    /// that can be updated during the search). Stops immediately if `f` returns
    /// `true`.
    pub fn traverse_dual(
        a: &Bvh,
        b: &Bvh,
        max_dist_sq: &mut f32,
        mut f: impl FnMut(u32, u32, &mut f32) -> bool,
    ) {
        if a.nodes.is_empty() || b.nodes.is_empty() {
            return;
        }
        let mut stack: Vec<(u32, u32)> = Vec::with_capacity(64);
        stack.push((0, 0));

        while let Some((ia, ib)) = stack.pop() {
            let na = &a.nodes[ia as usize];
            let nb = &b.nodes[ib as usize];
            if na.bounds.distance_sq(nb.bounds) > *max_dist_sq {
                continue;
            }
            let a_leaf = na.count > 0;
            let b_leaf = nb.count > 0;
            match (a_leaf, b_leaf) {
                (true, true) => {
                    let ra = na.first as usize..(na.first + na.count) as usize;
                    let rb = nb.first as usize..(nb.first + nb.count) as usize;
                    for &xa in &a.indices[ra.clone()] {
                        for &xb in &b.indices[rb.clone()] {
                            if f(xa, xb, max_dist_sq) {
                                return;
                            }
                        }
                    }
                }
                (false, true) => {
                    push_ordered(&mut stack, a, b, na.first, ib, na.first + 1, ib);
                }
                (true, false) => {
                    push_ordered(&mut stack, a, b, ia, nb.first, ia, nb.first + 1);
                }
                (false, false) => {
                    let ext_a = (na.bounds.max - na.bounds.min).length_squared();
                    let ext_b = (nb.bounds.max - nb.bounds.min).length_squared();
                    if ext_a >= ext_b {
                        push_ordered(&mut stack, a, b, na.first, ib, na.first + 1, ib);
                    } else {
                        push_ordered(&mut stack, a, b, ia, nb.first, ia, nb.first + 1);
                    }
                }
            }
        }
    }
}

/// Pushes the closest pair last (so it is visited first in the LIFO and
/// tightens `max_dist_sq`).
#[inline]
fn push_ordered(stack: &mut Vec<(u32, u32)>, a: &Bvh, b: &Bvh, a0: u32, b0: u32, a1: u32, b1: u32) {
    let d0 = a.nodes[a0 as usize]
        .bounds
        .distance_sq(b.nodes[b0 as usize].bounds);
    let d1 = a.nodes[a1 as usize]
        .bounds
        .distance_sq(b.nodes[b1 as usize].bounds);
    if d0 <= d1 {
        stack.push((a1, b1));
        stack.push((a0, b0));
    } else {
        stack.push((a0, b0));
        stack.push((a1, b1));
    }
}

fn fill_node(
    slot: u32,
    work: &mut [(u32, Aabb, Vec3)],
    nodes: &mut Vec<Node>,
    indices: &mut Vec<u32>,
) {
    let mut bounds = Aabb::EMPTY;
    let mut c_bounds = Aabb::EMPTY;
    for &(_, b, c) in work.iter() {
        bounds = bounds.union(b);
        c_bounds = c_bounds.union(Aabb::from_min_max(c, c));
    }
    if work.len() <= LEAF_MAX {
        let first = indices.len() as u32;
        for &(id, _, _) in work.iter() {
            indices.push(id);
        }
        nodes[slot as usize] = Node {
            bounds,
            first,
            count: work.len() as u32,
        };
        return;
    }
    let ext = c_bounds.max - c_bounds.min;
    let axis = if ext.x >= ext.y && ext.x >= ext.z {
        0
    } else if ext.y >= ext.z {
        1
    } else {
        2
    };
    let mid = work.len() / 2;
    work.select_nth_unstable_by(mid, |a, b| a.2[axis].total_cmp(&b.2[axis]));

    let first_child = nodes.len() as u32;
    nodes[slot as usize] = Node {
        bounds,
        first: first_child,
        count: 0,
    };
    // The two children are consecutive.
    nodes.extend([Node::EMPTY; 2]);
    let (left, right) = work.split_at_mut(mid);
    fill_node(first_child, left, nodes, indices);
    fill_node(first_child + 1, right, nodes, indices);
}
