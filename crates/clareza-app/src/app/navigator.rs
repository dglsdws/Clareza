//! Navigator (left panel): model tree and selection sets.
//!
//! The tree is flattened into a list of visible rows and only the rows on
//! screen are drawn, to stay smooth with tens of thousands of items. In spatial
//! mode, the elements of each storey are grouped by class; with several models
//! open, each one becomes a root of the tree.

use clareza_core::classes::class_label;
use clareza_i18n::t;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;

use clareza_core::actions::Change;
use clareza_core::undo::{self};
use clareza_model::{EntityId, SpatialNode, display};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontId, Layout, Popup, RichText, Sense,
    Ui, Vec2, pos2, text::LayoutJob, vec2,
};
use egui_phosphor::regular as icon;

use super::ClarezaApp;
use super::extensions_ui::{At, MenuItem, menu_items};
use super::undo_ui::quoted;
use crate::index::TreeMode;
use crate::scene::{ElemKey, ModelEntry, Scene, ViewState};
use crate::theme;

const ROW_H: f32 = 22.0;
const INDENT: f32 = 14.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum NavKind {
    /// IFC file (root, when there is more than one model).
    Model,
    Spatial,
    Group,
    Element,
}

pub(super) struct NavNode {
    /// Stable key to remember whether the node is open.
    key: u64,
    kind: NavKind,
    id: Option<ElemKey>,
    glyph: &'static str,
    label: String,
    tooltip: String,
    parent: Option<u32>,
    children: Vec<u32>,
    /// Geometry indices of the subtree, as a range of `NavTree::order`.
    range: Range<usize>,
    default_open: bool,
    geom: Option<usize>,
}

#[derive(Default)]
pub(super) struct NavTree {
    nodes: Vec<NavNode>,
    roots: Vec<u32>,
    order: Vec<usize>,
    by_id: HashMap<ElemKey, u32>,
}

/// What built the current tree (to know when to rebuild it).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct NavKey {
    mode: TreeMode,
    filtered: bool,
    search_gen: u64,
}

enum NavAction {
    Toggle(u64),
    Select(u32, bool),
    /// The elements inside, instead of the item itself.
    SelectInside(u32),
    Fit(u32),
    Isolate(u32),
    Hide(u32),
    Show(u32),
    Save(u32),
    /// Runs an extension button on what is selected.
    Extension(At),
    /// Expands (`true`) or collapses the whole tree (`None`) or a node's
    /// subtree.
    Fold(Option<u32>, bool),
}

fn key_of(parts: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    parts.hash(&mut h);
    h.finish() | (1 << 63)
}

impl NavTree {
    #[expect(clippy::too_many_arguments)]
    fn add(
        &mut self,
        parent: Option<u32>,
        kind: NavKind,
        id: Option<ElemKey>,
        glyph: &'static str,
        label: String,
        tooltip: String,
        key: u64,
        default_open: bool,
    ) -> u32 {
        let idx = self.nodes.len() as u32;
        let at = self.order.len();
        self.nodes.push(NavNode {
            key,
            kind,
            id,
            glyph,
            label,
            tooltip,
            parent,
            children: Vec::new(),
            range: at..at,
            default_open,
            geom: None,
        });
        match parent {
            Some(p) => self.nodes[p as usize].children.push(idx),
            None => self.roots.push(idx),
        }
        if let Some(id) = id {
            self.by_id.entry(id).or_insert(idx);
        }
        idx
    }

    fn push_geom(&mut self, n: u32, g: Option<usize>) {
        if let Some(g) = g {
            self.order.push(g);
            self.nodes[n as usize].geom = Some(g);
        }
    }

    fn close(&mut self, n: u32) {
        self.nodes[n as usize].range.end = self.order.len();
    }

    /// (Model →) project → site → building → storey → class → elements.
    fn spatial(scene: &Scene) -> Self {
        let mut t = NavTree::default();
        let federated = scene.models.len() > 1;
        for m in &scene.models {
            let root = federated.then(|| t.add_model(m));
            if let Some(r) = &m.tree.root {
                t.add_spatial(m, r, root);
            }
            if !m.tree.unplaced.is_empty() {
                let g = t.add(
                    root,
                    NavKind::Group,
                    None,
                    icon::QUESTION,
                    t!("nav-unplaced").into(),
                    t!("nav-unplaced-tip").into(),
                    key_of((m.id, "unplaced")),
                    false,
                );
                for &id in &m.tree.unplaced {
                    let (class, name) = m
                        .model
                        .entity(id)
                        .map(|e| (e.class().to_string(), e.name().unwrap_or_default()))
                        .unwrap_or_default();
                    let n = t.add(
                        Some(g),
                        NavKind::Element,
                        Some(ElemKey { model: m.id, id }),
                        "",
                        short_name(&name, id),
                        element_tooltip(&name, &class, id),
                        key_of((m.id, id)),
                        false,
                    );
                    t.push_geom(n, m.geometry_index.get(&id).copied());
                    t.close(n);
                }
                t.close(g);
            }
            if let Some(r) = root {
                t.close(r);
            }
        }
        t
    }

    fn add_model(&mut self, m: &ModelEntry) -> u32 {
        self.add(
            None,
            NavKind::Model,
            None,
            icon::FILE,
            if m.reference {
                t!("nav-reference", name = m.name)
            } else {
                m.name.clone()
            },
            t!(
                "nav-model-tip",
                path = m.path.display(),
                schema = m.model.schema().name,
                count = m.range.len(),
                origin = display::point(m.origin.to_array(), 0, "; ")
            ),
            key_of(("model", m.id)),
            true,
        )
    }

    fn add_spatial(&mut self, m: &ModelEntry, node: &SpatialNode, parent: Option<u32>) {
        let n = self.add(
            parent,
            NavKind::Spatial,
            Some(ElemKey {
                model: m.id,
                id: node.id,
            }),
            spatial_glyph(&node.class),
            node.label(),
            format!("{} · #{}", node.class, node.id),
            key_of((m.id, node.id)),
            node.class != "IfcSpace",
        );
        self.push_geom(n, m.geometry_index.get(&node.id).copied());

        // Spatial subdivisions first (except spaces, which become a group).
        for c in node
            .children
            .iter()
            .filter(|c| c.is_spatial && c.class != "IfcSpace")
        {
            self.add_spatial(m, c, Some(n));
        }
        // By name: `IfcWall` and `IfcWallStandardCase` are the same "Walls".
        let mut groups: BTreeMap<String, Vec<&SpatialNode>> = BTreeMap::new();
        for c in node
            .children
            .iter()
            .filter(|c| !c.is_spatial || c.class == "IfcSpace")
        {
            groups.entry(class_label(&c.class)).or_default().push(c);
        }
        for (label, members) in groups {
            let classes: BTreeSet<&str> = members.iter().map(|c| c.class.as_str()).collect();
            let classes: Vec<&str> = classes.into_iter().collect();
            let key = key_of((m.id, node.id, &label));
            let g = self.add(
                Some(n),
                NavKind::Group,
                None,
                class_glyph(classes[0]),
                label,
                classes.join(", "),
                key,
                false,
            );
            for c in members {
                if c.is_spatial {
                    self.add_spatial(m, c, Some(g));
                } else {
                    self.add_element(m, c, g);
                }
            }
            self.close(g);
        }
        self.close(n);
    }

    fn add_element(&mut self, m: &ModelEntry, node: &SpatialNode, parent: u32) {
        let name = node.name.clone().unwrap_or_default();
        let n = self.add(
            Some(parent),
            NavKind::Element,
            Some(ElemKey {
                model: m.id,
                id: node.id,
            }),
            "",
            short_name(&name, node.id),
            element_tooltip(&name, &node.class, node.id),
            key_of((m.id, node.id)),
            false,
        );
        self.push_geom(n, m.geometry_index.get(&node.id).copied());
        for c in &node.children {
            self.add_element(m, c, n);
        }
        self.close(n);
    }

    /// Groups (class, type or system) → elements, from all models.
    fn grouped(
        scene: &Scene,
        mode: TreeMode,
        groups: Vec<(String, Vec<usize>)>,
        open: bool,
    ) -> Self {
        let mut t = NavTree::default();
        let federated = scene.models.len() > 1;
        let groups = match mode {
            TreeMode::ByClass => same_label(groups),
            _ => groups,
        };
        for (name, members) in groups {
            let (glyph, label) = match mode {
                TreeMode::Spatial | TreeMode::ByClass => {
                    let class = name.split(", ").next().unwrap_or(&name);
                    (class_glyph(class), class_label(class))
                }
                TreeMode::ByType => (icon::SHAPES, name.clone()),
                TreeMode::BySystem => (icon::PIPE, name.clone()),
            };
            let g = t.add(
                None,
                NavKind::Group,
                None,
                glyph,
                label,
                name.clone(),
                key_of((mode as u8, &name)),
                open,
            );
            for gi in members {
                let rec = &scene.index.records[gi];
                let Some(key) = scene.key_of(gi) else {
                    continue;
                };
                let mut tooltip = element_tooltip(&rec.name, &rec.class, rec.id);
                if federated && let Some(m) = scene.model(key.model) {
                    tooltip = t!("nav-element-model", tooltip = tooltip, model = m.name);
                }
                let n = t.add(
                    Some(g),
                    NavKind::Element,
                    Some(key),
                    "",
                    short_name(&rec.name, rec.id),
                    tooltip,
                    key_of((key.model, key.id)),
                    false,
                );
                t.push_geom(n, Some(gi));
                t.close(n);
            }
            t.close(g);
        }
        t
    }

    fn is_open(&self, n: u32, toggled: &HashSet<u64>) -> bool {
        let node = &self.nodes[n as usize];
        node.default_open ^ toggled.contains(&node.key)
    }

    /// Visible rows: (node, depth).
    fn visible_rows(&self, toggled: &HashSet<u64>) -> Vec<(u32, u16)> {
        let mut out = Vec::new();
        let mut stack: Vec<(u32, u16)> = self.roots.iter().rev().map(|&r| (r, 0)).collect();
        while let Some((n, d)) = stack.pop() {
            out.push((n, d));
            let node = &self.nodes[n as usize];
            if !node.children.is_empty() && self.is_open(n, toggled) {
                stack.extend(node.children.iter().rev().map(|&c| (c, d + 1)));
            }
        }
        out
    }

    /// Expands or collapses all nodes with children in the subtree of `root`
    /// (or in the whole tree). Collapse all collapses everything; only the
    /// project of a single-model spatial tree stays open, so that not just one
    /// row is left. Groups (Class/Type/System) and federated models collapse
    /// too.
    fn fold(&self, toggled: &mut HashSet<u64>, root: Option<u32>, open: bool) {
        let mut stack: Vec<u32> = match root {
            Some(n) => vec![n],
            None => self.roots.clone(),
        };
        while let Some(n) = stack.pop() {
            let node = &self.nodes[n as usize];
            if node.children.is_empty() {
                continue;
            }
            let keep_root_open =
                root.is_none() && node.parent.is_none() && node.kind == NavKind::Spatial;
            let want = open || keep_root_open;
            if want == node.default_open {
                toggled.remove(&node.key);
            } else {
                toggled.insert(node.key);
            }
            stack.extend(&node.children);
        }
    }

    fn geom(&self, n: u32) -> &[usize] {
        &self.order[self.nodes[n as usize].range.clone()]
    }

    /// Everything below a node, from top to bottom.
    fn below(&self, n: u32) -> impl Iterator<Item = &NavNode> {
        let children = |n: &NavNode| n.children.iter().rev().copied().collect::<Vec<_>>();
        let mut stack = children(&self.nodes[n as usize]);
        std::iter::from_fn(move || {
            let node = &self.nodes[stack.pop()? as usize];
            stack.extend(children(node));
            Some(node)
        })
    }

    /// The elements inside a node, at any depth. Not the node itself nor the
    /// spaces and the site, which are places and not elements.
    fn inside(&self, n: u32) -> Vec<usize> {
        let elements = self.below(n).filter(|c| c.kind == NavKind::Element);
        elements.filter_map(|c| c.geom).collect()
    }

    /// Does it have elements inside to select? Those without geometry are not
    /// selected.
    fn holds(&self, n: u32) -> bool {
        !self.inside(n).is_empty()
    }
}

impl ClarezaApp {
    pub(super) fn model_tab(&mut self, ui: &mut Ui) {
        if self.project.scene.is_empty() {
            empty_state(ui, icon::TREE_STRUCTURE, t!("no-model-open"));
            return;
        }
        self.ensure_search_cache();

        // Search.
        let row_w = ui.available_width();
        ui.allocate_ui_with_layout(
            vec2(row_w, ui.spacing().interact_size.y),
            Layout::right_to_left(Align::Center),
            |ui| {
                if ui
                    .add_enabled(
                        !self.filter.is_empty(),
                        egui::Button::new(icon::X).frame(false),
                    )
                    .on_hover_text(t!("nav-clear-search"))
                    .clicked()
                {
                    self.filter.clear();
                    self.search_dirty = true;
                }
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut self.filter.query)
                        .hint_text(format!(
                            "{}  {}",
                            icon::MAGNIFYING_GLASS,
                            t!("nav-search-hint")
                        ))
                        .clip_text(true)
                        .desired_width(ui.available_width().max(40.0)),
                );
                if resp.changed() {
                    self.search_dirty = true;
                }
            },
        );

        // Grouping and filters.
        ui.horizontal(|ui| {
            ui.label(RichText::new(t!("nav-group-by")).color(theme::text_dim()));
            egui::ComboBox::from_id_salt("nav_mode")
                .width(110.0)
                .selected_text(mode_label(self.tree_mode))
                .show_ui(ui, |ui| {
                    for m in [
                        TreeMode::Spatial,
                        TreeMode::ByClass,
                        TreeMode::ByType,
                        TreeMode::BySystem,
                    ] {
                        ui.selectable_value(&mut self.tree_mode, m, mode_label(m));
                    }
                });
            let active = self.filter.class.is_some()
                || self.filter.type_name.is_some()
                || self.filter.system.is_some();
            let label = if active {
                RichText::new(format!("{} {}", icon::FUNNEL, t!("nav-filters-on")))
                    .color(theme::accent_text())
            } else {
                RichText::new(format!("{} {}", icon::FUNNEL, t!("nav-filters")))
            };
            let resp = ui.button(label);
            let (classes, types, systems) = {
                let idx = &self.project.scene.index;
                (&idx.classes, &idx.types, &idx.systems)
            };
            Popup::menu(&resp)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_min_width(260.0);
                    filter_combo(
                        ui,
                        t!("class"),
                        &mut self.filter.class,
                        classes,
                        &mut self.search_dirty,
                    );
                    filter_combo(
                        ui,
                        t!("type"),
                        &mut self.filter.type_name,
                        types,
                        &mut self.search_dirty,
                    );
                    filter_combo(
                        ui,
                        t!("system"),
                        &mut self.filter.system,
                        systems,
                        &mut self.search_dirty,
                    );
                });
        });

        self.ensure_search_cache();
        let filtered = !self.filter.is_empty();
        if filtered {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t!("nav-results", count = self.search_results.len())).strong(),
                );
                if self.search_results.is_empty() {
                    return;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let res = self.search_results.clone();
                    if icon_button(ui, icon::BOOKMARK_SIMPLE, t!("nav-save-as-set")) {
                        let name = if self.filter.query.trim().is_empty() {
                            self.filter
                                .class
                                .clone()
                                .or_else(|| self.filter.system.clone())
                                .or_else(|| self.filter.type_name.clone())
                                .unwrap_or_default()
                        } else {
                            self.filter.query.clone()
                        };
                        self.save_selection_set(name, &res);
                    }
                    if icon_button(ui, icon::FRAME_CORNERS, t!("nav-fit-results")) {
                        self.fit_indices(&res);
                    }
                    if icon_button(ui, icon::CUBE_FOCUS, t!("nav-isolate-results")) {
                        self.isolate_elements(&res);
                    }
                    if icon_button(ui, icon::CURSOR_CLICK, t!("nav-select-results")) {
                        self.select_many(&res);
                    }
                });
            });
        }
        ui.separator();

        // (Re)builds the tree when the mode, the filter or the model changes.
        let key = NavKey {
            mode: self.tree_mode,
            filtered,
            search_gen: self.search_gen,
        };
        if self.nav.is_none() || self.nav_key != Some(key) {
            let scene = &self.project.scene;
            self.nav = Some(if self.tree_mode == TreeMode::Spatial && !filtered {
                NavTree::spatial(scene)
            } else {
                let mode = if self.tree_mode == TreeMode::Spatial {
                    TreeMode::ByClass
                } else {
                    self.tree_mode
                };
                let groups = scene.index.group_indices(mode, &self.search_results);
                let open = filtered && groups.len() <= 8;
                NavTree::grouped(scene, mode, groups, open)
            });
            self.nav_key = Some(key);
        }
        let nav = self.nav.take().unwrap();

        // Element selected in 3D: expands the path to it and scrolls to the
        // row.
        let mut scroll_to = None;
        if let Some(id) = self.reveal_in_tree.take()
            && let Some(&n) = nav.by_id.get(&id)
        {
            let mut p = nav.nodes[n as usize].parent;
            while let Some(a) = p {
                if !nav.is_open(a, &self.nav_toggled) {
                    let k = nav.nodes[a as usize].key;
                    if !self.nav_toggled.remove(&k) {
                        self.nav_toggled.insert(k);
                    }
                }
                p = nav.nodes[a as usize].parent;
            }
            scroll_to = Some(n);
        }
        let rows = nav.visible_rows(&self.nav_toggled);

        let mut area = egui::ScrollArea::vertical()
            .id_salt("nav_rows")
            .auto_shrink([false, false]);
        if let Some(n) = scroll_to
            && let Some(r) = rows.iter().position(|&(x, _)| x == n)
        {
            let row_full = ROW_H + ui.spacing().item_spacing.y;
            let offset = r as f32 * row_full - ui.available_height() / 2.0;
            area = area.vertical_scroll_offset(offset.max(0.0));
        }

        let additive = ui.input(|i| i.modifiers.ctrl || i.modifiers.command);
        let mut actions = Vec::new();
        let extensions = self.extension_menu();
        {
            let ctx = RowCtx {
                extensions: &extensions,
                free: !self.script.is_running(),
                nav: &nav,
                view: &self.project.view,
                scene: &self.project.scene,
                toggled: &self.nav_toggled,
            };
            area.show_rows(ui, ROW_H, rows.len(), |ui, range| {
                for &(n, depth) in &rows[range] {
                    row_ui(ui, &ctx, n, depth, additive, &mut actions);
                }
            });
        }

        for a in actions {
            match a {
                NavAction::Toggle(k) => {
                    if !self.nav_toggled.remove(&k) {
                        self.nav_toggled.insert(k);
                    }
                }
                NavAction::Select(n, add) => {
                    let node = &nav.nodes[n as usize];
                    match (node.kind, node.id) {
                        (NavKind::Element, Some(_))
                            if node.children.is_empty() && node.geom.is_some() =>
                        {
                            self.select_geometry(node.geom, add);
                            self.reveal_in_tree = None;
                        }
                        (NavKind::Group | NavKind::Model, _) | (_, None) => {
                            self.select_group(nav.geom(n), add);
                        }
                        (_, Some(id)) => self.select_node(id, add),
                    }
                }
                NavAction::SelectInside(n) => self.select_many(&nav.inside(n)),
                NavAction::Fit(n) => self.fit_indices(nav.geom(n)),
                NavAction::Isolate(n) => self.isolate_elements(nav.geom(n)),
                NavAction::Hide(n) => self.hide_elements(nav.geom(n)),
                NavAction::Show(n) => self.run(Change::Show {
                    target: nav.geom(n).into(),
                    reveal: false,
                }),
                NavAction::Fold(root, open) => {
                    nav.fold(&mut self.nav_toggled, root, open);
                }
                NavAction::Save(n) => {
                    let name = nav.nodes[n as usize].label.clone();
                    self.save_selection_set(name, nav.geom(n));
                }
                NavAction::Extension(at) => self.press_button(at),
            }
        }
        self.nav = Some(nav);
    }

    pub(super) fn selection_sets_tab(&mut self, ui: &mut Ui) {
        if self.project.scene.is_empty() {
            empty_state(ui, icon::BOOKMARKS_SIMPLE, t!("nav-sets-need-model"));
            return;
        }
        let row_w = ui.available_width();
        ui.allocate_ui_with_layout(
            vec2(row_w, ui.spacing().interact_size.y),
            Layout::right_to_left(Align::Center),
            |ui| {
                let can_save = !self.project.view.selected.is_empty();
                if ui
                    .add_enabled(
                        can_save,
                        egui::Button::new(format!("{} {}", icon::PLUS, t!("save"))),
                    )
                    .on_hover_text(t!("nav-save-set-tip"))
                    .clicked()
                {
                    let sel: Vec<usize> = self.project.view.selected.iter().copied().collect();
                    let name = self.new_set_name.clone();
                    self.save_selection_set(name, &sel);
                }
                ui.add(
                    egui::TextEdit::singleline(&mut self.new_set_name)
                        .hint_text(t!("nav-set-name-hint"))
                        .clip_text(true)
                        .desired_width(ui.available_width().max(40.0)),
                );
            },
        );
        ui.label(
            RichText::new(t!("nav-sets-note"))
                .small()
                .color(theme::text_dim()),
        );
        ui.separator();
        if self.project.sets.is_empty() {
            empty_state(ui, icon::BOOKMARKS_SIMPLE, t!("nav-no-sets"));
            return;
        }

        let mut action = None;
        let has_sel = !self.project.view.selected.is_empty();
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                for (idx, set) in self.project.sets.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let r = ui.selectable_label(
                            false,
                            format!("{}  {}", icon::BOOKMARK_SIMPLE, set.name),
                        );
                        if r.clicked() {
                            action = Some((idx, SetAction::Select));
                        }
                        r.context_menu(|ui| {
                            let update =
                                format!("{}  {}", icon::ARROWS_CLOCKWISE, t!("nav-set-update"));
                            if ui.add_enabled(has_sel, egui::Button::new(update)).clicked() {
                                action = Some((idx, SetAction::Update));
                            }
                            if ui
                                .button(format!("{}  {}", icon::TRASH, t!("delete")))
                                .clicked()
                            {
                                action = Some((idx, SetAction::Delete));
                            }
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon_button(ui, icon::EYE_SLASH, t!("hide")) {
                                action = Some((idx, SetAction::Hide));
                            }
                            if icon_button(ui, icon::CUBE_FOCUS, t!("isolate")) {
                                action = Some((idx, SetAction::Isolate));
                            }
                            if icon_button(ui, icon::FRAME_CORNERS, t!("fit")) {
                                action = Some((idx, SetAction::Fit));
                            }
                            ui.label(
                                RichText::new(set.elements.len().to_string())
                                    .color(theme::text_dim()),
                            );
                        });
                    });
                }
            });

        if let Some((idx, kind)) = action {
            let indices = self
                .project
                .scene
                .globals_of(&self.project.sets[idx].elements);
            match kind {
                SetAction::Select => self.select_many(&indices),
                SetAction::Isolate => self.isolate_elements(&indices),
                SetAction::Hide => self.hide_elements(&indices),
                SetAction::Fit => self.fit_indices(&indices),
                SetAction::Update => {
                    let mut keys: Vec<ElemKey> = self
                        .project
                        .view
                        .selected
                        .iter()
                        .filter_map(|&i| self.project.scene.key_of(i))
                        .collect();
                    keys.sort_unstable();
                    keys.dedup();
                    let before = self.project.sets.clone();
                    let set = &mut self.project.sets[idx];
                    set.elements = keys;
                    let label = t!("nav-step-set-update", name = quoted(&set.name));
                    self.project
                        .steps
                        .record(label, vec![undo::Change::Sets(before)]);
                }
                SetAction::Delete => {
                    let before = self.project.sets.clone();
                    let set = self.project.sets.remove(idx);
                    let label = t!("nav-step-set-delete", name = quoted(&set.name));
                    self.project
                        .steps
                        .record(label, vec![undo::Change::Sets(before)]);
                }
            }
        }
    }
}

/// What was asked of a selection set in the list.
#[derive(Clone, Copy)]
enum SetAction {
    Select,
    Isolate,
    Hide,
    Fit,
    Update,
    Delete,
}

struct RowCtx<'a> {
    extensions: &'a [MenuItem],
    /// No script is running.
    free: bool,
    nav: &'a NavTree,
    view: &'a ViewState,
    scene: &'a Scene,
    toggled: &'a HashSet<u64>,
}

fn row_ui(
    ui: &mut Ui,
    c: &RowCtx<'_>,
    n: u32,
    depth: u16,
    additive: bool,
    actions: &mut Vec<NavAction>,
) {
    let node = &c.nav.nodes[n as usize];
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let geom = c.nav.geom(n);
    let selected = match node.kind {
        NavKind::Element => {
            c.view.primary == node.id || node.geom.is_some_and(|g| c.view.selected.contains(&g))
        }
        NavKind::Spatial => c.view.primary == node.id,
        NavKind::Group | NavKind::Model => false,
    };

    // Eye: visibility state of the subtree.
    let eye_rect =
        egui::Rect::from_min_size(pos2(rect.right() - 22.0, rect.top()), vec2(22.0, ROW_H));
    let visible = geom
        .iter()
        .filter(|&&i| c.view.is_visible(i, &c.scene.geometry))
        .count();
    let shown = geom.iter().any(|&i| !c.view.is_bare(i));
    let eye = shown.then(|| ui.interact(eye_rect, resp.id.with("eye"), Sense::click()));

    let caret_x = rect.left() + 4.0 + depth as f32 * INDENT;
    let caret_rect = egui::Rect::from_min_size(pos2(caret_x, rect.top()), vec2(INDENT, ROW_H));
    let caret = (!node.children.is_empty())
        .then(|| ui.interact(caret_rect, resp.id.with("caret"), Sense::click()));

    let p = ui.painter();
    let bg = if selected {
        theme::accent_bg()
    } else if resp.hovered() {
        Color32::from_white_alpha(8)
    } else {
        Color32::TRANSPARENT
    };
    p.rect_filled(rect, CornerRadius::same(3), bg);
    if selected {
        p.vline(
            rect.left() + 1.0,
            rect.y_range().shrink(3.0),
            egui::Stroke::new(2.0, theme::accent()),
        );
    }

    if let Some(cr) = &caret {
        let open = c.nav.is_open(n, c.toggled);
        let color = if cr.hovered() {
            theme::strong()
        } else {
            theme::text_dim()
        };
        p.text(
            caret_rect.center(),
            Align2::CENTER_CENTER,
            if open {
                icon::CARET_DOWN
            } else {
                icon::CARET_RIGHT
            },
            FontId::proportional(11.0),
            color,
        );
    }

    let hidden = !geom.is_empty() && visible == 0;
    let text_color = if hidden {
        theme::text_disabled()
    } else if node.kind == NavKind::Element {
        theme::text()
    } else {
        theme::strong()
    };
    let mut x = caret_x + INDENT + 2.0;
    if !node.glyph.is_empty() {
        p.text(
            pos2(x + 7.0, rect.center().y),
            Align2::CENTER_CENTER,
            node.glyph,
            FontId::proportional(14.0),
            if hidden {
                theme::text_disabled()
            } else {
                theme::text_dim()
            },
        );
        x += 20.0;
    }

    // Count (groups and spatial nodes).
    let mut right = eye_rect.left() - 2.0;
    if node.kind != NavKind::Element && !geom.is_empty() {
        let g = p.layout_no_wrap(
            geom.len().to_string(),
            FontId::proportional(11.0),
            theme::text_dim(),
        );
        right -= g.size().x;
        p.galley(
            pos2(right, rect.center().y - g.size().y / 2.0),
            g,
            theme::text_dim(),
        );
        right -= 6.0;
    }

    let mut job =
        LayoutJob::simple_singleline(node.label.clone(), FontId::proportional(13.0), text_color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((right - x).max(10.0));
    let g = ui.fonts_mut(|f| f.layout_job(job));
    p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, text_color);

    if let Some(er) = &eye {
        let (glyph, color) = if visible == 0 {
            (icon::EYE_SLASH, theme::text_disabled())
        } else if visible < geom.len() {
            (icon::EYE, theme::text_dim())
        } else {
            (icon::EYE, theme::text())
        };
        let show = er.hovered() || resp.hovered() || visible < geom.len();
        if show {
            p.text(
                eye_rect.center(),
                Align2::CENTER_CENTER,
                glyph,
                FontId::proportional(14.0),
                if er.hovered() { theme::strong() } else { color },
            );
        }
        if er.clicked() {
            actions.push(if visible > 0 {
                NavAction::Hide(n)
            } else {
                NavAction::Show(n)
            });
        }
        if er.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
    }

    if caret.as_ref().is_some_and(|r| r.clicked()) {
        actions.push(NavAction::Toggle(node.key));
    } else if resp.double_clicked() {
        actions.push(NavAction::Fit(n));
    } else if resp.clicked() {
        actions.push(NavAction::Select(n, additive));
    }
    let _ = resp.context_menu(|ui| {
        let any_geom = !geom.is_empty();
        // Groups and models are nothing by themselves: selecting one already
        // selects what is inside.
        let holds = matches!(node.kind, NavKind::Spatial | NavKind::Element) && c.nav.holds(n);
        for (glyph, label, act, enabled) in [
            (
                icon::CURSOR_CLICK,
                t!("select"),
                NavAction::Select(n, false),
                true,
            ),
            (
                icon::SELECTION_ALL,
                t!("nav-select-inside"),
                NavAction::SelectInside(n),
                holds,
            ),
            (icon::FRAME_CORNERS, t!("fit"), NavAction::Fit(n), any_geom),
            (
                icon::CUBE_FOCUS,
                t!("isolate"),
                NavAction::Isolate(n),
                any_geom,
            ),
            (icon::EYE_SLASH, t!("hide"), NavAction::Hide(n), any_geom),
            (icon::EYE, t!("nav-show"), NavAction::Show(n), any_geom),
            (
                icon::BOOKMARK_SIMPLE,
                t!("nav-save-as-set"),
                NavAction::Save(n),
                any_geom,
            ),
        ] {
            if ui
                .add_enabled(enabled, egui::Button::new(format!("{glyph}  {label}")))
                .clicked()
            {
                actions.push(act);
            }
        }
        ui.separator();
        if !node.children.is_empty() {
            if ui
                .button(format!("{}  {}", icon::CARET_DOWN, t!("nav-expand-below")))
                .clicked()
            {
                actions.push(NavAction::Fold(Some(n), true));
            }
            if ui
                .button(format!(
                    "{}  {}",
                    icon::CARET_RIGHT,
                    t!("nav-collapse-below")
                ))
                .clicked()
            {
                actions.push(NavAction::Fold(Some(n), false));
            }
        }
        if ui
            .button(format!("{}  {}", icon::CARET_DOUBLE_DOWN, t!("expand-all")))
            .clicked()
        {
            actions.push(NavAction::Fold(None, true));
        }
        if ui
            .button(format!("{}  {}", icon::CARET_DOUBLE_UP, t!("collapse-all")))
            .clicked()
        {
            actions.push(NavAction::Fold(None, false));
        }
        if let Some(at) = menu_items(ui, c.extensions, c.free) {
            // Outside the selection, the menu applies to this item.
            let all = |v: &[usize]| v.iter().all(|i| c.view.selected.contains(i));
            if holds {
                if !all(&c.nav.inside(n)) {
                    actions.push(NavAction::SelectInside(n));
                }
            } else if !any_geom || !all(geom) {
                actions.push(NavAction::Select(n, false));
            }
            actions.push(NavAction::Extension(at));
        }
    });
    resp.on_hover_text(&node.tooltip);
}

/// What a search found, one per line, inside a menu. The height is fixed: while
/// typing, the list doesn't shrink or move.
pub(super) fn found_list(ui: &mut Ui, n: usize, rows: impl FnOnce(&mut Ui, Range<usize>)) {
    const HEIGHT: f32 = 280.0;
    let row = ui.spacing().interact_size.y;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .max_height(HEIGHT)
        .min_scrolled_height(HEIGHT)
        .show_rows(ui, row, n, |ui, range| {
            ui.set_width(ui.available_width());
            rows(ui, range);
        });
}

pub(super) fn icon_button(ui: &mut Ui, glyph: &str, tip: &str) -> bool {
    ui.add(egui::Button::new(glyph).frame(false))
        .on_hover_text(tip)
        .clicked()
}

pub(super) fn empty_state(ui: &mut Ui, glyph: &str, text: &str) {
    ui.add_space(24.0);
    ui.vertical_centered(|ui| {
        ui.label(
            RichText::new(glyph)
                .size(28.0)
                .color(theme::text_disabled()),
        );
        ui.label(RichText::new(text).color(theme::text_dim()));
    });
}

fn filter_combo(
    ui: &mut Ui,
    label: &str,
    selected: &mut Option<String>,
    options: &[String],
    dirty: &mut bool,
) {
    ui.horizontal(|ui| {
        ui.add_sized(
            Vec2::new(56.0, 20.0),
            egui::Label::new(RichText::new(label).color(theme::text_dim())),
        );
        egui::ComboBox::from_id_salt(("filter", label))
            .selected_text(selected.as_deref().unwrap_or(t!("nav-filter-all")))
            .width(190.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(selected.is_none(), t!("nav-filter-all"))
                    .clicked()
                {
                    *selected = None;
                    *dirty = true;
                }
                for opt in options {
                    let is_sel = selected.as_deref() == Some(opt.as_str());
                    if ui.selectable_label(is_sel, opt).clicked() {
                        *selected = Some(opt.clone());
                        *dirty = true;
                    }
                }
            });
    });
}

fn mode_label(m: TreeMode) -> &'static str {
    match m {
        TreeMode::Spatial => t!("nav-spatial"),
        TreeMode::ByClass => t!("class"),
        TreeMode::ByType => t!("type"),
        TreeMode::BySystem => t!("system"),
    }
}

/// Short name for elements exported by Revit ("Family:Type:Id" → "Type · Id");
/// the full name is in the tooltip.
fn short_name(name: &str, id: EntityId) -> String {
    if name.trim().is_empty() {
        return format!("#{id}");
    }
    let parts: Vec<&str> = name.split(':').collect();
    match parts.len() {
        0 | 1 => name.to_string(),
        2 => parts[1].trim().to_string(),
        k => {
            let last = parts[k - 1].trim();
            if !last.is_empty() && last.chars().all(|c| c.is_ascii_digit()) {
                format!("{} · {last}", parts[k - 2].trim())
            } else {
                parts[1..].join(":")
            }
        }
    }
}

fn element_tooltip(name: &str, class: &str, id: EntityId) -> String {
    if name.is_empty() {
        format!("{class} · #{id}")
    } else {
        format!("{name}\n{class} · #{id}")
    }
}

/// Merges the classes that have the same Portuguese name.
fn same_label(groups: Vec<(String, Vec<usize>)>) -> Vec<(String, Vec<usize>)> {
    let mut out: Vec<(String, Vec<usize>)> = Vec::with_capacity(groups.len());
    let mut at: HashMap<String, usize> = HashMap::new();
    for (class, members) in groups {
        let i = *at.entry(class_label(&class)).or_insert(out.len());
        match out.get_mut(i) {
            Some((name, all)) => {
                *name += &format!(", {class}");
                all.extend(members);
            }
            None => out.push((class, members)),
        }
    }
    out
}

fn spatial_glyph(class: &str) -> &'static str {
    match class {
        "IfcProject" => icon::FOLDER_SIMPLE,
        "IfcSite" => icon::MAP_PIN,
        "IfcBuilding" => icon::BUILDINGS,
        "IfcBuildingStorey" => icon::STACK,
        "IfcSpace" => icon::SQUARE,
        _ => icon::MAP_TRIFOLD,
    }
}

fn class_glyph(class: &str) -> &'static str {
    match class {
        "IfcWall" | "IfcWallStandardCase" | "IfcCurtainWall" => icon::WALL,
        "IfcDoor" => icon::DOOR,
        "IfcWindow" => icon::FRAME_CORNERS,
        "IfcColumn" | "IfcBeam" | "IfcMember" | "IfcFooting" | "IfcPile" => icon::COLUMNS,
        "IfcSlab" | "IfcRoof" | "IfcPlate" | "IfcCovering" => icon::SQUARE_HALF,
        "IfcStair" | "IfcStairFlight" | "IfcRamp" => icon::STEPS,
        "IfcRailing" => icon::LADDER,
        "IfcSpace" => icon::GRID_NINE,
        "IfcFurnishingElement" | "IfcFurniture" => icon::ARMCHAIR,
        "IfcGeographicElement" => icon::TREE_EVERGREEN,
        "IfcLightFixture" => icon::LIGHTBULB,
        c if c.starts_with("IfcPipe")
            || c.starts_with("IfcDuct")
            || c.starts_with("IfcCable")
            || c.starts_with("IfcFlow")
            || c == "IfcValve"
            || c == "IfcSanitaryTerminal" =>
        {
            icon::PIPE
        }
        _ => icon::CUBE,
    }
}

#[cfg(test)]
#[path = "navigator_tests.rs"]
mod tests;
