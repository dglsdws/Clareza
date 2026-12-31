//! From the request to the core actions.

use super::*;
use crate::duplicates;

/// The actions of a request. Each group passes on what is not its own.
///
/// First, what only asks.
pub(super) fn build(name: &str, args: &mut Args, asker: Asker) -> Result<Vec<Action>, String> {
    let ask = |q| Ok(vec![Action::Ask(q)]);
    match name {
        "state" => ask(Query::State),
        "structure" => ask(Query::Structure {
            model: take(args, "model")?,
            inside: take(args, "inside")?,
            spaces: take(args, "spaces")?.unwrap_or_default(),
            page: take_page(args, asker)?,
        }),
        "fields" => ask(Query::Fields {
            text: take(args, "text")?.unwrap_or_default(),
            page: take_page(args, asker)?,
        }),
        "values" => {
            let page = take_page(args, asker)?;
            let (field, set) = (take(args, "field")?, take(args, "set")?);
            let column = column(field, set, take(args, "property")?)?;
            ask(Query::Values {
                column,
                search: read::<SearchArgs>(std::mem::take(args))?.search()?,
                page,
            })
        }
        "find" => {
            let page = take_page(args, asker)?;
            let show = take_show(args)?;
            let selected = take_flag(args, "selected")?;
            let search = read::<SearchArgs>(std::mem::take(args))?.search()?;
            ask(Query::Find {
                search,
                selected,
                show,
                page,
            })
        }
        "elements" => {
            let model = take(args, "model")?;
            let elements: Vec<String> = take(args, "elements")?.unwrap_or_default();
            if elements.is_empty() || (asker == Asker::Ai && elements.len() > MAX_REFS) {
                return Err(t!("mcp-elements-limit", max = MAX_REFS));
            }
            ask(Query::Elements {
                refs: refs(elements, model),
                show: take_show(args)?,
                skip: take(args, "from_property")?.unwrap_or_default(),
                page: take_page(args, asker)?,
            })
        }
        "model_setup" => ask(Query::Setup {
            model: take(args, "model")?,
        }),
        "entities" => {
            let used_by = take_flag(args, "used_by")?;
            let page = take_page(args, asker)?;
            ask(Query::Entities {
                chosen: take_chosen(args)?,
                used_by,
                page,
            })
        }
        "geometry" => {
            let page = take_page(args, asker)?;
            ask(Query::Geometry(take_chosen(args)?, page))
        }
        "axes" => {
            let page = take_page(args, asker)?;
            ask(Query::Axes(take_chosen(args)?, page))
        }
        "connections" => {
            let page = take_page(args, asker)?;
            ask(Query::Connections(take_chosen(args)?, page))
        }
        "check_results" => ask(Query::Results(
            take(args, "section")?,
            take_page(args, asker)?,
        )),
        "problems" => ask(Query::Problems {
            section: take(args, "section")?.ok_or_else(|| t!("mcp-missing", name = "section"))?,
            check: take(args, "check")?,
            only_new: take(args, "only_new")?.unwrap_or_default(),
            item: take(args, "item")?,
            page: take_page(args, asker)?,
        }),
        "integrity_fixes" => ask(Query::Fixes {
            model: take(args, "model")?,
            page: take_page(args, asker)?,
        }),
        "cleaning" => ask(Query::Cleaning(take_cleaning(args)?)),
        "clashes" => {
            let filter = ClashFilter {
                test: take(args, "test")?,
                status: take(args, "status")?,
                storey: take(args, "storey")?,
            };
            ask(Query::Clashes(filter, take_page(args, asker)?))
        }
        "clash_tests" => ask(Query::ClashTests(take_page(args, asker)?)),
        "rules" => ask(Query::Rules {
            group: take(args, "group")?,
            rule: take(args, "rule")?,
            page: take_page(args, asker)?,
        }),
        "revision_changes" => ask(Query::Revision {
            kind: take(args, "kind")?,
            change: take(args, "change")?,
            page: take_page(args, asker)?,
        }),
        "issues" => {
            let page = take_page(args, asker)?;
            match (take(args, "guid")?, take(args, "view")?) {
                (Some(guid), view) => ask(Query::Issue { guid, view, page }),
                (None, None) => ask(Query::Issues(page)),
                (None, Some(_)) => Err(t!("mcp-view-alone").into()),
            }
        }
        "saved_views" => ask(Query::Saved(take_page(args, asker)?)),
        "screenshot" => {
            let width = take(args, "width")?.unwrap_or(SHOT_WIDTH);
            let (min, max) = SHOT_WIDTHS.into_inner();
            Ok(vec![Action::Capture(width.clamp(min, max))])
        }
        _ => on_screen(name, args, asker),
    }
}

/// What changes only what is on the screen.
fn on_screen(name: &str, args: &mut Args, asker: Asker) -> Result<Vec<Action>, String> {
    let view = |c| Action::View(c);
    match name {
        "view_elements" => {
            let how: String = take(args, "do")?.ok_or_else(|| t!("mcp-missing", name = "do"))?;
            let target = take_target(args)?;
            let add = take_flag(args, "add")?;
            let frame: Option<bool> = take(args, "frame")?;
            if add && how != "select" {
                return Err(t!("mcp-add-alone").into());
            }
            if frame.is_some() && matches!(&*how, "hide" | "frame") {
                return Err(t!("mcp-frame-not", how = how));
            }
            let framed = frame.unwrap_or(how == "isolate");
            let shown = Change::Frame(target.clone());
            let change = match &*how {
                "select" => {
                    let nothing = target.is_none();
                    let target = target.unwrap_or(Target::Items(Vec::new()));
                    let pick = if add { Pick::Add } else { Pick::Replace };
                    let mut out = vec![view(Change::Select {
                        target,
                        pick,
                        primary: None,
                    })];
                    if framed && !nothing {
                        out.push(view(Change::Frame(Some(Target::Selection))));
                    }
                    return Ok(out);
                }
                "isolate" => Change::Isolate {
                    target: need(target)?,
                    reveal: true,
                },
                "hide" => Change::Hide(need(target)?),
                "show" => match target {
                    Some(target) => Change::Show {
                        target,
                        reveal: true,
                    },
                    None => Change::ShowAll,
                },
                "frame" => return Ok(vec![view(shown)]),
                _ => return Err(t!("mcp-do-options", names = DO.join(", "))),
            };
            let mut out = vec![view(change)];
            if framed {
                out.push(view(shown));
            }
            Ok(out)
        }
        "display" => {
            let mut out = Vec::new();
            if let Some(v) = take::<String>(args, "camera")? {
                out.push(view(Change::Look(pick(&VIEWS, "camera", &v)?)));
            }
            if let Some(on) = take(args, "orthographic")? {
                out.push(view(Change::Ortho(on)));
            }
            if let Some(on) = take(args, "xray")? {
                out.push(view(Change::Xray(on)));
            }
            if let Some(on) = take(args, "spaces")? {
                out.push(view(Change::Spaces(on)));
            }
            some(out, t!("mcp-display-what"))
        }
        "section" => {
            let around = take_target(args)?.map(Cut::Around);
            let (min, max) = (take::<Point>(args, "min")?, take::<Point>(args, "max")?);
            let limits = (min.is_some() || max.is_some()).then(|| Cut::Box {
                min: min.unwrap_or_default().array(),
                max: max.unwrap_or_default().array(),
            });
            let off = (take(args, "off")? == Some(true)).then_some(Cut::Off);
            let mut all: Vec<Cut> = [around, limits, off].into_iter().flatten().collect();
            match (all.pop(), all.is_empty()) {
                (Some(cut), true) => Ok(vec![view(Change::Cut(cut))]),
                _ => Err(t!("mcp-section-one").into()),
            }
        }
        "color" => {
            let (by, property): (Option<String>, _) = (take(args, "by")?, take(args, "property")?);
            let legend = Action::Ask(Query::Legend(take_page(args, asker)?));
            let mode = match (by, property, take(args, "set")?) {
                (None, None, None) => return Ok(vec![legend]),
                (Some(by), None, None) => pick(&COLORS, "by", &by)?,
                (None, Some(prop), Some(pset)) => ColorMode::ByProperty { pset, prop },
                _ => return Err(t!("mcp-color-one").into()),
            };
            Ok(vec![view(Change::Color(mode)), legend])
        }
        "measure" => Ok(vec![view(Change::Measure(need(take_target(args)?)?))]),
        "go_to" => {
            let issue_view: Option<usize> = take(args, "issue_view")?;
            let history = match take::<String>(args, "history")?.as_deref() {
                None => None,
                Some("previous") => Some(Action::Back),
                Some("next") => Some(Action::Forward),
                Some(_) => return Err(t!("mcp-history-options").into()),
            };
            let mut all: Vec<Place> = Vec::new();
            all.extend(take(args, "clash")?.map(|id| Place::Clash { id, isolate: true }));
            all.extend(take(args, "change")?.map(Place::Change));
            all.extend(take(args, "saved_view")?.map(Place::View));
            all.extend(take(args, "issue")?.map(|guid| Place::Issue {
                guid,
                view: issue_view.unwrap_or_default(),
            }));
            if issue_view.is_some() && !matches!(all[..], [Place::Issue { .. }]) {
                return Err(t!("mcp-issue-view-alone").into());
            }
            let mut all: Vec<Action> = all.into_iter().map(Action::Go).chain(history).collect();
            match (all.pop(), all.is_empty()) {
                (Some(a), true) => Ok(vec![a]),
                _ => Err(t!("mcp-go-one").into()),
            }
        }
        _ => on_project(name, args, asker),
    }
}

/// The project: arrangement, issues, clashes, comparison, rules and what is saved.
fn on_project(name: &str, args: &mut Args, asker: Asker) -> Result<Vec<Action>, String> {
    let edit = |e| Ok(vec![Action::Edit(Box::new(e))]);
    match name {
        "run_checks" => Ok(vec![Action::Check]),
        "undo" => Ok(vec![Action::Undo]),
        "arrange_models" => {
            let align: Option<String> = take(args, "align_by")?;
            let all: Vec<DisciplineArgs> = take(args, "disciplines")?.unwrap_or_default();
            let all = all.into_iter().map(|d| {
                let chosen = discipline("disciplines", &d.discipline)?;
                Ok((d.model, chosen))
            });
            let moves: Vec<AdjustArgs> = take(args, "adjust")?.unwrap_or_default();
            let moves = moves.into_iter().map(|a| Adjust {
                model: a.model,
                offset: [a.east, a.north, a.height],
                rotation: a.rotation,
                axes_of: a.axes_of,
                points: (a.points.iter())
                    .map(|p| [p.from, p.to].map(DVec3::from_array))
                    .collect(),
            });
            edit(Edit::Models(ModelsEdit {
                align: align.map(|a| pick(&ALIGN, "align_by", &a)).transpose()?,
                disciplines: all.collect::<Result<_, String>>()?,
                adjust: moves.collect(),
            }))
        }
        "close_files" => Ok(vec![Action::Loaded(Box::new(Loaded::Close {
            models: take(args, "models")?.unwrap_or_default(),
            ids: take(args, "ids")?.unwrap_or_default(),
        }))]),
        "reload_models" => Ok(vec![Action::Loaded(Box::new(Loaded::Reload(
            take(args, "models")?.unwrap_or_default(),
        )))]),
        "create_issue" => {
            let new = NewIssue {
                fields: take_issue(args)?,
                clashes: take_ids(args, asker)?.unwrap_or_default(),
                each: take_flag(args, "each")?,
                target: take_target(args)?,
                screen: take_flag(args, "screen_view")?,
            };
            let subjects = [!new.clashes.is_empty(), new.target.is_some(), new.screen];
            if subjects.iter().filter(|x| **x).count() > 1 {
                return Err(t!("mcp-issue-one").into());
            }
            if new.each && new.clashes.is_empty() {
                return Err(t!("mcp-each-alone").into());
            }
            if new.each && (new.fields.title.is_some() || new.fields.description.is_some()) {
                return Err(t!("mcp-each-title").into());
            }
            if new.clashes.is_empty() && new.fields.title.is_none() {
                return Err(t!("mcp-missing", name = "title"));
            }
            Ok(vec![Action::CreateIssue(Box::new(new))])
        }
        "update_issue" if take_flag(args, "delete")? => {
            let guid = take(args, "guid")?.ok_or_else(|| t!("mcp-missing", name = "guid"))?;
            args.retain(|_, v| !v.is_null());
            if let Some(k) = args.keys().next() {
                return Err(t!("mcp-not-valid-for", k = k, what = "delete"));
            }
            edit(Edit::DeleteIssue(guid))
        }
        "update_issue" => edit(Edit::Issue {
            guid: take(args, "guid")?.ok_or_else(|| t!("mcp-missing", name = "guid"))?,
            fields: take_issue(args)?,
            comment: take(args, "comment")?,
            view: take_flag(args, "screen_view")?,
        }),
        "mark_clashes" => {
            let ids = take_ids(args, asker)?;
            let filter = ClashFilter {
                test: take(args, "test")?,
                status: take(args, "with_status")?,
                storey: take(args, "storey")?,
            };
            let which = match ids {
                Some(ids) if filter == ClashFilter::default() => Which::Ids(ids),
                Some(_) => return Err(t!("mcp-clashes-or-filter").into()),
                None => Which::Filter(filter),
            };
            edit(Edit::Clashes {
                which,
                status: take(args, "status")?,
                note: take(args, "note")?,
            })
        }
        "set_clash_test" => {
            let ignore: Option<Vec<String>> = take(args, "ignore")?;
            let ignore: Option<Result<_, _>> =
                ignore.map(|all| all.iter().map(|n| pick(&SHARED, "ignore", n)).collect());
            edit(Edit::Test(TestEdit {
                id: take(args, "id")?,
                name: take(args, "name")?,
                enabled: take(args, "enabled")?,
                kind: take(args, "kind")?,
                tolerance_mm: take(args, "tolerance_mm")?,
                vertical_mm: take(args, "vertical_mm")?,
                a: take_side(args, "a")?,
                b: take_side(args, "b")?,
                ignore: ignore.transpose()?,
                delete: take_flag(args, "delete")?,
            }))
        }
        "set_clash_matrix" => {
            let what: String = take(args, "do")?.ok_or_else(|| t!("mcp-missing", name = "do"))?;
            match what.as_str() {
                "suggest" => edit(Edit::SuggestTests),
                "clear_results" => edit(Edit::ClearClashes(take(args, "test")?)),
                _ => Err(t!(
                    "mcp-no-option",
                    what = "do",
                    name = what,
                    options = "suggest, clear_results"
                )),
            }
        }
        "compare_models" => {
            let what: String = take(args, "do")?.ok_or_else(|| t!("mcp-missing", name = "do"))?;
            let mut side = |name: &str| -> Result<String, String> {
                take(args, name)?.ok_or_else(|| t!("mcp-missing", name = name))
            };
            let pairing = match what.as_str() {
                "start" => Pairing::Start {
                    old: side("old")?,
                    new: side("new")?,
                },
                "swap" => Pairing::Swap,
                "end" => Pairing::End,
                _ => {
                    return Err(t!(
                        "mcp-no-option",
                        what = "do",
                        name = what,
                        options = "start, swap, end"
                    ));
                }
            };
            Ok(vec![Action::Loaded(Box::new(Loaded::Compare(pairing)))])
        }
        "set_comparison" => edit(Edit::Comparison(ComparisonEdit {
            tolerance_mm: take(args, "tolerance_mm")?,
            ignore: take_information(args, "ignore")?,
            restore: take_information(args, "restore")?,
        })),
        "set_rule" => edit(Edit::Rule(RuleEdit {
            group: take(args, "group")?.ok_or_else(|| t!("mcp-missing", name = "group"))?,
            rule: take(args, "rule")?,
            name: take(args, "name")?,
            severity: take(args, "severity")?,
            filter: take_filter(args, "where")?,
            require: take_filter(args, "require")?,
            files: take(args, "files")?,
            space: take_space(args)?,
            delete: take_flag(args, "delete")?,
        })),
        "set_rule_group" => edit(Edit::Group(GroupEdit {
            group: take(args, "group")?.ok_or_else(|| t!("mcp-missing", name = "group"))?,
            name: take(args, "name")?,
            enabled: take(args, "enabled")?,
            delete: take_flag(args, "delete")?,
        })),
        "save_view" => edit(Edit::View(ViewEdit {
            id: take(args, "id")?,
            name: take(args, "name")?,
            replace: take_flag(args, "replace")?,
            delete: take_flag(args, "delete")?,
        })),
        "save_set" => edit(Edit::Set(SetEdit {
            name: take(args, "name")?.ok_or_else(|| t!("mcp-missing", name = "name"))?,
            target: take_target(args)?,
            rename: take(args, "new_name")?,
            delete: take_flag(args, "delete")?,
        })),
        _ => on_files(name, args, asker),
    }
}

/// The models and the files.
fn on_files(name: &str, args: &mut Args, asker: Asker) -> Result<Vec<Action>, String> {
    let file = |f: FileAction| {
        f.check()?;
        Ok(vec![Action::File(Box::new(f))])
    };
    match name {
        "edit_model" => {
            let title = take_title(args, asker, t!("mcp-edit"))?;
            let all: Vec<Args> = take(args, "changes")?.unwrap_or_default();
            let max = match asker {
                Asker::Ai => MAX_CHANGES,
                Asker::Script => MAX_SCRIPT_CHANGES,
            };
            if all.is_empty() || all.len() > max {
                return Err(t!("mcp-changes-limit", max = max));
            }
            let changes: Result<Vec<ModelChange>, String> = (all.into_iter().enumerate())
                .map(|(k, c)| take_change(c).map_err(|e| t!("mcp-change-error", k = k + 1, e = e)))
                .collect();
            let changes = changes?;
            if changes.iter().map(|c| effort(&c.target)).sum::<usize>() > MAX_CHANGES {
                return Err(t!("mcp-searches-limit", max = MAX_CHANGES));
            }
            Ok(vec![Action::Model(Box::new(ModelEdit { title, changes }))])
        }
        "fix_findings" => {
            let title = take_title(args, asker, t!("mcp-fix"))?;
            let finding: Option<String> = take(args, "finding")?;
            let finding = finding.filter(|f| !f.trim().is_empty());
            let elements: Vec<String> = take(args, "elements")?.unwrap_or_default();
            if asker == Asker::Ai && elements.len() > MAX_REFS {
                return Err(t!("mcp-fix-limit", max = MAX_REFS));
            }
            // Only the model matters: the finding says what changes.
            let model: Option<String> = take(args, "model")?;
            let target = Target::Refs(refs(vec![String::new()], model));
            let edit = |field| {
                let changes = vec![ModelChange {
                    target,
                    on_type: false,
                    field,
                }];
                Ok(vec![Action::Model(Box::new(ModelEdit { title, changes }))])
            };
            if finding.as_deref() == Some(duplicates::FINDING) {
                return edit(Field::RemoveDuplicates {
                    elements,
                    pairs: Vec::new(),
                });
            }
            let choice: Option<String> = take(args, "choice")?;
            let choice = (choice.map(|s| pick(&CHOICES, "choice", &s))).transpose()?;
            let request = Request {
                finding: finding.ok_or_else(|| t!("mcp-missing", name = "finding"))?,
                elements,
                choice,
                place: take(args, "place")?,
                value: take_value(args)?.map(|v| attr_value(&v)),
            };
            edit(Field::Fix(Box::new(request)))
        }
        "run_query_script" | "run_change_script" => {
            let text = |v: Option<String>, name: &str| {
                v.filter(|t| !t.trim().is_empty())
                    .ok_or_else(|| t!("mcp-missing", name = name))
            };
            let title = take::<String>(args, "title")?.map(|t| one_line(&t, MAX_TITLE));
            Ok(vec![Action::Script(Box::new(ScriptRun {
                title: text(title, "title")?,
                code: text(take(args, "code")?, "code")?,
                changes: name == "run_change_script",
            }))])
        }
        "script_result" => {
            // The script itself chose what to return.
            args.entry("limit").or_insert(json!(Page::MAX));
            Ok(vec![Action::ScriptResult(take_page(args, asker)?)])
        }
        "save_models" => Ok(vec![Action::Save(take(args, "models")?)]),
        "list_files" => file(FileAction::List {
            folder: full_path(
                &take::<String>(args, "folder")?
                    .ok_or_else(|| t!("mcp-missing", name = "folder"))?,
            )?,
            page: take_page(args, asker)?,
        }),
        "open_files" => {
            let paths: Vec<String> =
                take(args, "paths")?.ok_or_else(|| t!("mcp-missing", name = "paths"))?;
            let paths: Result<_, _> = paths.iter().map(|p| full_path(p)).collect();
            file(FileAction::Open {
                paths: paths?,
                replace: take_flag(args, "replace")?,
                previous_of: take(args, "previous_revision_of")?,
            })
        }
        "save_session" => {
            let path: Option<String> = take(args, "path")?;
            let path = path.map(|p| full_path(&p)).transpose()?;
            file(FileAction::SaveSession(path))
        }
        "export" => {
            let path: String =
                take(args, "path")?.ok_or_else(|| t!("mcp-missing", name = "path"))?;
            file(FileAction::Export(Export {
                path: full_path(&path)?,
                what: take_file(args)?,
            }))
        }
        _ => Err(t!("mcp-no-tool", name = name)),
    }
}

fn some(out: Vec<Action>, what: &str) -> Result<Vec<Action>, String> {
    if out.is_empty() {
        return Err(t!("mcp-lacks", what = what));
    }
    Ok(out)
}
