rules-group-off = Group turned off
rules-incomplete = Incomplete rule
rules-no-elements = No element found
rules-failed-error = Failed (error)
rules-failed-warning = Failed (warning)
rules-has-no-data = Some elements have no data
rules-passed = Passed
rules-rule = Rule
rules-rule-tip = Create a rule: "Elements where…" + "must have…"
rules-group = Group
rules-group-tip = Create a rule group
rules-new-group = New group
rules-step-group = Create rule group
rules-more-tip = Import and export rules
rules-import = Import rules…
rules-import-tip = Add the groups of a file to the current ones
rules-export-all = Export all…
rules-empty =
    No rules.
    Create one with "Rule" or import a file from the menu beside it.
    The rules are kept in the session.
rules-isolate-tip = Show in 3D only the elements that failed
rules-focus-all = Focus: all rules
rules-focus-clear = Go back to considering all rules
rules-count = Rules:
rules-count-passed = Passed
rules-count-failed = Failed
rules-count-no-data = None failed, but some elements have no data
rules-count-incomplete = Incomplete, or no element found
rules-need-model = Open a model to check.
rules-group-check-tip = Check the rules in this group
rules-group-more = Group options
rules-new-in-group = New rule in this group
rules-group-empty = Group without rules.
rules-step-rename = Rename group { $name }
rules-step-duplicate = Duplicate rule { $name }
rules-step-delete = Delete rule { $name }
rules-deleted = Rule "{ $name }" deleted.
rules-step-group-delete = Delete group { $name }
rules-group-deleted = Group "{ $name }" deleted.
rules-import-title = Import rules
rules-file-kind = Clareza rules
rules-step-import = Import { $name }{ $mark }
rules-import-known = The groups in the file were already here.
rules-imported =
    { $n ->
        [one] { $n } group
       *[other] { $n } groups
    } imported.
rules-imported-some =
    { $n ->
        [one] { $n } group
       *[other] { $n } groups
    } imported; { $k ->
        [one] { $k } was
       *[other] { $k } were
    } already here.
rules-file-default = rules
rules-export-title = Export rules
rules-exported = Rules saved to { $file }.
rules-export-failed = Could not export the rules: { $e }
rules-edit = Edit rule
rules-new = New rule
rules-save = Save rule
rules-name-hint = E.g. Minimum door width
rules-severity = Severity
rules-of-data = Element data
rules-of-data-tip = Class, name, properties, measurements and spaces
rules-of-space = Clearance
rules-of-space-tip = Free space around the elements, for maintenance or use
rules-of-files = File names
rules-of-files-tip = The name and revision of each open IFC file
rules-where-all = All elements of the open models.
rules-where = Elements where…
rules-ignore-none = Every element with geometry counts.
rules-ignore = Do not count as an obstacle…
rules-must-none = Say what to check in these elements.
rules-must = must have…
rules-need-model-result = Open a model to see the result.
rules-element-ok = Meets all the rules that apply to it.
rules-new-rule = New rule…
rules-export-group = Export group…
rules-group-delete =
    Delete group ({ $n ->
        [one] { $n } rule
       *[other] { $n } rules
    })
rules-duplicate = Duplicate…
rules-color-one = Color this rule
rules-isolate-failed = Isolate the failed ones ({ $n })
rules-select-failed = Select the failed ones
rules-issue-failed = Create issue for the failed ones…
rules-select-no-data = Select the ones with no data ({ $n })
rules-nothing-matches = No element matches "where": the rule checks nothing.
rules-derived =
    { $n ->
        [one] { $n } element
       *[other] { $n } elements
    } with a value measured or deduced from the geometry: the IFC does not give it.
rules-no-unit = Value without a unit: compared in { $u }, as it is in the model.
rules-mixed-units = The models use different units ({ $units }). Write the unit in the value, like "800 mm".
rules-options = Rule options
rules-ratio-tip = Passed / checked
rules-name-tip-files =
    { $name }
    Double-click to edit
rules-name-tip =
    { $name }
    Click to color in 3D; double-click to edit
rules-text-files = The name of each file must follow { $pattern }
rules-text-all = All elements must have: { $must }.
rules-text = Elements where { $filter } must have: { $must }.
rules-element-tip =
    { $head }
    Click to go to the element in 3D (right-click: create issue)
rules-select-obstacles = Select with the obstacles ({ $n })
rules-no-data-count = No data ({ $n })
rules-revision = revision { $r }
rules-space-must = must have free…
rules-distance-tip = Distance with its unit, like "80 cm". Empty: not required.
space-around = Around
rules-sides-4 = Free-standing equipment in the space
rules-sides-3 = Against a wall, like a toilet or a washbasin
rules-sides-2 = In the corner
rules-sides-1 = One side is enough
rules-sides-note = the tightest sides are left out
space-access = Access
rules-access-tip = The IFC does not say which side is the front: it is enough for one of the sides to be free
rules-access-width = on at least one side; width
rules-of-element = element's
rules-access-height = height
rules-access-height-tip = From the base of the element
space-above = Above
space-below = Below
rules-skip-connected = Do not count pipes, ducts, fittings and valves connected to the element
rules-files-must = The name of each file, without .ifc, must follow…
rules-pattern-from = Start from a file
rules-pattern-hint = {"*-[ARC|STR|MEP]-###_R<##>"}
rules-pattern-from-tip = Builds an initial pattern from the name of an open file
rules-pattern-symbols = Pattern symbols
rules-pattern-example = Accepts, for example: { $example }
rules-and-tip = All the conditions have to hold
rules-or-tip = One of the conditions is enough
rules-condition-remove = Remove condition
rules-condition = Condition
rules-bad-pattern = The pattern of { $title } is not valid: { $e }.
rules-missing-value = The value of { $title } is missing.
rules-not-number = The value of { $title } has to be a number.
rules-summary-files = Files: { $pattern }
rules-summary-space = clearance of { $space }
rules-files-missing = The pattern of the file names is missing.
rules-files-bad = The pattern is not valid: { $e }.
rules-require-missing = Say what the elements must have.
rules-why-no-data = { $title }: no data (required: { $want })
rules-why-not-comparable = { $title }: { $cell }{ $how } cannot be compared (required: { $want })
rules-why-not-number = { $title }: "{ $cell }" is not a number (required: { $want })
rules-why-empty = { $title }: empty (required: { $want })
rules-why = { $title }: { $cell }{ $how } (required: { $want })
rules-file-newer = revision { $revision } of the same file is also open
rules-file-other = another revision of the same file is open: { $revision }
rules-err-file-why = it is not a Clareza rules file ({ $e })
rules-err-file = it is not a Clareza rules file
space-access-width = Access width
space-access-height = Access height
space-bad-distance = { $title }: write the distance with its unit, like "80 cm".
space-missing = Say how much space must be free.
space-text-around = all around
space-text-access = { $distance } of access on one side
space-no-geometry = It has no geometry of its own to measure the space
space-around-sides = Around ({ $n } of 4 sides)
space-access-best = Access, on the best side
space-more = { $n } more
space-none-free = no free space
space-free = { $distance } free
space-why = { $side }: { $free } (required: { $wanted }), because of { $by }
rules-default-group = General
rules-copy-name = { $name } (copy)
rules-step-group-on = Turn on group { $name }
rules-step-group-off = Turn off group { $name }
rules-step-edit = Edit rule { $name }
rules-step-create = Create rule { $name }
rules-element-passed = Rules: { $n } passed
rules-element-failed = { $n } failed
rules-number-passed = { $n } passed
rules-number-failed = { $n } failed
rules-number-no-data = { $n } with no data
rules-text-space = Elements where { $filter } must have a clearance of { $space }.
rules-text-space-all = All elements must have a clearance of { $space }.
rules-no-geometry = no geometry
rules-all-sides = on all 4 sides
space-text-sides =
    { $n ->
        [one] on { $n } side
       *[other] on { $n } sides
    }
rules-pattern-mark = Mark the revision with < and > to point out old revisions that are open.
rules-err-version = rules of version { $version } (this version reads up to { $newest })
space-text-width = with a width of { $distance }
space-text-height = with a height of { $distance }
space-text-above = { $distance } above
space-text-below = { $distance } below
