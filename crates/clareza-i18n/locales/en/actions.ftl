act-all-visible = Everything visible: { $n }.
act-view = View: { $name }.
act-ortho = Orthographic projection.
act-perspective = Perspective projection.
act-spaces-on = Spaces visible.
act-spaces-off = Spaces hidden.
act-colors-original = Original colors of the IFC.
act-colors-by = Colors: { $name }.
act-nothing-selected = Nothing is selected.
act-not-found = Not found: { $names }.
act-no-element = No elements found.
act-also-not-found = ; not found: { $names }
act-none-selected = Nothing selected
act-no-geometry = None of them has geometry to show.
act-all-framed = Everything visible was framed.
act-frame-empty = There is no geometry to frame.
act-cut-empty = There is no geometry around which to cut.
act-cut-nothing = On { $axis } nothing is left between the minimum and the maximum. The model goes from { $low } to { $high } m.
act-section-off = No section.
act-section-box = Section box on.
act-section-planes = Section planes on.
act-measure-two = The distance is between 2 elements, and the coordinates are of 1; { $n } were given.
act-measure-none = One of them has no geometry to measure.
act-measure-touch = { $label }: the elements touch or cross each other.
act-measure = { $label }: { $value }.
act-measure-place = Center of { $label }: { $at }.
act-nothing-asked = You did not say what to change.
act-name-empty = The name is empty.
act-no-option = { $what }: “{ $text }” does not exist. Use { $names }.
act-title-empty = The title is empty.
act-too-many = There are too many changes at once (the limit is { $max }).
act-bad-due = The due date “{ $v }” is not yyyy-mm-dd.
act-missing-count = {""} Not found: { $n }.
act-no-issue = There is no issue { $guid }.
act-comment-empty = The comment is empty.
act-issue-comment = Comment on the issue
act-issue-change = Change issue
act-issue-done = Issue { $name } updated.
act-issue-deleted = Issue { $name } deleted.
act-new-is-auto = “New” is given by the clash run.
act-which-clashes = Say which clashes.
act-no-clash-found = No clashes found.
act-clashes-same = The clashes were already like that.
act-status-one = Status of clash #{ $id }: { $status }
act-status-many = Status of { $n } clashes: { $status }
act-note-one = Note of clash #{ $id }
act-note-many = Note of { $n } clashes
act-clashes-done =
    { $n } { $n ->
        [one] clash
       *[other] clashes
    } changed.
act-no-test = There is no test { $id }.
act-which-test = Say the id of the test to delete.
act-test-delete = Delete test { $name }
act-test-empty-side = {""} Attention: no elements on side { $side }.
act-test-run = {""} The checks still have to be run.
act-group-twice = There is more than one group “{ $name }”.
act-rule-group = Say the group of the rule.
act-no-group = There is no group “{ $group }”.
act-no-rule = There is no rule “{ $name }” in the group “{ $group }”.
act-rule-twice = There is more than one rule “{ $name }” in the group.
act-which-rule = Say the name of the rule to delete.
act-rule-delete = Delete rule { $name }
act-rule-deleted = Rule { $name } deleted.
act-rule-exists = There is already a rule “{ $name }” in the group.
act-rule-off = ; the group is turned off.
act-group-delete = Delete group { $name }
act-group-exists = There is already a group “{ $n }”.
act-group-change = Change group { $name }
act-group-changed = Group { $name } changed.
act-no-view = There is no saved view { $id }.
act-which-view = Say the id of the view to delete.
act-view-delete = Delete view { $name }
act-view-deleted = View { $name } deleted.
act-view-name = View { $n }
act-no-set = There is no set “{ $name }”.
act-set-delete = Delete selection set { $name }
act-set-deleted = Set { $name } deleted.
act-which-elements = Say which elements.
act-set-exists = There is already a set “{ $n }”.
act-set-saved = Set { $name } saved: { $what }.
act-set-save = Save selection set { $name }
act-test-kind = The kind of the test is missing (kind).
act-bad-tolerance = The tolerance { $v } mm is not valid.
act-test-tolerance = The tolerance or clearance is missing (tolerance_mm).
act-only-hard = Only a hard test has a vertical tolerance.
act-rule-one = Say only one: require, files or space.
act-rule-files = A file name rule has no element conditions.
act-bad-path = Path { $path }: { $why }.
act-path-full = write it in full, from the drive or the server
act-path-bad = it is not valid
act-path-odd = it is not a regular file or folder
act-path-missing = Could not find { $path }.
act-open-limit = paths: from 1 to { $max } at a time.
act-open-kind = { $path } is not a file the program opens (ifc, ifczip, ids, bcf, bcfzip, { $rules } or { $session }).
act-open-session = Open the session by itself: it closes what is open.
act-open-previous = previous_revision_of works for a single model, without replace.
act-open-replace = replace only works when opening models.
act-export-name = The file name has to end in .{ $names }.
act-not-file = { $path } is not a file.
act-no-file-name = The file name is missing.
act-ask-list = See the list of files
act-ask-close = Close what is open now
act-ask-open = Open { $name }
act-align-step = Align by { $mode }
act-discipline-step = Discipline of { $name }: { $discipline }
act-adjust-step = Position adjustment of { $name }
act-models-step = Arrange the models
act-models-arranged = Models arranged.
act-adjust-one-way = To adjust the position of a model, give the offset and the rotation, axes_of or points: one of them.
act-adjust-twice = Adjust one model at a time: each fitting starts from where the models are now.
act-adjust-points = The points do not work: give one pair, or two that are not on top of each other.
act-adjust-align-first = Change the alignment first, and fit the models after.
act-without-georef = {" "}Without georeference, in the coordinates of the file: { $names }.
act-no-ids = There is no IDS { $name } open. Open: { $names }.
act-which-files = Say which models or IDS files.
act-close-changed = There are changes not saved in the file of { $names }. Save them or undo them first.
act-close-last = Closing the last model would lose what was not saved ({ $names }). Save the session first.
act-files-closed =
    { $n ->
        [one] 1 file closed.
       *[other] { $n } files closed.
    }
act-files-dropped = Taken out of the session, once it is saved: { $names }.
act-check-first = Nothing was checked yet, or something changed since. Run run_checks first.
act-models-reloaded = Models read again from the disk.
act-session-where = This project has no session file yet: say where to save it.
act-session-saved = Session saved: { $path }.
act-models-written =
    { $n ->
        [one] 1 model saved.
       *[other] { $n } models saved.
    }
act-ask-write = Write { $name }
act-file-exists = { $path } already exists, and nothing is written over it. Choose another name.
act-no-column = There is no column “{ $n }”. See fields.
act-folder-failed = Could not read { $path }.
act-no-result = { $name } has no result yet
act-change-error = Change { $k }: { $e }
act-nothing-to-change = Nothing to change.
act-to-change = { $what } to change.
act-left-out = {""} Left out: { $n } ({ $why }).
act-out-previous = they belong to the previous revision, open only for comparison
act-out-no-type = they have no type
act-out-no-attribute = they do not have the attribute { $name }
act-out-no-material = they do not have the material { $name } themselves
act-no-category = IFC2x3 materials have no category.
act-out-class = they cannot change class
act-out-no-address = they have no postal address (only sites and buildings do)
act-out-not-project = the header and the coordinates belong to the project of each file
act-out-actor = people, organizations and programs only take attributes, roles and addresses
act-out-no-part-list = they have no list for { $class } (only people and organizations do)
act-out-no-part = { $part } is not one of their { $class }
act-no-place = there is no storey or space “{ $wanted }” (see structure)
act-no-header = there is no field “{ $name }” to change in the header; there are: { $names }
act-places = there are { $n } places called “{ $wanted }”; say which one: { $ids }
act-different-values = { $n } different values
act-nothing-changed = Nothing changed.
act-unchanged = {""} No change in { $what }: they were already like that, or the data comes from the type (on_type).
act-script-done = The script finished.
act-script-cut = The script did not finish: { $text }… [cut].
act-script-failed = The script did not finish: { $text }.
act-script-nothing = {""} It returned nothing: use return or print to see something.
act-no-test-named = There is no test “{ $t }”.
act-properties = { $n } properties and quantities.
act-cut-text = { $start }… [cut: { $n } characters in all]
act-busy = { $text } In progress: { $what }.
act-no-model = There is no model “{ $m }” open.
act-which-model = Say which model. Open: { $names }.
act-inside-bad = inside: “{ $s }” is not an id like "#123".
act-inside-missing = There is no { $s } in the spatial structure.
act-structure = { $n } parts of the spatial structure.
act-values = { $name }: { $n } in { $what }.
act-skip-one = Skipping properties only works for one element in full.
act-no-results = No results.
act-checks = { $failed } failed, { $warned } with warnings, { $passed } passed and { $not } not checked.
act-not-in = There is no “{ $n }” in { $where }.
act-nothing-in = There is nothing in { $where }.
act-not-checked = { $name } was not checked: { $why }.
act-no-previous = There is no previous run to compare with.
act-no-problem = There is no problem { $n }; there are { $total }.
act-problems =
    { $name }: { $total } { $total ->
        [one] problem
       *[other] problems
    }
act-problems-skipped =
    ; { $skipped } { $skipped ->
        [one] check was
       *[other] checks were
    } not run
act-clashes =
    { $n } { $n ->
        [one] clash
       *[other] clashes
    }
act-clashes-stale = ; something changed since the last run
act-no-comparison = No comparison of revisions open.
act-no-change = There is no change { $i }.
act-change-props =
    { $class } { $name }: { $n } { $n ->
        [one] value
       *[other] values
    } changed.
act-no-change-kind = There is no change “{ $k }”. There are: { $names }.
act-changes = { $what } from { $old } to { $new }.
act-issue-views = The issue has { $n } views.
act-issue-view = View { $n } of “{ $title }”: { $what }.
act-issue = Issue “{ $title }”.
act-no-rule-group = There is no rule with this group and name.
act-still-opening = Other files are still being opened. Try again later.
act-would-close = Opening this would close the project, which has unsaved changes ({ $names }). Ask the person to save or discard them first.
act-session-failed = Could not open the session.
act-ids-opened = { $added } IDS opened.
act-rules-read = { $added } of { $total } rule groups from { $file } were added; the others were already here.
act-issues-read = Issues: { $added } new, { $updated } updated and { $same } unchanged.
act-issues-conflict =
    { $n } { $n ->
        [one] field
       *[other] fields
    } changed both here and in the file: the window asks the person what to keep.
act-no-model-open = There is no model { $name }. Open: { $names }.
act-same-file = It is the same file.
act-comparing = Comparing with { $name }: see revision_changes.
act-compared-with = { $new } is being compared with the previous one, { $old }: see revision_changes.
act-compare-ended = Comparison ended.
act-comparison-step = Change what counts in the comparison
act-comparison-done = Comparison changed: see revision_changes.
act-not-ignored = “{ $name }” is not among the ignored information.
act-tolerance-range = The tolerance goes from 0.1 to 1000 mm.
act-tests-same = The tests are already the suggested ones.
act-tests-suggested =
    Matrix with { $n } { $n ->
        [one] test
       *[other] tests
    }. The results come with run_checks.
act-clashes-cleared =
    { $n } { $n ->
        [one] clash removed
       *[other] clashes removed
    } from the results. run_checks looks for them again.
act-session-lost = The session uses files that are no longer in place: the window asks the person where they are. { $names }.
act-session-canceled = The session did not open: it was canceled in the window.
act-session-opened = Session opened.
act-reading-canceled = the reading was canceled
act-models-opened =
    { $n } { $n ->
        [one] model
       *[other] models
    } opened.
act-files-failed =
    { $n } { $n ->
        [one] file
       *[other] files
    } did not open.
act-cut-short = Incomplete file, it ends in the middle of the data and elements may be missing: { $names }.
act-maybe-revision = { $names } looks like another revision of an open model: the window asks the person what to do.
act-all-open = Everything was already open.
act-report-busy = Another report is being generated.
act-report-started = Generating the report.
act-no-issues = No issues to write.
act-write-failed = Could not write: { $e }
act-wrote-issues =
    { $n } { $n ->
        [one] issue
       *[other] issues
    } and { $views } { $views ->
        [one] view
       *[other] views
    }
act-no-elements = No elements to write.
act-wrote-changes =
    { $n } { $n ->
        [one] change
       *[other] changes
    }
act-no-group-named = There is no group { $name }.
act-no-rules = There are no rules to write.
act-wrote-rules =
    { $n } rule { $n ->
        [one] group
       *[other] groups
    }
act-written = { $path } written: { $text }.
act-no-next = There is no next view.
act-no-previous-view = There is no previous view.
act-next = Next view.
act-previous = Previous view.
act-element-gone = The element does not exist.
act-no-clash = There is no clash { $id }.
act-no-change-listed = There is no change { $i } in the comparison.
act-view-gone = The saved view does not exist.
act-issue-gone = The issue does not exist.
act-issue-no-view = The issue does not have this view.
act-restored-but = View restored. { $e }.
act-restored = View restored.
act-checking = Checking.
act-clash-running = A clash run is in progress. Try again later.
act-undo-pending = The person has not decided about the last change yet.
act-not-yours = The last change to the project is not yours. Only the person can undo it.
act-undo-gone = This change is no longer valid.
act-window-only = This is only possible in the program's window.
act-undone = Undone: { $label }.
act-no-3d = The 3D view is not available.
act-no-image = Could not create the image.
act-shot = 3D view, { $w } × { $h } pixels.
act-comparing-still = The comparison is still running. Try again later.
act-busy-reading = reading { $name }
act-busy-comparison = revision comparison
act-busy-checks = checking everything
act-busy-script = a script
act-unsaved-ifc = IFC edits
act-unsaved-others = clashes, tests, views or sets
act-unsaved-files = list of files in the session
act-hidden =
    { $n } { $n ->
        [one] element hidden
       *[other] elements hidden
    }
act-shown =
    { $n } { $n ->
        [one] element visible
       *[other] elements visible
    }
act-isolated =
    { $n } { $n ->
        [one] element isolated
       *[other] elements isolated
    }
act-selected =
    { $n } { $n ->
        [one] element selected
       *[other] elements selected
    }
act-framed =
    { $n } { $n ->
        [one] element framed
       *[other] elements framed
    }.
act-xray-on = X-Ray on.
act-xray-off = X-Ray off.
act-test-deleted =
    Test { $name } deleted, with { $n } { $n ->
        [one] clash
       *[other] clashes
    }.
act-group-deleted =
    Group { $name } deleted, with { $n } { $n ->
        [one] rule
       *[other] rules
    }.
act-test-created = Test { $name } created.
act-test-changed = Test { $name } changed.
act-rule-created = Rule { $name } created
act-rule-changed = Rule { $name } changed
act-test-create = Create test { $name }
act-test-change = Change test { $name }
act-rule-create = Create rule { $name }
act-rule-change = Edit rule { $name }
act-rule-result = : applies to { $n } and fails { $bad }.
act-rule-result-none = : applies to { $n } and fails none.
act-view-save = Save view { $name }
act-view-update = Update view { $name }
act-view-rename = Rename view { $name }
act-view-saved = View { $name } saved.
act-view-changed = View { $name } changed.
act-folder =
    { $files } { $files ->
        [one] file
       *[other] files
    } the program opens and { $folders } { $folders ->
        [one] subfolder
       *[other] subfolders
    } in { $path }.
act-removed = removed
act-changed =
    { $n } { $n ->
        [one] element changed
       *[other] elements changed
    }.
act-found = { $n } found.
act-saved =
    { $views } { $views ->
        [one] view
       *[other] views
    } and { $sets } { $sets ->
        [one] selection set
       *[other] selection sets
    }.
act-models =
    { $n } { $n ->
        [one] model
       *[other] models
    } open, { $visible } visible.
act-value-count =
    { $n } { $n ->
        [one] value
       *[other] different values
    }
act-change-count =
    { $n } { $n ->
        [one] change
       *[other] changes
    }
act-issue-count =
    { $n } { $n ->
        [one] issue
       *[other] issues
    }.
act-rule-count =
    { $n } { $n ->
        [one] rule
       *[other] rules
    }.
act-side-all = all
act-busy-alignment = alignment
act-busy-integrity = integrity
act-busy-clashes = clashes and duplicates
act-unsaved-issues = issues
act-unsaved-rules = rules
act-test-count =
    { $n } { $n ->
        [one] clash test
       *[other] clash tests
    }.
act-fixes =
    { $total ->
        [1] { $total } kind of integrity finding
       *[other] { $total } kinds of integrity findings
    }, { $fixable } with a fix.
