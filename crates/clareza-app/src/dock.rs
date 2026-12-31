//! Panel layout: a tree of splits and tab groups around the 3D view, which gets
//! the remaining space. Only the model; the drawing is in `app/dock_ui.rs`.

use clareza_i18n::t;
use std::sync::{Mutex, PoisonError};

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};
use egui_phosphor::regular as icon;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::mark::Mark;

/// Thickness of a collapsed group.
pub const STRIP: f32 = 32.0;
/// Line between two neighbors.
pub const GAP: f32 = 1.0;
const GROUP_MIN: Vec2 = vec2(200.0, 110.0);
const VIEW_MIN: Vec2 = vec2(240.0, 160.0);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pane {
    /// Open files (federation).
    Models,
    Tree,
    SelectionSets,
    /// Saved viewpoints.
    Viewpoints,
    /// Result of "Check all".
    Checks,
    /// IFC × IDS 1.0 check.
    Ids,
    /// Custom rules.
    Rules,
    /// IFC integrity check (STEP, schema, GlobalId, spatial, WHERE).
    Integrity,
    /// 3D clash detection (Hard/Soft, matrix and runs).
    Clashes,
    /// Project issues (BCF).
    Issues,
    /// Revision comparison.
    Revisions,
    Properties,
    Table,
    /// What an extension added.
    Extension(ExtPane),
}

/// A panel from an extension. Each one exists only once and lasts until the
/// program closes: there are few, and this way it is copied like the others.
#[derive(Debug, Clone, Copy)]
pub struct ExtPane(&'static ExtInfo);

#[derive(Debug)]
pub struct ExtInfo {
    pub extension: String,
    pub name: String,
    /// Only known when the extensions folder is read.
    mark: Mutex<Mark>,
}

impl ExtPane {
    pub fn new(extension: &str, name: &str) -> Self {
        static ALL: Mutex<Vec<ExtPane>> = Mutex::new(Vec::new());
        let mut all = ALL.lock().unwrap_or_else(PoisonError::into_inner);
        let old = (all.iter()).find(|p| p.0.extension == extension && p.0.name == name);
        if let Some(p) = old {
            return *p;
        }
        let new = Self(Box::leak(Box::new(ExtInfo {
            extension: extension.to_owned(),
            name: name.to_owned(),
            mark: Mutex::default(),
        })));
        all.push(new);
        new
    }

    pub fn info(self) -> &'static ExtInfo {
        self.0
    }

    pub fn set_mark(self, mark: Mark) {
        *self.0.mark.lock().unwrap_or_else(PoisonError::into_inner) = mark;
    }

    fn mark(self) -> Mark {
        let mark = self.0.mark.lock();
        mark.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

impl PartialEq for ExtPane {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for ExtPane {}

impl std::hash::Hash for ExtPane {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        // By name, which is the same the next time the program opens.
        self.0.extension.hash(state);
        self.0.name.hash(state);
    }
}

impl Serialize for ExtPane {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        (&self.0.extension, &self.0.name).serialize(s)
    }
}

impl<'de> Deserialize<'de> for ExtPane {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let (extension, name) = <(String, String)>::deserialize(d)?;
        Ok(Self::new(&extension, &name))
    }
}

impl Pane {
    /// The program's own.
    pub const ALL: [Pane; 13] = [
        Pane::Models,
        Pane::Tree,
        Pane::SelectionSets,
        Pane::Viewpoints,
        Pane::Checks,
        Pane::Ids,
        Pane::Rules,
        Pane::Integrity,
        Pane::Clashes,
        Pane::Issues,
        Pane::Revisions,
        Pane::Properties,
        Pane::Table,
    ];

    /// The glyph, or an image to paint in the room that it leaves.
    pub fn mark(self) -> Mark {
        match self {
            Pane::Extension(p) => p.mark(),
            _ => Mark::Glyph(self.glyph()),
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            Pane::Models => icon::FILES,
            Pane::Tree => icon::TREE_STRUCTURE,
            Pane::SelectionSets => icon::BOOKMARKS_SIMPLE,
            Pane::Viewpoints => icon::CAMERA,
            Pane::Checks => icon::SEAL_CHECK,
            Pane::Ids => icon::CLIPBOARD_TEXT,
            Pane::Rules => icon::LIST_CHECKS,
            Pane::Integrity => icon::SHIELD_CHECK,
            Pane::Clashes => icon::INTERSECT,
            Pane::Issues => icon::FLAG,
            Pane::Revisions => icon::GIT_DIFF,
            Pane::Properties => icon::INFO,
            Pane::Table => icon::TABLE,
            Pane::Extension(p) => p.mark().text(),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Pane::Models => t!("pane-models"),
            Pane::Tree => t!("pane-tree"),
            Pane::SelectionSets => t!("pane-sets"),
            Pane::Viewpoints => t!("pane-views"),
            Pane::Checks => t!("pane-checks"),
            Pane::Ids => "IDS",
            Pane::Rules => t!("rules"),
            Pane::Integrity => t!("integrity"),
            Pane::Clashes => t!("pane-clashes"),
            Pane::Issues => t!("pane-issues"),
            Pane::Revisions => t!("revisions"),
            Pane::Properties => t!("pane-properties"),
            Pane::Table => t!("table"),
            Pane::Extension(p) => &p.info().name,
        }
    }

    /// Part of the browser (opens together with its other panels).
    pub fn is_nav(self) -> bool {
        !matches!(self, Pane::Properties | Pane::Table | Pane::Extension(_))
    }

    /// Edge where the panel opens when there is no group for it.
    fn home(self) -> Side {
        match self {
            Pane::Properties | Pane::Extension(_) => Side::Right,
            Pane::Table => Side::Bottom,
            _ => Side::Left,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dir {
    /// Side by side.
    Row,
    /// One on top of the other.
    Column,
}

impl Dir {
    pub fn of(self, v: Vec2) -> f32 {
        match self {
            Dir::Row => v.x,
            Dir::Column => v.y,
        }
    }

    pub fn at(self, p: Pos2) -> f32 {
        self.of(p.to_vec2())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

    pub fn dir(self) -> Dir {
        match self {
            Side::Left | Side::Right => Dir::Row,
            Side::Top | Side::Bottom => Dir::Column,
        }
    }

    fn is_first(self) -> bool {
        matches!(self, Side::Left | Side::Top)
    }

    /// Size of a new panel on this side.
    pub fn default_size(self) -> f32 {
        match self.dir() {
            Dir::Row => 320.0,
            Dir::Column => 260.0,
        }
    }

    /// Strip of `size` points on this side of `rect`.
    pub fn slice(self, rect: Rect, size: f32) -> Rect {
        let (mut min, mut max) = (rect.min, rect.max);
        match self {
            Side::Left => max.x = min.x + size,
            Side::Right => min.x = max.x - size,
            Side::Top => max.y = min.y + size,
            Side::Bottom => min.y = max.y - size,
        }
        Rect::from_min_max(min, max)
    }
}

/// Panels stacked in tabs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Group {
    pub tabs: Vec<Pane>,
    pub active: Pane,
    #[serde(default)]
    pub collapsed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Node {
    View,
    Tabs(Group),
    Split { dir: Dir, kids: Vec<Kid> },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Kid {
    /// Size in the split direction. The 3D view's doesn't count: it uses the
    /// rest.
    size: f32,
    node: Node,
}

/// A group (by any of its tabs) or the 3D view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaf {
    View,
    Group(Pane),
}

/// Destination of dragged panels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    /// Tab at position `index`, counted without the dragged panels.
    Tab { with: Pane, index: usize },
    /// Splits the space of `leaf`, which measures `old` in this direction.
    Beside {
        leaf: Leaf,
        side: Side,
        size: f32,
        old: f32,
    },
    /// Whole side of the window.
    Edge { side: Side, size: f32 },
}

/// Draggable divider.
#[derive(Debug, Clone)]
pub struct Splitter {
    path: Vec<usize>,
    index: usize,
    pub dir: Dir,
    pub rect: Rect,
    /// Sizes used in this frame.
    sizes: Vec<f32>,
    /// Where the previous neighbor starts.
    start: f32,
    /// A collapsed neighbor doesn't change size.
    pub fixed: bool,
}

#[derive(Debug, Default)]
pub struct Placed {
    pub groups: Vec<(Pane, Rect)>,
    pub view: Option<Rect>,
    pub splitters: Vec<Splitter>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Layout {
    root: Node,
}

impl Default for Layout {
    fn default() -> Self {
        let nav = Pane::ALL.into_iter().filter(|p| p.is_nav()).collect();
        let kid = |size, node| Kid { size, node };
        Self {
            root: Node::Split {
                dir: Dir::Row,
                kids: vec![
                    kid(350.0, Node::tabs(nav, Pane::Tree)),
                    kid(0.0, Node::View),
                    kid(320.0, Node::tabs(vec![Pane::Properties], Pane::Properties)),
                ],
            },
        }
    }
}

impl Node {
    fn tabs(tabs: Vec<Pane>, active: Pane) -> Self {
        Node::Tabs(Group {
            tabs,
            active,
            collapsed: false,
        })
    }

    fn is(&self, leaf: Leaf) -> bool {
        match (self, leaf) {
            (Node::View, Leaf::View) => true,
            (Node::Tabs(g), Leaf::Group(p)) => g.tabs.contains(&p),
            _ => false,
        }
    }

    fn has_view(&self) -> bool {
        match self {
            Node::View => true,
            Node::Tabs(_) => false,
            Node::Split { kids, .. } => kids.iter().any(|k| k.node.has_view()),
        }
    }

    fn collapsed(&self) -> bool {
        match self {
            Node::View => false,
            Node::Tabs(g) => g.collapsed,
            Node::Split { kids, .. } => kids.iter().all(|k| k.node.collapsed()),
        }
    }

    fn min(&self, along: Dir) -> f32 {
        match self {
            _ if self.collapsed() => STRIP,
            Node::View => along.of(VIEW_MIN),
            Node::Tabs(_) => along.of(GROUP_MIN),
            Node::Split { dir, kids } => {
                let mins = kids.iter().map(|k| k.node.min(along));
                if *dir == along {
                    mins.sum::<f32>() + GAP * (kids.len() - 1) as f32
                } else {
                    mins.fold(0.0, f32::max)
                }
            }
        }
    }

    fn groups<'a>(&'a self, out: &mut Vec<&'a Group>) {
        match self {
            Node::View => {}
            Node::Tabs(g) => out.push(g),
            Node::Split { kids, .. } => kids.iter().for_each(|k| k.node.groups(out)),
        }
    }

    fn group_mut(&mut self, p: Pane) -> Option<&mut Group> {
        match self {
            Node::View => None,
            Node::Tabs(g) => g.tabs.contains(&p).then_some(g),
            Node::Split { kids, .. } => kids.iter_mut().find_map(|k| k.node.group_mut(p)),
        }
    }

    fn remove(&mut self, panes: &[Pane]) {
        match self {
            Node::View => {}
            Node::Tabs(g) => {
                let at = g.tabs.iter().position(|t| *t == g.active).unwrap_or(0);
                g.tabs.retain(|t| !panes.contains(t));
                if !g.tabs.contains(&g.active)
                    && let Some(next) = g.tabs.get(at.min(g.tabs.len().saturating_sub(1)))
                {
                    g.active = *next;
                }
            }
            Node::Split { kids, .. } => kids.iter_mut().for_each(|k| k.node.remove(panes)),
        }
    }

    /// Removes empty groups, single-item splits and repeated splits.
    fn tidy(self) -> Option<Node> {
        match self {
            Node::View => Some(Node::View),
            Node::Tabs(g) => (!g.tabs.is_empty()).then_some(Node::Tabs(g)),
            Node::Split { dir, kids } => {
                let mut out: Vec<Kid> = Vec::new();
                for Kid { size, node } in kids {
                    match node.tidy() {
                        Some(Node::Split { dir: d, kids }) if d == dir => out.extend(kids),
                        Some(node) => out.push(Kid { size, node }),
                        None => {}
                    }
                }
                if out.len() > 1 {
                    Some(Node::Split { dir, kids: out })
                } else {
                    out.pop().map(|k| k.node)
                }
            }
        }
    }

    fn insert_beside(&mut self, leaf: Leaf, side: Side, new: &mut Option<Node>, sizes: [f32; 2]) {
        if self.is(leaf) {
            if let Some(new) = new.take() {
                let old = std::mem::replace(self, Node::View);
                *self = split(side, new, sizes[0], old, sizes[1]);
            }
        } else if let Node::Split { kids, .. } = self {
            for k in kids {
                k.node.insert_beside(leaf, side, new, sizes);
            }
        }
    }

    fn place(&self, rect: Rect, path: &mut Vec<usize>, out: &mut Placed) {
        match self {
            Node::View => out.view = Some(rect),
            Node::Tabs(g) => out.groups.push((g.tabs[0], rect)),
            Node::Split { dir, kids } => {
                let sizes = kid_sizes(*dir, kids, dir.of(rect.size()));
                let mut at = dir.at(rect.min);
                for (i, (k, size)) in kids.iter().zip(&sizes).enumerate() {
                    let r = match dir {
                        Dir::Row => {
                            Rect::from_min_size(pos2(at, rect.min.y), vec2(*size, rect.height()))
                        }
                        Dir::Column => {
                            Rect::from_min_size(pos2(rect.min.x, at), vec2(rect.width(), *size))
                        }
                    };
                    path.push(i);
                    k.node.place(r, path, out);
                    path.pop();
                    if let Some(next) = kids.get(i + 1) {
                        let line = match dir {
                            Dir::Row => Rect::from_min_size(r.right_top(), vec2(GAP, r.height())),
                            Dir::Column => {
                                Rect::from_min_size(r.left_bottom(), vec2(r.width(), GAP))
                            }
                        };
                        out.splitters.push(Splitter {
                            path: path.clone(),
                            index: i,
                            dir: *dir,
                            rect: line,
                            sizes: sizes.clone(),
                            start: at,
                            fixed: k.node.collapsed() || next.node.collapsed(),
                        });
                    }
                    at += size + GAP;
                }
            }
        }
    }
}

fn split(side: Side, new: Node, new_size: f32, old: Node, old_size: f32) -> Node {
    let new = Kid {
        size: new_size,
        node: new,
    };
    let old = Kid {
        size: old_size,
        node: old,
    };
    Node::Split {
        dir: side.dir(),
        kids: if side.is_first() {
            vec![new, old]
        } else {
            vec![old, new]
        },
    }
}

/// Adjusts the sizes to add up to `total`, without going past the minimums if
/// it fits.
fn fit(sizes: &mut [f32], mins: &[f32], total: f32) {
    let sum: f32 = sizes.iter().sum();
    let min_sum: f32 = mins.iter().sum();
    if total <= min_sum || sum <= 0.0 {
        let k = (total / min_sum).max(0.0);
        for (s, m) in sizes.iter_mut().zip(mins) {
            *s = m * k;
        }
    } else if sum < total {
        sizes.iter_mut().for_each(|s| *s *= total / sum);
    } else if sum > total {
        let k = (total - min_sum) / (sum - min_sum);
        for (s, m) in sizes.iter_mut().zip(mins) {
            *s = m + (*s - m) * k;
        }
    }
}

fn kid_sizes(dir: Dir, kids: &[Kid], len: f32) -> Vec<f32> {
    let avail = len - GAP * (kids.len() - 1) as f32;
    let mins: Vec<f32> = kids.iter().map(|k| k.node.min(dir)).collect();
    let mut sizes: Vec<f32> = kids
        .iter()
        .zip(&mins)
        .map(|(k, m)| {
            if k.node.collapsed() {
                STRIP
            } else {
                k.size.max(*m)
            }
        })
        .collect();
    let stretch: Vec<usize> = match kids.iter().position(|k| k.node.has_view()) {
        Some(v) => {
            sizes[v] = 0.0;
            sizes[v] = (avail - sizes.iter().sum::<f32>()).max(mins[v]);
            (0..kids.len()).collect()
        }
        // Without the view, whatever is open shares the whole space.
        None => (0..kids.len())
            .filter(|i| !kids[*i].node.collapsed())
            .collect(),
    };
    let fixed: f32 = (0..kids.len())
        .filter(|i| !stretch.contains(i))
        .map(|i| sizes[i])
        .sum();
    if !stretch.is_empty() {
        let mut s: Vec<f32> = stretch.iter().map(|i| sizes[*i]).collect();
        let m: Vec<f32> = stretch.iter().map(|i| mins[*i]).collect();
        fit(&mut s, &m, avail - fixed);
        for (i, v) in stretch.iter().zip(s) {
            sizes[*i] = v;
        }
    }
    sizes
}

impl Layout {
    pub fn groups(&self) -> Vec<&Group> {
        let mut out = Vec::new();
        self.root.groups(&mut out);
        out
    }

    pub fn group(&self, p: Pane) -> Option<&Group> {
        self.groups().into_iter().find(|g| g.tabs.contains(&p))
    }

    /// It is on screen: front tab of an open group.
    pub fn is_visible(&self, p: Pane) -> bool {
        self.group(p).is_some_and(|g| g.active == p && !g.collapsed)
    }

    /// Group with the most browser panels.
    pub fn nav_group(&self) -> Option<&Group> {
        let nav = |g: &Group| g.tabs.iter().filter(|p| p.is_nav()).count();
        self.groups()
            .into_iter()
            .filter(|g| nav(g) > 0)
            // `max_by_key` keeps the last of a tie; in this function the first
            // one wins.
            .rev()
            .max_by_key(|g| nav(g))
    }

    /// Who an extension panel shares its place with when it opens: another
    /// extension panel or the properties.
    fn beside(&self, p: Pane) -> Option<Pane> {
        if !matches!(p, Pane::Extension(_)) {
            return None;
        }
        let groups = self.groups();
        let mut tabs = groups.iter().flat_map(|g| &g.tabs).copied();
        (tabs.clone().find(|t| matches!(t, Pane::Extension(_))))
            .or_else(|| tabs.find(|t| *t == Pane::Properties))
    }

    /// Shows the panel, reopening it or expanding the group if needed.
    pub fn open(&mut self, p: Pane) {
        if self.group(p).is_none() {
            let nav = self.nav_group().filter(|_| p.is_nav()).map(|g| g.tabs[0]);
            if let Some(g) = (self.beside(p)).and_then(|b| self.root.group_mut(b)) {
                g.tabs.push(p);
            } else if let Some(g) = nav.and_then(|n| self.root.group_mut(n)) {
                let order = |x: Pane| Pane::ALL.iter().position(|a| *a == x);
                let at = g.tabs.iter().position(|t| order(*t) > order(p));
                g.tabs.insert(at.unwrap_or(g.tabs.len()), p);
            } else {
                let side = p.home();
                self.insert_edge(side, Node::tabs(vec![p], p), side.default_size());
            }
        }
        if let Some(g) = self.root.group_mut(p) {
            g.active = p;
            g.collapsed = false;
        }
    }

    pub fn close(&mut self, p: Pane) {
        self.root.remove(&[p]);
        self.tidy();
    }

    pub fn set_collapsed(&mut self, p: Pane, collapsed: bool) {
        if let Some(g) = self.root.group_mut(p) {
            g.collapsed = collapsed;
        }
    }

    fn tidy(&mut self) {
        let root = std::mem::replace(&mut self.root, Node::View);
        self.root = root.tidy().unwrap_or(Node::View);
    }

    fn insert_edge(&mut self, side: Side, node: Node, size: f32) {
        let old = std::mem::replace(&mut self.root, Node::View);
        self.root = split(side, node, size, old, 0.0);
        self.tidy();
    }

    /// Moves the panels to the destination. No effect if the destination
    /// disappears along with them.
    pub fn move_to(&mut self, panes: &[Pane], target: Target) {
        let anchor = match target {
            Target::Tab { with, .. }
            | Target::Beside {
                leaf: Leaf::Group(with),
                ..
            } => Some(with),
            _ => None,
        };
        if panes.is_empty() || anchor.is_some_and(|a| panes.contains(&a) || self.group(a).is_none())
        {
            return;
        }
        let active = self
            .group(panes[0])
            .map(|g| g.active)
            .filter(|a| panes.contains(a))
            .unwrap_or(panes[0]);
        self.root.remove(panes);
        match target {
            Target::Tab { with, index } => {
                if let Some(g) = self.root.group_mut(with) {
                    let at = index.min(g.tabs.len());
                    g.tabs.splice(at..at, panes.iter().copied());
                    g.active = active;
                    g.collapsed = false;
                }
                self.tidy();
            }
            Target::Beside {
                leaf,
                side,
                size,
                old,
            } => {
                let mut new = Some(Node::tabs(panes.to_vec(), active));
                let sizes = [size, (old - size).max(1.0)];
                self.root.insert_beside(leaf, side, &mut new, sizes);
                self.tidy();
            }
            Target::Edge { side, size } => {
                self.insert_edge(side, Node::tabs(panes.to_vec(), active), size);
            }
        }
    }

    pub fn place(&self, area: Rect) -> Placed {
        let mut out = Placed::default();
        self.root.place(area, &mut Vec::new(), &mut out);
        out
    }

    /// Moves the divider to the pointer, respecting the neighbors' minimums.
    pub fn drag_splitter(&mut self, s: &Splitter, pointer: Pos2) {
        let mut node = &mut self.root;
        for i in &s.path {
            let Node::Split { kids, .. } = node else {
                return;
            };
            let Some(k) = kids.get_mut(*i) else {
                return;
            };
            node = &mut k.node;
        }
        let Node::Split { kids, .. } = node else {
            return;
        };
        if kids.len() != s.sizes.len() {
            return;
        }
        for (k, size) in kids.iter_mut().zip(&s.sizes) {
            if !k.node.collapsed() {
                k.size = *size;
            }
        }
        let (a, b) = (s.index, s.index + 1);
        let both = s.sizes[a] + s.sizes[b];
        let (min_a, min_b) = (kids[a].node.min(s.dir), kids[b].node.min(s.dir));
        let size = (s.dir.at(pointer) - s.start)
            .min(both - min_b)
            .max(min_a.min(both));
        kids[a].size = size;
        kids[b].size = both - size;
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Reads the saved layout; `None` if it is not usable.
    pub fn from_json(text: &str) -> Option<Self> {
        fn check(n: &Node, views: &mut usize, seen: &mut Vec<Pane>) -> bool {
            match n {
                Node::View => {
                    *views += 1;
                    true
                }
                Node::Tabs(g) => {
                    let new = g.tabs.iter().all(|t| {
                        let new = !seen.contains(t);
                        seen.push(*t);
                        new
                    });
                    new && g.tabs.contains(&g.active)
                }
                Node::Split { kids, .. } => {
                    !kids.is_empty()
                        && kids
                            .iter()
                            .all(|k| k.size.is_finite() && check(&k.node, views, seen))
                }
            }
        }
        let mut layout: Self = serde_json::from_str(text).ok()?;
        let mut views = 0;
        if !check(&layout.root, &mut views, &mut Vec::new()) || views != 1 {
            return None;
        }
        layout.tidy();
        Some(layout)
    }
}

#[cfg(test)]
#[path = "dock_tests.rs"]
mod tests;
