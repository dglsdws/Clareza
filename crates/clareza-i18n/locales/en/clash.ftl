clash-all = All
clash-duplicate = Duplicate
clash-clash = Clash
clash-clear-all-step = Clear all clashes
clash-active-a = Active clash — Element A
clash-active-duplicate = Active duplicate — A and B
clash-active-b = Active clash — Element B
clash-status-new = New
clash-status-active = Active
clash-status-approved = Approved
clash-status-resolved = Resolved
clash-of-element = Clashes: { $n } ({ $open } open)
clash-focus-tip = Focus on the clash in X-Ray
clash-hidden = + { $hidden_by_filter } in other tests (outside the filter of the Clashes tab)
clash-no-model = Open one or more IFC models to set up the matrix and detect clashes.
clash-run = Run
clash-run-n = Run { $n }
clash-run-tip = Run all the enabled tests of the matrix and update the statuses
clash-run-none-tip = Add or enable at least one test in the matrix to run
clash-detecting-short = Detecting…
clash-matrix = Matrix ({ $n })
clash-matrix-tip = Show or hide the test matrix and its exclusions
clash-colors-back = Go back to the original colors
clash-colors-tip = Color in 3D by clash status
clash-clear-all = Clear all clashes and restart the runs (keeps the matrix)
clash-focus-clear = Clear the focus and show everything
clash-outdated = Scene changed — run again to update the statuses.
clash-detecting = Detecting clashes…
clash-start = Set up the matrix above and click Run for the first check.
clash-round = Run { $n } · { $ms } ms
clash-isolate-open = Isolate open ones
clash-isolate-open-tip = Isolate all the elements with New or Active clashes
clash-filter-enabled = Enabled in the matrix ({ $enabled_cnt })
clash-filter-tests = All tests ({ $total_cnt })
clash-filter-all = All results ({ $total_cnt })
clash-filter-test = Test:
clash-group = Group:
clash-group-element = Element
clash-group-near = Proximity
clash-group-none = No groups
clash-radius-tip = Distance for grouping by proximity
clash-search = Filter by name, class, storey or note…
clash-search-clear = Clear filter
clash-no-duplicates = No duplicate elements found.
clash-none-shown = No clash matches the current filters.
clash-mark-tip = Check to create an issue
clash-row-tip = Click to focus on the clash in 3D (with X-Ray)
clash-open-issue = Open the issue of this clash
clash-note = Note: { $note }
clash-more-in-group =
    … and { $n ->
        [one] { $n } more clash
       *[other] { $n } more clashes
    } in this group (use the filter above).
clash-mark-all-tip = Check or uncheck everything that passes the filters
clash-create-issue-tip = One issue for all the checked ones or one for each
clash-create-issue-none = Check one or more clashes in the list
clash-remove = Remove this clash from the list
clash-center = Center again
clash-approve = Approve
clash-approve-tip = Mark as approved/accepted (kept in the next runs)
clash-reopen = Reopen
clash-reopen-tip = Set the status back to Active
clash-resolve = Resolve
clash-resolve-tip = Mark as resolved by hand
clash-see-issue = View issue
clash-issue-tip = Record it with a view, an assignee and a due date
clash-select-a = Select A
clash-select-b = Select B
clash-select-tip =
    See only this element in Properties
    { $guid }
    { $model }
clash-note-hint = Coordination note / justification…
clash-step-status = Status of { $name }: { $status }
clash-step-note = Note on { $name }
clash-step-delete = Delete { $name } #{ $id }
clash-test-matrix = Test matrix
clash-test-new = New
clash-suggest = Suggest
clash-suggest-tip = Build the matrix again from the open disciplines
clash-suggest-step = Suggest test matrix
clash-matrix-empty = Empty matrix — click New to create a test, or Suggest.
clash-test-remove = Remove test from the matrix (and discard its clashes)
clash-test-clear = Clear only the clashes of this test
clash-tol-vertical-mm = Vertical tolerance (mm): height of the overlap
clash-tol-horizontal-mm = Horizontal tolerance (mm): smallest width of the overlap in plan
clash-clearance-mm = Minimum clearance (mm)
clash-deviation-mm = Largest deviation (mm) between the surfaces of the two elements
clash-test-tip = Click to show only the clashes of this test
clash-step-test-edit = Change test { $name }
clash-step-test-clear = Clear clashes of the test
clash-step-test-delete = Delete test { $name }
clash-choose = (choose)
clash-hard = Hard
clash-soft = Soft (clearance)
clash-duplicates = Duplicates
clash-duplicates-tip = Same shape in the same place, up to the given deviation
clash-tol-horizontal = Horizontal tolerance: smallest width of the overlap in plan
clash-tol-vertical = Vertical tolerance: height of the overlap
clash-skip-discipline = Ignore same discipline
clash-skip-model = Same model
clash-skip-system = Same system
clash-skip-host = Same host
clash-test-name = Test name (optional)
clash-test-add = Add test
clash-step-test-new = Create test { $name }
clash-set-systems = Syst: { $names }
clash-excl-model = pairs in the same file
clash-excl-discipline = pairs of the same discipline
clash-excl-system = pairs of the same system
clash-excl-host = an element and its host
clash-excl-parts = an assembly and its own parts
clash-identical = identical
clash-test-between = Between models
clash-test-internal = Within the model
clash-test-duplicates = Duplicate elements
clash-group-all = All ({ $n })
clash-zone =
    Zone #{ $k } ({ $n ->
        [one] { $n } clash
       *[other] { $n } clashes
    })
clash-zone-storey =
    Zone #{ $k } — { $storey } ({ $n ->
        [one] { $n } clash
       *[other] { $n } clashes
    })
clash-kind-hard = Hard (tol. { $tol })
clash-kind-hard-hv = Hard (tol. H { $h } / V { $v })
clash-kind-soft = Soft (clearance { $tol })
clash-kind-duplicate = Duplicates (tol. { $tol })
clash-overlap = overlap { $size }
clash-penetration = pen { $v }
clash-distance = dist { $v }
clash-deviation = deviation { $v }

## Removing duplicates

dup-none = there are no duplicates with a suggestion of which one stays
dup-none-stays = all the copies would go, and none would stay
dup-which = { $name } is in two files: say in which one the copy goes
dup-not-a-copy = { $name } is not a duplicate of another element
dup-goes = { $gone } goes and { $keep } stays
dup-passes-place = its place in { $names } passes to the one that stays
dup-passes-part = the parts pass to the one that stays: { $names }
dup-passes-opening = the holes pass to the one that stays: { $names }
dup-passes-filling = the one that stays is now in the hole { $names }
dup-passes-connection = the connections pass to the one that stays: { $names }
dup-passes-group = the one that stays is now in { $names }
dup-along = { $name } would be left empty and goes along
dup-lost = { $name }: { $old }
dup-lost-other = { $name }: { $old } (the one that stays has { $new })
dup-comes-back = The copies come back in the next export if the author does not remove them from the original model.
dup-removed =
    { $n ->
        [one] { $n } duplicate removed
       *[other] { $n } duplicates removed
    }
dup-button = Remove duplicates…
dup-button-tip = Shows which one goes, which one stays and what is lost, before removing
dup-button-none = Mark duplicates of the same file. Between files, open one at a time
dup-one-button = Remove one of the two…
dup-title = Remove duplicates
dup-about = Of each pair, the one with less data and fewer links goes. You can swap them.
dup-about-between = The two are in different files, where the copy is usually there on purpose. Say which one goes.
dup-left-out =
    { $n ->
        [one] { $n } of the marked ones is not here: it is not a duplicate, was approved or is between two files.
       *[other] { $n } of the marked ones are not here: they are not duplicates, were approved or are between two files.
    }
dup-from-file = It goes from { $file }: { $name }
dup-swap = Swap: the other one goes
dup-goes-short = Goes:
dup-stays-short = Stays:
dup-cannot = It cannot go: { $why }
dup-only-there = Lost with it: { $n }
dup-with-issue = Create an issue for the author
dup-go = Remove ({ $n })
dup-step = Remove duplicate { $name }
dup-part-of = part of { $name }
dup-issue-one = Remove duplicate: { $name }
dup-issue-many = Remove { $n } duplicates
dup-issue-item =
    Remove: { $gone }
    Keep: { $keep }
