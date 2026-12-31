//! The list of tools: name, title, what each one does and its arguments.

use super::*;

pub(super) struct Tool {
    pub(super) name: &'static str,
    pub(super) title: &'static str,
    pub(super) about: &'static str,
    /// The tests compare it with the level of the actions it performs.
    pub(super) level: Level,
    pub(super) properties: Value,
    pub(super) required: &'static [&'static str],
}

/// All of them, in the order in which they are shown.
pub(super) fn catalog() -> Vec<Tool> {
    [
        questions(),
        viewing(),
        reviewing(),
        organizing(),
        models_and_files(),
        changing(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Only for scripts and extensions: raw data, for calculations and drawings. An
/// AI would pay for each number, and one that needs them can run a script.
pub(super) fn of_scripts() -> Vec<Tool> {
    let chosen = |more: Value| {
        let mut all = json!({
            "elements": {
                "type": "array", "items": { "type": "string" },
                "description": t!("data-arg-elements"),
            },
            "class": { "type": "string", "description": t!("data-arg-class") },
            "model": { "type": "string", "description": t!("data-arg-model") },
            "offset": {
                "type": "integer", "minimum": 0, "description": t!("data-arg-offset"),
            },
            "limit": {
                "type": "integer", "minimum": 1, "description": t!("data-arg-limit"),
            },
        });
        if let (Some(all), Value::Object(more)) = (all.as_object_mut(), more) {
            all.extend(more);
        }
        all
    };
    vec![
        read(
            "model_setup",
            t!("data-setup"),
            t!("data-setup-about"),
            json!({ "model": { "type": "string", "description": t!("data-arg-model") } }),
        ),
        read(
            "entities",
            t!("data-entities"),
            t!("data-entities-about"),
            chosen(json!({
                "used_by": { "type": "boolean", "description": t!("data-arg-used-by") },
            })),
        ),
        read(
            "geometry",
            t!("data-geometry"),
            t!("data-geometry-about"),
            chosen(json!({})),
        ),
        read(
            "axes",
            t!("data-axes"),
            t!("data-axes-about"),
            chosen(json!({})),
        ),
        read(
            "connections",
            t!("data-connections"),
            t!("data-connections-about"),
            chosen(json!({})),
        ),
    ]
}

/// What there is to know: nothing changes.
fn questions() -> Vec<Tool> {
    vec![
        read("state", t!("mcp-state"), t!("mcp-state-about"), json!({})),
        read(
            "structure",
            t!("mcp-structure"),
            t!("mcp-structure-about"),
            paged(json!({
                "model": { "type": "string" },
                "inside": {
                    "type": "string",
                    "description": t!("mcp-structure-inside"),
                },
                "spaces": { "type": "boolean", "description": t!("mcp-structure-spaces") },
            })),
        ),
        read(
            "fields",
            t!("mcp-fields"),
            t!("mcp-fields-about"),
            paged(json!({
                "text": {
                    "type": "string",
                    "description": t!("mcp-fields-text"),
                },
            })),
        ),
        read(
            "values",
            t!("mcp-values"),
            t!("mcp-values-about"),
            paged(field(short_search())),
        ),
        read(
            "find",
            t!("mcp-find"),
            t!("mcp-find-about"),
            paged(chosen(
                with(search(), "selected", json!({ "type": "boolean" })),
                t!("mcp-find-show"),
            )),
        ),
        Tool {
            required: &["elements"],
            ..read(
                "elements",
                t!("mcp-elements"),
                t!("mcp-elements-about"),
                paged(chosen(
                    json!({
                        "elements": {
                            "type": "array", "items": { "type": "string" }, "maxItems": MAX_REFS,
                            "description": t!("mcp-elements-refs"),
                        },
                        "model": { "type": "string", "description": t!("mcp-elements-model") },
                        "from_property": { "type": "integer", "minimum": 0 },
                    }),
                    t!("mcp-elements-show"),
                )),
            )
        },
        read(
            "check_results",
            t!("mcp-check-results"),
            t!("mcp-check-results-about"),
            paged(json!({ "section": { "type": "string", "enum": Section::ALL } })),
        ),
        Tool {
            required: &["section"],
            ..read(
                "problems",
                t!("mcp-problems"),
                t!("mcp-problems-about"),
                paged(json!({
                    "section": { "type": "string", "enum": Section::ALL },
                    "check": {
                        "type": "string",
                        "description": t!("mcp-problems-check"),
                    },
                    "only_new": {
                        "type": "boolean",
                        "description": t!("mcp-problems-new"),
                    },
                    "item": {
                        "type": "integer", "minimum": 0,
                        "description": t!("mcp-problems-item"),
                    },
                })),
            )
        },
        read(
            "integrity_fixes",
            t!("mcp-fixes"),
            t!("mcp-fixes-about"),
            paged(json!({
                "model": { "type": "string", "description": t!("mcp-fix-model") },
            })),
        ),
        read(
            "cleaning",
            t!("mcp-cleaning"),
            t!("mcp-cleaning-about"),
            json!({
                "model": { "type": "string", "description": t!("mcp-cleaning-model") },
                "keep": {
                    "type": "array", "items": { "type": "string", "enum": clean::ITEMS },
                    "description": t!("mcp-cleaning-keep"),
                },
                "empty_storeys": {
                    "type": "boolean", "description": t!("mcp-cleaning-storeys"),
                },
                "sets": {
                    "type": "array", "items": { "type": "string" },
                    "description": t!("mcp-cleaning-sets"),
                },
                "only_ids": { "type": "boolean", "description": t!("mcp-cleaning-ids") },
                "ids_all_elements": {
                    "type": "boolean", "description": t!("mcp-cleaning-ids-all"),
                },
                "ids_quantities": {
                    "type": "boolean", "description": t!("mcp-cleaning-ids-quantities"),
                },
            }),
        ),
        read(
            "clashes",
            t!("mcp-clashes"),
            t!("mcp-clashes-about"),
            paged(json!({
                "test": { "type": "string", "description": t!("mcp-clashes-test") },
                "status": {
                    "type": "string",
                    "enum": CLASH_STATUS,
                },
                "storey": { "type": "string", "description": t!("mcp-clashes-storey") },
            })),
        ),
        read(
            "clash_tests",
            t!("mcp-clash-tests"),
            t!("mcp-clash-tests-about"),
            paged(json!({})),
        ),
        read(
            "rules",
            t!("mcp-rules"),
            t!("mcp-rules-about"),
            paged(json!({ "group": text(), "rule": text() })),
        ),
        read(
            "revision_changes",
            t!("mcp-changes"),
            t!("mcp-changes-about"),
            paged(json!({
                "kind": { "type": "string", "description": t!("mcp-changes-kind") },
                "change": {
                    "type": "integer", "minimum": 0,
                    "description": t!("mcp-changes-change"),
                },
            })),
        ),
        read(
            "issues",
            t!("mcp-issues"),
            t!("mcp-issues-about"),
            paged(json!({
                "guid": { "type": "string" },
                "view": {
                    "type": "integer", "minimum": 0,
                    "description": t!("mcp-issues-view"),
                },
            })),
        ),
        read(
            "saved_views",
            t!("mcp-views"),
            t!("mcp-views-about"),
            paged(json!({})),
        ),
        read(
            "screenshot",
            t!("mcp-shot"),
            t!("mcp-shot-about"),
            json!({
                "width": {
                    "type": "integer",
                    "minimum": SHOT_WIDTHS.start(), "maximum": SHOT_WIDTHS.end(),
                    "description": t!("mcp-shot-width"),
                },
            }),
        ),
    ]
}

/// What changes only what is on the screen.
fn viewing() -> Vec<Tool> {
    vec![
        view(
            "view_elements",
            t!("mcp-view"),
            t!("mcp-view-about"),
            &["do"],
            target(json!({
                "do": { "type": "string", "enum": DO },
                "add": {
                    "type": "boolean", "description": t!("mcp-view-add"),
                },
                "frame": {
                    "type": "boolean",
                    "description": t!("mcp-view-frame"),
                },
            })),
        ),
        view(
            "display",
            t!("mcp-display"),
            t!("mcp-display-about"),
            &[],
            json!({
                "camera": { "type": "string", "enum": names(&VIEWS) },
                "orthographic": flag(),
                "xray": flag(),
                "spaces": flag(),
            }),
        ),
        view(
            "section",
            t!("mcp-section"),
            t!("mcp-section-about"),
            &[],
            target(json!({
                "off": { "type": "boolean" },
                "min": point(t!("mcp-section-min")),
                "max": point(t!("mcp-section-max")),
            })),
        ),
        view(
            "color",
            t!("mcp-color"),
            t!("mcp-color-about"),
            &[],
            paged(json!({
                "by": { "type": "string", "enum": names(&COLORS) },
                "property": { "type": "string", "description": t!("mcp-color-property") },
                "set": { "type": "string", "description": t!("mcp-color-set") },
            })),
        ),
        view(
            "measure",
            t!("mcp-measure"),
            t!("mcp-measure-about"),
            &[],
            target(json!({})),
        ),
        view(
            "go_to",
            t!("mcp-go"),
            t!("mcp-go-about"),
            &[],
            json!({
                "clash": { "type": "integer", "description": t!("mcp-go-clash") },
                "change": { "type": "integer", "description": t!("mcp-go-change") },
                "saved_view": { "type": "string", "description": t!("mcp-go-saved") },
                "issue": { "type": "string", "description": t!("mcp-go-issue") },
                "issue_view": {
                    "type": "integer", "minimum": 0,
                    "description": t!("mcp-go-issue-view"),
                },
                "history": {
                    "type": "string", "enum": ["previous", "next"],
                    "description": t!("mcp-go-history"),
                },
            }),
        ),
    ]
}

/// Checks, issues, clashes and the comparison.
fn reviewing() -> Vec<Tool> {
    vec![
        project(
            "run_checks",
            t!("mcp-run-checks"),
            t!("mcp-run-checks-about"),
            &[],
            json!({}),
        ),
        project(
            "create_issue",
            t!("mcp-new-issue"),
            t!("mcp-new-issue-about"),
            &[],
            target(issue_fields(json!({
                "clashes": {
                    "type": "array", "items": { "type": "integer" }, "maxItems": MAX_CLASHES,
                    "description": t!("mcp-new-issue-clashes"),
                },
                "each": {
                    "type": "boolean",
                    "description": t!("mcp-new-issue-each"),
                },
                "screen_view": flag(),
            }))),
        ),
        project(
            "update_issue",
            t!("mcp-edit-issue"),
            t!("mcp-edit-issue-about"),
            &["guid"],
            issue_fields(json!({
                "guid": text(), "comment": text(), "screen_view": flag(), "delete": flag(),
            })),
        ),
        project(
            "mark_clashes",
            t!("mcp-mark"),
            t!("mcp-mark-about"),
            &[],
            json!({
                "clashes": {
                    "type": "array", "items": { "type": "integer" }, "maxItems": MAX_CLASHES,
                },
                "test": text(),
                "with_status": { "type": "string", "enum": CLASH_STATUS },
                "storey": text(),
                "status": {
                    "type": "string", "enum": CLASH_STATUS[1..],
                    "description": t!("mcp-mark-status"),
                },
                "note": { "type": "string", "description": t!("mcp-mark-note") },
            }),
        ),
        project(
            "set_clash_test",
            t!("mcp-test"),
            t!("mcp-test-about"),
            &[],
            json!({
                "id": { "type": "string", "description": t!("mcp-test-id") },
                "name": text(),
                "enabled": flag(),
                "kind": {
                    "type": "string", "enum": [TestKind::Hard, TestKind::Soft, TestKind::Duplicate],
                    "description": t!("mcp-test-kind"),
                },
                "tolerance_mm": number(),
                "vertical_mm": {
                    "type": "number", "minimum": 0,
                    "description": t!("mcp-test-vertical"),
                },
                "a": filter(t!("mcp-test-a")),
                "b": filter(t!("mcp-test-b")),
                "ignore": {
                    "type": "array", "items": { "type": "string", "enum": names(&SHARED) },
                    "description": t!("mcp-test-ignore"),
                },
                "delete": flag(),
            }),
        ),
        project(
            "set_clash_matrix",
            t!("mcp-matrix"),
            t!("mcp-matrix-about"),
            &["do"],
            json!({
                "do": { "type": "string", "enum": ["suggest", "clear_results"] },
                "test": { "type": "string", "description": t!("mcp-matrix-test") },
            }),
        ),
        project(
            "compare_models",
            t!("mcp-compare"),
            t!("mcp-compare-about"),
            &["do"],
            json!({
                "do": { "type": "string", "enum": ["start", "swap", "end"] },
                "old": { "type": "string", "description": t!("mcp-compare-old") },
                "new": { "type": "string", "description": t!("mcp-compare-new") },
            }),
        ),
        project(
            "set_comparison",
            t!("mcp-comparison"),
            t!("mcp-comparison-about"),
            &[],
            json!({
                "tolerance_mm": {
                    "type": "number",
                    "minimum": TOLERANCE_MM.start(), "maximum": TOLERANCE_MM.end(),
                    "description": t!("compare-tolerance-tip"),
                },
                "ignore": information(t!("mcp-comparison-ignore")),
                "restore": information(t!("mcp-comparison-restore")),
            }),
        ),
    ]
}

/// Rules and what is saved in the project.
fn organizing() -> Vec<Tool> {
    vec![
        project(
            "set_rule",
            t!("mcp-rule"),
            t!("mcp-rule-about"),
            &["group"],
            json!({
                "group": { "type": "string", "description": t!("mcp-rule-group") },
                "rule": { "type": "string", "description": t!("mcp-rule-rule") },
                "name": text(),
                "severity": { "type": "string", "enum": [Severity::Error, Severity::Warning] },
                "where": filter(t!("mcp-rule-where")),
                "require": filter(t!("mcp-rule-require")),
                "files": {
                    "type": "string",
                    "description": t!("mcp-rule-files"),
                },
                "space": filter(
                    t!("mcp-rule-space"),
                ),
                "delete": flag(),
            }),
        ),
        project(
            "set_rule_group",
            t!("mcp-group"),
            t!("mcp-group-about"),
            &["group"],
            json!({ "group": text(), "name": text(), "enabled": flag(), "delete": flag() }),
        ),
        project(
            "save_view",
            t!("mcp-save-view"),
            t!("mcp-save-view-about"),
            &[],
            json!({ "id": text(), "name": text(), "replace": flag(), "delete": flag() }),
        ),
        project(
            "save_set",
            t!("mcp-save-set"),
            t!("mcp-save-set-about"),
            &["name"],
            target(json!({ "name": text(), "new_name": text(), "delete": flag() })),
        ),
    ]
}

/// The open models and files.
fn models_and_files() -> Vec<Tool> {
    vec![
        project(
            "arrange_models",
            t!("mcp-arrange"),
            t!("mcp-arrange-about"),
            &[],
            json!({
                "align_by": {
                    "type": "string", "enum": names(&ALIGN),
                    "description": t!("mcp-arrange-align"),
                },
                "disciplines": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "model": text(),
                            "discipline": {
                                "type": "string", "enum": Discipline::ALL.map(Discipline::key),
                            },
                        },
                        "required": ["model", "discipline"],
                        "additionalProperties": false,
                    },
                },
                "adjust": {
                    "type": "array", "description": t!("mcp-arrange-adjust"),
                    "items": {
                        "type": "object",
                        "properties": {
                            "model": text(),
                            "east": signed(),
                            "north": signed(),
                            "height": signed(),
                            "rotation": signed(),
                            "axes_of": text(),
                            "points": {
                                "type": "array", "maxItems": 2,
                                "items": {
                                    "type": "object",
                                    "properties": { "from": xyz(), "to": xyz() },
                                    "required": ["from", "to"],
                                    "additionalProperties": false,
                                },
                            },
                        },
                        "required": ["model"],
                        "additionalProperties": false,
                    },
                },
            }),
        ),
        project(
            "close_files",
            t!("mcp-close"),
            t!("mcp-close-about"),
            &[],
            json!({
                "models": { "type": "array", "items": { "type": "string" } },
                "ids": {
                    "type": "array", "items": { "type": "string" },
                    "description": t!("mcp-close-ids"),
                },
            }),
        ),
        project(
            "reload_models",
            t!("mcp-reload"),
            t!("mcp-reload-about"),
            &[],
            json!({
                "models": {
                    "type": "array", "items": { "type": "string" },
                    "description": t!("mcp-reload-models"),
                },
            }),
        ),
        project("undo", t!("mcp-undo"), t!("mcp-undo-about"), &[], json!({})),
        files(
            "list_files",
            t!("mcp-list"),
            t!("mcp-list-about"),
            &["folder"],
            paged(json!({ "folder": { "type": "string", "description": t!("mcp-full-path") } })),
        ),
        files(
            "open_files",
            t!("mcp-open"),
            t!("mcp-open-about"),
            &["paths"],
            json!({
                "paths": {
                    "type": "array", "items": { "type": "string" },
                    "description": t!("mcp-full-paths"),
                },
                "replace": {
                    "type": "boolean", "description": t!("mcp-open-replace"),
                },
                "previous_revision_of": {
                    "type": "string",
                    "description": t!("mcp-open-previous"),
                },
            }),
        ),
        files(
            "save_session",
            t!("mcp-save-session"),
            t!("mcp-save-session-about"),
            &[],
            json!({ "path": { "type": "string", "description": t!("mcp-save-session-path") } }),
        ),
        files(
            "export",
            t!("mcp-export"),
            t!("mcp-export-about"),
            &["path", "what"],
            target(json!({
                "path": { "type": "string", "description": t!("mcp-export-path") },
                "what": { "type": "string", "enum": EXPORTS },
                "columns": {
                    "type": "array", "items": { "type": "string" },
                    "description": t!("mcp-export-columns"),
                },
                "issues": {
                    "type": "array", "items": { "type": "string" },
                    "description": t!("mcp-export-issues"),
                },
                "bcf": { "type": "string", "enum": ["2.1", "3.0"] },
                "group": { "type": "string", "description": t!("mcp-export-group") },
                "clean": { "type": "object", "description": t!("mcp-export-clean") },
                "level": {
                    "type": "string", "enum": names(&LEVELS),
                    "description": t!("mcp-export-level"),
                },
                "sections": {
                    "type": "array", "items": { "type": "string", "enum": names(&PARTS) },
                    "description": t!("mcp-export-sections"),
                },
            })),
        ),
    ]
}

/// What changes the models, and the scripts.
fn changing() -> Vec<Tool> {
    vec![
        model(
            "edit_model",
            t!("mcp-edit"),
            t!("mcp-edit-about"),
            &["title", "changes"],
            json!({
                "title": {
                    "type": "string", "description": t!("mcp-edit-title"),
                },
                "changes": {
                    "type": "array", "maxItems": MAX_CHANGES,
                    "items": {
                        "type": "object",
                        "properties": {
                            "elements": { "type": "array", "items": { "type": "string" } },
                            "model": text(),
                            "search": { "type": "object" },
                            "problems": text(),
                            "selection": flag(),
                            "field": { "type": "string", "enum": CHANGED },
                            "set": text(),
                            "name": text(),
                            "value": {
                                "type": ["string", "number", "boolean"],
                                "description": t!("mcp-edit-value"),
                            },
                            "type": {
                                "type": "string",
                                "description": t!("mcp-edit-type"),
                            },
                            "on_type": {
                                "type": "boolean",
                                "description": t!("mcp-edit-on-type"),
                            },
                            "remove": {
                                "type": "boolean",
                                "description": t!("mcp-edit-remove"),
                            },
                            "category": {
                                "type": "string", "description": t!("mcp-edit-category"),
                            },
                            "add": { "type": "boolean", "description": t!("mcp-edit-add") },
                            "whole_file": {
                                "type": "boolean", "description": t!("mcp-edit-whole-file"),
                            },
                            "part": { "type": "string", "description": t!("mcp-edit-part") },
                            "values": { "type": "object", "description": t!("mcp-edit-values") },
                        },
                        "required": ["field"],
                        "additionalProperties": false,
                    },
                },
            }),
        ),
        model(
            "fix_findings",
            t!("mcp-fix"),
            t!("mcp-fix-about"),
            &["title", "finding"],
            json!({
                "title": { "type": "string", "description": t!("mcp-edit-title") },
                "finding": { "type": "string", "description": t!("mcp-fix-finding") },
                "model": { "type": "string", "description": t!("mcp-fix-model") },
                "elements": {
                    "type": "array", "items": { "type": "string" }, "maxItems": MAX_REFS,
                    "description": t!("mcp-fix-elements"),
                },
                "choice": {
                    "type": "string", "enum": names(&CHOICES),
                    "description": t!("mcp-fix-choice"),
                },
                "place": { "type": "string", "description": t!("mcp-fix-place") },
                "value": {
                    "type": ["string", "number", "boolean"],
                    "description": t!("mcp-fix-value"),
                },
            }),
        ),
        model(
            "save_models",
            t!("mcp-save"),
            t!("mcp-save-about"),
            &[],
            json!({
                "models": {
                    "type": "array", "items": { "type": "string" },
                    "description": t!("mcp-save-models"),
                },
            }),
        ),
        view(
            "run_query_script",
            t!("mcp-query-script"),
            t!("mcp-query-script-about"),
            &["title", "code"],
            script().clone(),
        ),
        model(
            "run_change_script",
            t!("mcp-change-script"),
            t!("mcp-change-script-about"),
            &["title", "code"],
            script(),
        ),
        read(
            "script_result",
            t!("mcp-script-result"),
            t!("mcp-script-result-about"),
            paged(json!({})),
        ),
    ]
}

fn read(name: &'static str, title: &'static str, about: &'static str, properties: Value) -> Tool {
    Tool {
        name,
        title,
        about,
        level: Level::Read,
        properties,
        required: &[],
    }
}

fn view(
    name: &'static str,
    title: &'static str,
    about: &'static str,
    required: &'static [&'static str],
    properties: Value,
) -> Tool {
    Tool {
        level: Level::View,
        required,
        ..read(name, title, about, properties)
    }
}

fn project(
    name: &'static str,
    title: &'static str,
    about: &'static str,
    required: &'static [&'static str],
    properties: Value,
) -> Tool {
    Tool {
        level: Level::Project,
        required,
        ..read(name, title, about, properties)
    }
}

fn files(
    name: &'static str,
    title: &'static str,
    about: &'static str,
    required: &'static [&'static str],
    properties: Value,
) -> Tool {
    Tool {
        level: Level::Files,
        required,
        ..read(name, title, about, properties)
    }
}

fn model(
    name: &'static str,
    title: &'static str,
    about: &'static str,
    required: &'static [&'static str],
    properties: Value,
) -> Tool {
    Tool {
        level: Level::Model,
        required,
        ..read(name, title, about, properties)
    }
}

fn text() -> Value {
    json!({ "type": "string" })
}

fn flag() -> Value {
    json!({ "type": "boolean" })
}

fn number() -> Value {
    json!({ "type": "number", "minimum": 0 })
}

fn signed() -> Value {
    json!({ "type": "number" })
}

fn xyz() -> Value {
    json!({ "type": "array", "items": signed(), "minItems": 3, "maxItems": 3 })
}

fn script() -> Value {
    json!({
        "title": {
            "type": "string", "description": t!("mcp-arg-title"),
        },
        "code": text(),
    })
}

fn filter(what: &str) -> Value {
    json!({ "type": "object", "description": what })
}

fn point(what: &str) -> Value {
    json!({
        "type": "object",
        "properties": {
            "x": { "type": "number" }, "y": { "type": "number" }, "z": { "type": "number" },
        },
        "additionalProperties": false,
        "description": what,
    })
}

fn with(mut properties: Value, name: &str, value: Value) -> Value {
    properties[name] = value;
    properties
}

fn paged(mut properties: Value) -> Value {
    properties["offset"] = json!({ "type": "integer", "minimum": 0 });
    properties["limit"] = json!({ "type": "integer", "minimum": 1, "maximum": Page::MAX });
    properties
}

/// Condition on a table column.
fn field(mut properties: Value) -> Value {
    properties["field"] = json!({
        "type": "string", "enum": names(&FIELDS),
        "description": t!("mcp-arg-field"),
    });
    properties["property"] = json!({
        "type": "string",
        "description": t!("mcp-arg-property"),
    });
    properties["set"] = json!({
        "type": "string",
        "description": t!("mcp-arg-set"),
    });
    properties
}

fn search() -> Value {
    json!({
        "text": {
            "type": "string",
            "description": t!("mcp-arg-text"),
        },
        "conditions": {
            "type": "array",
            "items": {
                "type": "object",
                "properties": field(json!({
                    "op": {
                        "type": "string", "enum": Op::ALL,
                        "description": t!("mcp-arg-op"),
                    },
                    "value": { "type": "string" },
                })),
                "additionalProperties": false,
            },
        },
        "any": {
            "type": "boolean",
            "description": t!("mcp-arg-any"),
        },
    })
}

/// The same search, without repeating what each condition is like: the tool
/// list also takes up the AI's memory.
fn short_search() -> Value {
    let mut all = search();
    all["conditions"] = json!({
        "type": "array", "items": { "type": "object" }, "description": t!("mcp-arg-as-find"),
    });
    all
}

/// Chosen properties.
fn chosen(mut properties: Value, what: &str) -> Value {
    properties["show"] = json!({
        "type": "array", "items": { "type": "string" },
        "description": t!("mcp-arg-show", what = what),
    });
    properties
}

/// Which elements are meant: only one of these forms.
fn target(mut properties: Value) -> Value {
    properties["elements"] = json!({
        "type": "array", "items": { "type": "string" },
        "description": t!("mcp-arg-elements"),
    });
    properties["model"] = json!({
        "type": "string", "description": t!("mcp-arg-model"),
    });
    properties["search"] = json!({
        "type": "object", "description": t!("mcp-arg-search"),
    });
    properties["problems"] = json!({
        "type": "string", "enum": Section::ALL,
        "description": t!("mcp-arg-problems"),
    });
    properties["selection"] = json!({ "type": "boolean", "description": t!("mcp-arg-selection") });
    properties
}

/// Pieces of information, as they come in `revision_changes`.
fn information(about: &str) -> Value {
    json!({
        "type": "array", "description": about,
        "items": {
            "type": "object",
            "properties": { "set": { "type": "string" }, "name": { "type": "string" } },
            "required": ["set"],
            "additionalProperties": false,
        },
    })
}

fn issue_fields(mut properties: Value) -> Value {
    let labels = |all: &[(&'static str, &'static str)]| {
        all.iter().map(|(_, l)| clareza_i18n::text(l)).collect()
    };
    let (statuses, priorities): (Vec<_>, Vec<_>) = (labels(&STATUSES), labels(&PRIORITIES));
    let text = json!({ "type": "string" });
    for (name, value) in [
        ("title", text.clone()),
        ("description", text.clone()),
        (
            "type",
            json!({ "type": "string", "description": t!("mcp-issue-type", names = TYPES.map(clareza_i18n::text).join(", ")) }),
        ),
        ("status", json!({ "type": "string", "enum": statuses })),
        ("priority", json!({ "type": "string", "enum": priorities })),
        (
            "due",
            json!({ "type": "string", "description": t!("mcp-date") }),
        ),
        ("assigned_to", text),
        (
            "labels",
            json!({ "type": "array", "items": { "type": "string" } }),
        ),
    ] {
        properties[name] = value;
    }
    properties
}
