integrity-clean = No findings
integrity-has-warning = With warnings
integrity-has-error = With errors
integrity-loose =
    { $loose ->
        [one] { $loose } finding
       *[other] { $loose } findings
    } without a 3D element
integrity-need-model = Open an IFC model to check its integrity.
integrity-check-tip = Run the full integrity check on the open models
integrity-orphans = Orphans
integrity-orphans-tip = Find entities that no instance refers to
integrity-where-tip = Evaluate the WHERE rules of the EXPRESS schema
integrity-running = Checking integrity…
integrity-start = Click Check to audit STEP, schema, GlobalId, spatial structure and WHERE rules.
integrity-stale = Models changed: the result is out of date.
integrity-loose-tip = The problem is in data that no 3D element uses: coloring and isolating do not show it. In the list, these findings have "no 3D element".
integrity-color-tip = Color elements in 3D by Error / Warning / OK
integrity-isolate-tip = Isolate in 3D the elements with integrity findings
integrity-isolate-none = The findings have no 3D element (e.g. orphan entities, placements, properties)
integrity-severity-all = All
integrity-errors = Errors
integrity-warnings = Warnings
integrity-category-all = All
integrity-filter-clear = Clear filter
integrity-filter = Filter by code, rule, class or #id…
integrity-issue-group-tip = Create an issue for these findings
integrity-goto-tip = Go to the element in 3D
integrity-no-element = { $line_text } (no 3D element)
integrity-issue-one = Create issue for this finding…
integrity-more =
    … and { $n ->
        [one] { $n } more occurrence
       *[other] { $n } more occurrences
    }
integrity-none = No integrity problems found.
integrity-none-filtered = No finding matches the filters.
integrity-line = line { $l }
integrity-file = file
integrity-cat-step = STEP and header
integrity-cat-reference = References
integrity-cat-schema = Schema and types
integrity-cat-spatial = Spatial structure and orphans
integrity-cat-where = WHERE rules
integrity-guid-bad = invalid GlobalId "{ $guid }" (expected 22 characters in [0-9A-Za-z_$], starting with 0 to 3)
integrity-guid-repeated = GlobalId "{ $guid }" repeated in { $list }
integrity-dangling = broken reference to instance #{ $target }, which does not exist{ $attr_desc }
integrity-unknown-class = class "{ $name }" does not exist in schema { $schema }
integrity-abstract = abstract entity { $class } cannot be instantiated
integrity-attribute-count =
    { $class } should have { $expected ->
        [one] { $expected } attribute
       *[other] { $expected } attributes
    }, found { $found }
integrity-derived = derived attribute { $attr } should be written as '*'
integrity-required = required attribute { $attr } missing ($)
integrity-not-derived = attribute { $attr } is not derived (found '*')
integrity-want-ref = expected a reference to { $want }, found: { $found }
integrity-ref-class = #{ $id } is { $class }, expected { $want } (or a subtype)
integrity-boxed-type = type { $name }, expected { $want }
integrity-select-untyped = a value in SELECT has to name its type explicitly: { $select }
integrity-want-enum = expected a value of the enumeration { $want }, found: { $found }
integrity-enum-value = value .{ $raw }. does not belong to { $want }
integrity-want-list = expected a list, found: { $found }
integrity-list-short =
    the list has { $n ->
        [one] { $n } item
       *[other] { $n } items
    }; the minimum is { $min }
integrity-list-long =
    the list has { $n ->
        [one] { $n } item
       *[other] { $n } items
    }; the maximum is { $max }
integrity-list-null = undefined value ($) inside a required list
integrity-select-class = #{ $id } ({ $class }) is not accepted in { $select_name }
integrity-select-type = type { $name } is not part of { $select_name }
integrity-select-value = value not accepted in { $select_name }: { $found }
integrity-kind-integer = integer
integrity-kind-real = real number
integrity-kind-string = text
integrity-kind-enum = enumeration
integrity-kind-binary = binary
integrity-kind-ref = reference
integrity-kind-list = list
integrity-kind-typed = typed value
integrity-no-project = the file has no IfcProject
integrity-projects = expected exactly 1 IfcProject, found { $n } ({ $ids })
integrity-loose-opening = opening not linked to a host element (IfcRelVoidsElement)
integrity-spatial-outside = spatial element { $class } outside the IfcProject hierarchy
integrity-unplaced = element { $class } is neither contained nor aggregated in the spatial structure
integrity-orphan = orphan entity (no instance refers to it)
integrity-syntax = syntax error in the arguments: { $why }
integrity-header-missing = required entity missing from the HEADER: { $req }
integrity-header-repeated = entity repeated in the HEADER: { $req } ({ $count }×)
integrity-header-order = the HEADER is not in the order of ISO 10303-21 (FILE_DESCRIPTION, FILE_NAME, FILE_SCHEMA)
integrity-header-args =
    expected { $want ->
        [one] { $want } argument
       *[other] { $want } arguments
    }, found { $n }
integrity-header-description = description has to be a non-empty list of strings
integrity-header-level = implementation_level missing or invalid (expected e.g. '2;1')
integrity-header-time = time_stamp is not in ISO 8601 format: "{ $ts }"
integrity-header-author = author has to be a list of strings
integrity-header-organization = organization has to be a list of strings
integrity-header-schema = list of schema identifiers empty or invalid
integrity-where = WHERE rule { $owner }.{ $rule } violated
integrity-where-type = { $attr_name }: WHERE rule { $owner }.{ $rule } violated
integrity-isolate-warnings = Isolate warnings
integrity-unchecked =
    { $n ->
        [one] { $n } rule
       *[other] { $n } rules
    } of the IFC standard could not be checked: { $rules }
integrity-want-simple = expected { $want }, found: { $found }
fix-button = Fix…
fix-tip = See how to fix these findings before anything changes
fix-one = Fix this finding…
fix-stale = Refresh the check before fixing.
fix-clean = Clean…
fix-clean-tip = No element uses this data: Clean data removes it.
fix-no-fix = No automatic fix
fix-no-fix-tip = Clareza does not know how to fix this finding. Create an issue for whoever exported the model.
fix-title = Fix findings
fix-what-id = Each item gets a new GlobalId. Issues, BCF and revision comparisons that use the old one may lose the link.
fix-what-id-kept = The first one in the file keeps the GlobalId; the others get a new one. Issues, BCF and revision comparisons that use the old one may lose the link.
fix-what-type = The classes of the element and of its type do not match. Which one should change?
fix-type = The type
fix-type-tip = The element stays as it is
fix-element = The element
fix-element-tip = The element takes the class its type asks for
fix-what-measure = This type of measure does not accept the number: a positive length, for example, cannot be zero. What should happen to it?
fix-number = Keep the number
fix-number-tip = The value goes to a common type of measure, which accepts any number
fix-blank = Leave it blank
fix-blank-tip = The value leaves the file
fix-what-name = The same name appears more than once, with different values. Which one stays?
fix-what-material = Each element can only have one material assigned, and these have more. Which one stays?
fix-what-unit = The project has more than one unit for the same measure. Which one stays? Clareza uses the first one: with another, the measures of the model change.
fix-first = The first one
fix-first-tip = The one that comes first in the file stays
fix-last = The last one
fix-last-tip = The one that comes last in the file stays
fix-all = All, with other names
fix-all-tip = No value is lost: the second one gets “(2)” in its name, and so on
fix-what-common = A wall of this class (IfcWallStandardCase) must have material layers, and these do not. They go to the common class, IfcWall, with the same shape and the same data. The same goes for beams, slabs and others.
fix-what-place = These items are outside the project structure. Where do they belong? Their position in 3D does not change.
fix-place-pick = Choose the place…
fix-place-none = The file has nowhere to put these items. Create an issue for whoever exported the model.
fix-what-fill = Write what is missing. The same value goes to all the items in the list.
fix-what-owner = The items will point to the author and program (IfcOwnerHistory) the file already has or, if there is none, to a new one.
fix-what-shape = Each shape must belong to a single element or type. Repeated records are removed, and a shared shape gets a copy for each owner. The 3D does not change.
fix-changes =
    { $n ->
        [1] { $n } change
       *[other] { $n } changes
    }
fix-more =
    … and { $n ->
        [1] { $n } more change
       *[other] { $n } more changes
    }
fix-line-id = { $what }: { $old } → new GlobalId
fix-line-type =
    { $what } → { $to }, used by { $n ->
        [1] { $n } element
       *[other] { $n } elements
    }
fix-line-type-copy =
    { $what } → copy as { $to }, for { $n ->
        [1] { $n } element
       *[other] { $n } elements
    }
fix-line-shape-extra =
    { $what }: { $n ->
        [1] { $n } repeated record removed
       *[other] { $n } repeated records removed
    }
shape-owners = Owners of the shape
fix-line-shape-copy =
    { $what }: { $n ->
        [1] { $n } copy, one for the other owner
       *[other] { $n } copies, one for each of the other owners
    }
fix-line-shape-both = { $what }: repeated records removed: { $extra }; copies for the other owners: { $n }
rewrite-notation = The values are written the way the IFC standard asks for. The content is the same.
rewrite-ending = The end of the record is adjusted: empty fields left over come off, or missing ones go in, also empty.
rewrite-unit = The unit is written the way the IFC standard asks for. It is the same unit: Pa is N/m², and W is J/s.
rewrite-unit-kind = The unit says it measures one thing and measures another, such as ft² marked as a length. It now says what it measures. The numbers do not change.
rewrite-north = The true north has only two directions. The third one is zero, and the north does not change.
rewrite-date = The record says that the data was created, but not when it last changed. The creation date is good for that too.
rewrite-address = All the fields of the address are empty. It leaves the file.
rewrite-repeated = The same data appears more than once, with the same value or blank. The copies are joined into one, and no value is lost.
rewrite-layer = The layer lists the pieces of each shape. The elements stay on the same layer.
rewrite-shape-type = The name of the type matches what the shape has. The geometry does not change.
rewrite-empty-link = These relationships do not link anything. They leave the file.
rewrite-trim = The vertices already say where the edge starts and ends, and the curve repeats it. The repetition goes away, and the geometry does not change.
rewrite-origin = These items do not say where they are, so they show up at the origin. The origin becomes written, and the 3D does not change.
rewrite-space-link = The spaces become part of the place they are in, instead of being listed among its elements. Their position in the 3D does not change.
rewrite-items = { $n } items
rewrite-line-removed = { $what }: removed
rewrite-line-joined = { $what }: sets with the same name joined
rewrite-stay =
    { $n ->
        [1] { $n } item stays as it is: the fix does not work for it.
       *[other] { $n } items stay as they are: the fix does not work for them.
    }
rewrite-record = Record
decide-line = keeps { $kept }; drops { $out }
rewrite-repeated-sets = Sets with a repeated name
fix-lost = Does not exist in the new class and will be lost: { $names }.
fix-stay =
    { $n ->
        [1] { $n } element cannot change class and stays as it is.
       *[other] { $n } elements cannot change class and stay as they are.
    }
fix-nothing = Nothing changes with this choice.
fix-testing = Checking how the model turns out…
fix-result = After the fix: { $errors } and { $warnings } (before, { $errors_before } and { $warnings_before })
fix-apply = Fix
fix-undo = The file only changes when you save, and this can be undone.
fix-crashed = checking the fix stopped because of an internal error
fix-step = Fix: { $what }
fix-err-none = No “{ $finding }” finding in these models.
fix-err-many = More than one fix goes by that name. Say which: { $names }.
fix-err-no-fix = This finding has no automatic fix.
fix-err-clean = No element uses this data: Clean data removes it.
fix-err-choice = Say what to choose (choice): { $names }.
fix-err-value = Say the value of { $attr }.
fix-err-place = Say the place: a storey, building or other, by name or #id.
fix-err-cannot-hold = “{ $place }” cannot hold these items.
fix-place-left =
    { $n ->
        [1] 1 item stays as it is
       *[other] { $n } items stay as they are
    }: “{ $place }” cannot hold them.

# What the WHERE rules ask, and what breaking them causes.
where-name = This item needs a name. Without one, lists and checks only show its class or number.
where-type-class = The element and its type must match, such as a wall with a wall type. Otherwise, other programs may ignore the type or put the element in the wrong class.
where-user-defined = The option chosen was USERDEFINED, so the file must also say in words which one it is. Without the text, nobody knows what was meant.
where-derived-unit = A compound unit, such as m³/h, must combine two units or raise one to a power. This one is a simple unit written as a compound one, and some programs may not read it.
where-unit-dimensions = The unit must match what it measures, such as metres for length. If it does not, other programs may convert the values wrongly.
where-unit-repeated = The project can only have one unit for each kind of measure. With two, each program may choose a different one, and the values no longer match.
where-north = True north is a direction on the ground, with two numbers (X and Y). This one has a third number, and some programs may ignore the north.
where-dimension-count = Geometry has 1, 2 or 3 dimensions, and the file says another number. Some programs may not draw what depends on it.
where-angle = The latitude or the longitude has degrees, minutes or seconds outside the accepted range, or with mixed signs. The place of the project on the map may be wrong.
where-shape-items = The shape says it is of one kind, such as an extrusion, but contains another. Some programs may not draw the element.
where-shape-kind = The shape must say of which kind it is, such as an extrusion or a set of faces. Without it, some programs may not draw the element.
where-shape-context = The shape must be linked to a geometric context of the project, such as Model or Plan. Without it, some programs may not draw the element.
where-shape-owner = Each shape must belong to a single element or type. This one belongs to several or to none. The 3D can be right, but a strict program may refuse the file.
where-position = This item must say where it is. Without a position, programs may place it at the origin of the model.
where-axes = A position must give both directions, up and front, or neither. With only one, programs may turn the item in different ways.
where-profile-flat = The outline of a profile must be flat, with two coordinates per point. This one has three, and some programs may not draw the elements that use it.
where-face-edges = This face has an edge with a kind of curve that the IFC standard does not accept there. Some programs may not draw the face.
where-edge-loop = The edges around a face must follow one another and close the outline. With a gap, the face may be missing or come out wrong.
where-curve-end = An open curve ends at its only interruption, and a closed one has none. The pieces of this one are marked another way, and part of it may be missing in some programs.
where-curve-pieces = The pieces of a curve must follow one another, each starting where the previous one ends. Here they do not, and the line may come out broken.
where-path-end = The path of this shape has no end, and the file does not say where to start and stop. Programs may draw it with the wrong length, or not at all.
where-grid-axis = Each axis must be in a single direction of a single grid. This one is in several or in none, and may be missing in some programs.
where-same-property = Two properties of the same set have the same name. Each program may show and check a different one.
where-same-set = Two property sets of the same item have the same name. Each program may show and check a different one.
where-same-quantity = Two quantities of the same set have the same name. Each program may use a different one.
where-range = This property holds a range, but has neither a minimum nor a maximum. In practice, it is empty.
where-quantity-negative = A quantity cannot be negative. Any total that uses it comes out wrong.
where-positive = This value must be greater than zero. A zero often means that the program that exported the file did not fill it in.
where-not-negative = This value cannot be negative. The shape that uses it may come out wrong.
where-change-date = The history says that the item was added or changed, but not when. The elements and the 3D are not affected.
where-person = A person must be identified, at least by first or last name. Without it, there is no telling who made the item.
where-address = The address is empty: it needs at least the street, the city, the country or another part. The elements and the 3D are not affected.
where-wall-layers = A wall of this class must have one set of material layers, placed along its axis. Without it, other programs may not know the layers or the thickness of the wall.
where-one-material = An element can only have one material link. With more than one, each program may show a different material.
where-material-target = A material can only go to elements, types, ports and structural members. This one is linked to something else, and other programs may ignore it.
where-layer-items = A layer that also keeps the appearance must list the pieces of the geometry, not whole shapes. Other programs may ignore its color or the layer.
where-place-parent = Sites, buildings, storeys and spaces must be inside the project or another place. This one is loose, and may be missing from the tree in other programs, along with what it holds.
where-place-contained = Storeys, spaces and other places form the structure of the project, and cannot be listed among the elements of a place. Other programs may not show them in the tree.
where-space-boundary = The boundary of a space must be linked to the kind of element it names: physical, such as a wall, or virtual. Here they do not match, and energy studies may come out wrong.
