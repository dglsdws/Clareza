cli-about = Clareza — BIM coordination tool (command line)
cli-info = Reads an IFC and shows a summary: header, schema, number of instances and reading problems
cli-arg-ifc = .ifc file
cli-arg-top = How many of the most frequent types to list
cli-arg-coordinates = Also says where the file is: georeference, site, true north and distance from the origin
cli-arg-full = Reads the arguments of every instance (slower; checks the whole syntax)
cli-tree = Shows the spatial tree (project → site → building → storey → elements)
cli-arg-depth = Maximum depth shown
cli-props = Shows the information of an element (attributes, type, location, psets, quantities...)
cli-arg-element = Number of the instance (`#123` or `123`) or GlobalId
cli-mesh = Generates the 3D geometry: statistics, failures by type and OBJ export
cli-arg-obj = Writes the geometry to an OBJ (with the .mtl next to it)
cli-arg-volumes = Compares the volume of the meshes with the NetVolume/GrossVolume of the Qtos
cli-check-all = Checks everything a .clz session has (integrity, IDS, rules, clashes, duplicates and revisions) and shows what is new or was resolved
cli-check-ids = Checks an IFC model against one or more IDS 1.0 files (or folders)
cli-arg-ifczip = .ifc or .ifczip file
cli-arg-ids = .ids files or folders with .ids files (searched recursively)
cli-arg-json = JSON output instead of readable text
cli-arg-all = In text mode, also shows the specifications that passed or were skipped
cli-check-integrity = Checks the integrity of an IFC model (STEP, header, schema, GlobalId, spatial and WHERE)
cli-arg-no-orphans = Skips the search for orphan entities
cli-arg-no-where = Skips the WHERE rules of the schema
cli-arg-max-found = Maximum number of occurrences listed per group in text mode (0 = all)
cli-check-clashes = Detects 3D clashes (Hard or Soft) between one or more federated IFC models
cli-arg-models = One or more .ifc / .ifczip files (federated by the coordinates of the file)
cli-arg-tolerance = Horizontal Hard tolerance, in millimeters: smallest width of the overlap in plan to count as a clash
cli-arg-vertical = Vertical Hard tolerance (height of the overlap), in millimeters. Without it, the same as `--tolerance-mm`
cli-arg-soft = When given, runs a Soft test (minimum clearance in millimeters) instead of Hard
cli-arg-group-by = Grouping of the output: `storey`, `element`, `proximity` or `none`
cli-arg-radius = Radius in meters when `--group-by proximity`
cli-arg-max-clashes = Maximum number of clashes shown per group in text mode (0 = all)
cli-check-duplicates = Looks for duplicate elements (same shape in the same place), inside each model and between models
cli-arg-apart = Largest distance between the two surfaces, in millimeters
cli-arg-remove = Removes the duplicates of a file, into a new one
cli-arg-remove-element = Which ones go: GlobalId or #123. Without it, of each pair goes the one with less data and fewer links
cli-remove-one-file = --remove takes a single file
cli-remove-skipped = { $n } not removed: { $why }
cli-arg-max-pairs = Maximum number of pairs shown per group in text mode (0 = all)
cli-compare = Compares two revisions of a model: added, removed, moved, changed shape and changed information
cli-arg-old = Previous revision (.ifc / .ifczip)
cli-arg-new = New revision (.ifc / .ifczip)
cli-arg-moved = Accepted difference of position or shape, in millimeters
cli-arg-compare-output = Also writes the changes to this .xlsx or .csv file
cli-arg-max-elements = Maximum number of elements listed per group in text mode (0 = all)
cli-export = Writes the issues (BCF) or the table of elements (Excel or CSV) for other programs
cli-clean = Cleans the data of the IFC (empty, unused, repeated) into a new file
cli-mcp = Connects an AI program to the open Clareza window (MCP). It is started by the AI program; see File › Settings › MCP
cli-script = Runs a Lua script over the files in --open. The script itself only reaches the files that you name here, and no other programs
cli-bench = Measures the reading + geometry of several models: one after the other and all at the same time
cli-arg-ifcs = .ifc files
cli-arg-inputs = A .clz session, or one or more .ifc / .ifczip files
cli-arg-more-ids = .ids files or folders with .ids files, besides the ones in the session
cli-arg-rules = .clzr rule files, besides the ones in the session
cli-arg-extension = Folders of extensions whose checks also run
cli-no-check = { $path } has no checks (“checks”, in extension.json)
cli-arg-save = Saves this run and the clash run in the session, to compare with the next one
cli-arg-server = Computers in the network where the session can look for files, besides its own
cli-arg-max-problems = Maximum number of problems listed per check in text mode (0 = all)
cli-arg-save-as = Saves everything in a new session file, which the program opens. An existing file is not replaced
cli-arg-report = Also writes a report in HTML, which the browser saves as PDF. Uses the options stored in the session
cli-arg-report-level = How much goes in the report, instead of what is in the session
cli-arg-report-title = Title of the report
cli-arg-report-project = Name of the project, in the header of the report
cli-level-summary = Only the totals
cli-level-coordination = The main problems and the open issues
cli-level-complete = All the sections with all the problems
cli-arg-clean-file = .ifc / .ifczip file (never changed)
cli-arg-output = New file to write. Without it, only shows the preview
cli-arg-list-psets = Lists the property sets of the model and exits
cli-arg-keep-empty = Keeps empty properties and sets
cli-arg-keep-types = Keeps types without occurrences
cli-arg-keep-materials = Keeps unused materials and styles
cli-arg-keep-orphans = Keeps orphan entities
cli-arg-keep-geometry = Does not merge identical geometry
cli-arg-keep-equal-materials = Does not merge identical materials and styles
cli-arg-keep-equal-properties = Does not merge identical properties
cli-arg-empty-storeys = Also removes the storeys with nothing in them
cli-arg-remove-pset = Removes the sets with this name (`*` matches any part); can be repeated
cli-arg-clean-ids = IDS rules: what they require is never removed; can be repeated
cli-arg-only-ids = Removes the properties the IDS do not require, in the elements they apply to
cli-arg-ids-all = With `--only-ids`, also cleans the elements no rule applies to
cli-arg-ids-quantities = With `--only-ids`, includes the quantity sets
cli-arg-lua = .lua file
cli-arg-values = Arguments `name=value`; the script receives them in `clareza.args`
cli-arg-seconds = Maximum time, in seconds
cli-arg-open = Files to open together: .ifc / .ifczip, .ids, .bcf / .bcfzip and .clzr files, and up to one .clz session
cli-arg-export-output = File to write: .bcfzip or .bcf for the issues, .xlsx or .csv for the table. One that already exists is replaced
cli-arg-search = For the table: only what this search finds, written as in the search of the window, such as `IfcDoor` or `FireRating=EI60`. Without it, all the elements
cli-arg-columns = For the table: columns, such as `name`, `storey`, `FireRating` or `Pset_DoorCommon.FireRating`. Without them, the ones in the session, or the usual ones
cli-arg-bcf = For the issues: BCF version. Without it, 2.1, which more programs read
cli-arg-script-output = Where to write the models that the script changes: another .ifc / .ifczip file or, with several models, a folder. Without it, the changes are lost
cli-arg-read = Files that the script reads with clareza.read_file, in this order
cli-arg-write = Files that the script writes with clareza.write_file, in this order
cli-no-read = the script asked for one more file to read: say which with --read
cli-no-write = the script asked for one more file to write: say which with --write
cli-arg-script-save = Saves in the session what the script changes in the project, such as issues and rules
cli-exit-codes = Exit codes: 0 = passed · 1 = failed (IDS failures, integrity errors, clashes, duplicates, cleaning not confirmed, duplicate that could not be removed, a fix that leaves more errors or different revisions) · 2 = execution error
cli-arg-lang = Language of the help and of the messages
cli-error = Error: { $e }
cli-cannot-read = could not read { $path }
cli-not-ifc = { $path } is not a valid IFC file
cli-file = File
cli-size = Size
cli-schema = Schema
cli-header = Header
cli-instances = Instances
cli-types = Types
cli-indexing = Indexing
cli-frequent-types = Most frequent types:
cli-complex = complex instances
cli-full-read =
    Full reading of the arguments: { $ms } ms, { $n } { $n ->
        [one] error
       *[other] errors
    }
cli-no-reading-problems = No reading problems.
cli-reading-problems = Reading problems ({ $n }):
cli-report-html = --report writes an .html file, not { $path }
cli-session-or-ifc = give a session or IFC files, not both
cli-save-session =
    --save writes to the session: give a .clz (or create one with --save-as), not { $n } IFC { $n ->
        [one] file
       *[other] files
    }
cli-no-ids = no .ids file found in the given paths
cli-no-model = no model open: { $names }
cli-session-name = the session file ends in .clz
cli-session-not-saved = could not save the session: { $e }
cli-write-error = could not write { $path }: { $e }
cli-models = Models: { $names } ({ $ms } ms)
cli-compared = Compared with the run of { $date }
cli-first-run = First run: there is nothing to compare with
cli-not-checked = Not checked
cli-total = Total: { $failed } failed, { $warned } with warnings, { $passed } passed, { $skipped } not checked
cli-problems =
    Problems: { $new } new, { $persists } { $persists ->
        [one] persists
       *[other] persist
    }, { $resolved } resolved
cli-problems-closed = , { $n } from files not open
cli-problems-first = , { $n } from new checks
cli-accepted = { $n } accepted
cli-new = { $n } new
cli-persists =
    { $n } { $n ->
        [one] persists
       *[other] persist
    }
cli-resolved = { $n } resolved
cli-new-tag = new
cli-pairs =
    { $n } duplicate { $n ->
        [one] pair
       *[other] pairs
    }
cli-clashes =
    { $n } { $n ->
        [one] clash
       *[other] clashes
    }
cli-bad-group = invalid value for --group-by: '{ $other }' (use storey, element, proximity or none)
cli-cannot-open = could not open { $path }
cli-cut-short = Warning: { $path } is incomplete: it ends in the middle of the data, and elements may be missing. Get the file again.
cli-models-read = Models read ({ $ms } ms):
cli-model-line = • { $name } [{ $discipline }] — { $elements } elements, { $triangles } triangles
cli-scene-origin = Origin of the scene (m): ({ $xyz }); the points of the clashes are in absolute coordinates.
cli-matrix =
    Matrix ({ $n } { $n ->
        [one] test
       *[other] tests
    }):
cli-detected =
    Detection finished in { $ms } ms: { $what } in { $groups } { $groups ->
        [one] group
       *[other] groups
    }.
cli-pset = set
cli-pset-elements = elements
cli-pset-props = props
cli-pset-origin = origin
cli-pset-standard = standard
cli-pset-software = software
cli-fix-reread = the new file could not be read again; nothing was written
cli-clean-same = the output has to be a different file from the original
cli-clean-no-set = warning: no set with the name '{ $pattern }'
cli-cannot-write = could not write { $path }
cli-clean-time = Cleaning in { $clean_ms } ms, check in { $check_ms } ms.
cli-written = Written: { $path }
cli-compare-output = { $path }: the file has to end in .xlsx or .csv
cli-preview = Preview: nothing was written (use --output to write).
cli-nothing-written = Nothing was written.
cli-verified = Checked: { $objects } objects kept, { $meshes } identical geometries, no new errors.
cli-verify-failed = The check failed the result:
cli-compare-stopped = comparison interrupted
cli-compare-time = Reading: { $read } ms · comparison: { $ms } ms
cli-shifted = The whole model was moved: { $xyz } m (discounted below)
cli-reidentified =
    GlobalId replaced: { $n } { $n ->
        [one] element
       *[other] elements
    }
cli-repeated = Repeated GlobalIds: { $old } in the previous, { $new } in the new one
cli-unchanged = Unchanged: { $n }
cli-added = Added
cli-removed = Removed
cli-moved = Moved
cli-reshaped = Changed shape
cli-reworded = Changed information
cli-motion = { $m } m ({ $xyz }) · turned { $deg }°
cli-no-geometry = no geometry
cli-reshape = box { $old } → { $new } · volume { $v1 } → { $v2 } m³
cli-ids-unread =
    { $n } .ids { $n ->
        [one] file
       *[other] files
    } could not be read
cli-no-path = file or folder not found: { $path }
cli-cannot-read-folder = could not read the folder { $path }
cli-model = Model
cli-ids-files =
    IDS:    { $n } { $n ->
        [one] file
       *[other] files
    } · reading { $read } ms · check { $ms } ms
cli-tag-error = ERROR
cli-ids-warning = IDS warning
cli-tag-ok = OK
cli-tag-fail = FAIL
cli-tag-skip = SKIP
cli-ids-passed = { $n }/{ $total } passed
cli-tag-warning = WARNING
cli-ids-read-errors =
    , { $n } reading { $n ->
        [one] error
       *[other] errors
    }
cli-ids-summary =
    Summary: { $n } { $n ->
        [one] specification
       *[other] specifications
    } — { $passed } passed, { $failed } failed, { $skipped } skipped{ $errors }
cli-passed = PASSED
cli-failed = FAILED
cli-result = Result
cli-time = Time
cli-time-parts = { $read } ms (reading) + { $check } ms (check)
cli-found =
    { $n } { $n ->
        [one] occurrence
       *[other] occurrences
    }
cli-the-file = file
cli-where = WHERE rules: { $done } evaluated, { $open } left open by the standard itself, { $skipped } not checked
cli-where-skipped =
    not checked: { $rule } ({ $n } { $n ->
        [one] time
       *[other] times
    })
cli-integrity-none = No integrity problems found.
cli-by-category = Summary by category:
cli-details =
    Details ({ $n } { $n ->
        [one] group
       *[other] groups
    }):
cli-line = line { $line }
cli-triangles = Triangles
cli-reading = Reading
cli-mesh-time = { $read } ms · geometry: { $geometry } ms
cli-elements = Elements
cli-with-geometry = { $n } with geometry
cli-only-lines = Only lines
cli-origin = Origin
cli-mesh-origin = ({ $xyz }) m · scale of the file → m: { $scale }
cli-dimensions = Dimensions
cli-products = Products
cli-in-file = { $n } in the file
cli-example = e.g.
cli-different = DIFFERENT
cli-no-failures = No geometry failures.
cli-failures = Geometry failures ({ $n }):
cli-obj = OBJ written to { $path }
cli-in-sequence = One after the other:
cli-in-parallel = At the same time:
cli-bench-one = reading { $read } s · geometry { $geometry } s · { $elements } elements · { $triangles } triangles
cli-bench-at = reading { $read } s · geometry { $geometry } s · ready at { $at } s
cli-bench-total = total: { $s } s
cli-bench-share = total: { $s } s ({ $pct }% of the time one after the other)
cli-no-volumes = Volumes: no element with NetVolume/GrossVolume to compare.
cli-volumes = Volume of the mesh × Qto (m³):
cli-the-mesh = mesh
cli-volumes-ok = { $ok }/{ $n } within 2%
cli-no-guid = GlobalId '{ $target }' not found
cli-no-instance = instance #{ $id } does not exist
cli-identification = Identification
cli-type = Type
cli-location = Location
cli-psets = Property Sets
cli-quantities = Quantities
cli-materials = Materials
cli-classifications = Classifications
cli-systems = Systems
cli-layers = Layers
cli-attributes = Attributes
cli-class = Class
cli-name = Name
cli-description = Description
cli-no-type = (no type)
cli-not-placed = (outside the spatial structure)
cli-none = (none)
cli-from-type = from the type
cli-name-value = use name=value
cli-no-program = could not find clareza
cli-export-output = { $path }: use .xlsx or .csv for the table, or .bcfzip or .bcf for the issues
cli-export-only-issues = --bcf is only for issues (.bcfzip or .bcf)
cli-export-only-table = --search and --columns are only for the table (.xlsx or .csv)
cli-output-folder = there is more than one model: give a folder in --output, not a file
cli-same-names = two models would be written to { $path }
cli-models-same = The script changed no model: nothing was written.
cli-models-lost =
    { $n ->
        [one] The script changed 1 model, and nothing was written (use --output to write).
       *[other] The script changed { $n } models, and nothing was written (use --output to write).
    }
cli-project-lost = The script changed the project (issues, rules, views or sets), and that was not saved (use --save, with a session, or --save-as).
cli-lines-cut =
    ({ $n } more { $n ->
        [one] line
       *[other] lines
    } beyond the limit)
cli-no-project = (no IfcProject)
cli-unplaced =
    Outside the spatial structure: { $n } { $n ->
        [one] element
       *[other] elements
    }
cli-tree-time =
    Reading: { $read } ms · tree: { $tree } ms · { $nodes } nodes · { $broken } broken { $broken ->
        [one] reference
       *[other] references
    }
cli-elevation = [elevation { $e } m]
cli-items =
    { $n } { $n ->
        [one] item
       *[other] items
    }
cli-fix = Fixes integrity findings into a new file
cli-arg-finding = What to fix: the code, the rule or the name the list shows. Without it, lists what has a fix
cli-arg-fix-element = Only these elements: GlobalId or #123. Without it, all of the finding
cli-arg-fix-choice = What to choose, when the fix has more than one way out. The list of findings says which ones apply
cli-arg-fix-place = Where what is outside the structure belongs: storey, building or other, by name or #123
cli-arg-fix-value = What to write in the empty attribute
cli-move = Moves the whole model to its right place, into a new file
cli-arg-move-east = How far to move to the east (X), in meters
cli-arg-move-north = How far to move to the north (Y), in meters
cli-arg-move-height = How far to move up, in meters
cli-arg-move-rotation = How much to turn around the center of the model, in degrees, counterclockwise
cli-arg-move-axes = Fits it by the grid axes it has in common with this file
cli-arg-move-from = Point of the model, in meters. Twice, with two --to, also turns it
cli-arg-move-to = Where the point has to be, in meters
cli-arg-move-georeference = Changes the georeference of the file and leaves the geometry as it is
cli-move-point = three numbers in meters, separated by commas: 10.5,-3,0
cli-move-pairs = Each --from needs its --to
cli-move-no-project = The file has no IfcProject
cli-fix-none = No integrity findings.
cli-fix-how-id = new GlobalId
cli-fix-how-owner = use the author and program of the file
cli-fix-how-class = change the class of the type or of the element (--choice { $names })
cli-fix-how-measure = keep the number in a common measure or leave it blank (--choice { $names })
cli-fix-how-name = choose which value stays, or keep all with other names (--choice { $names })
cli-fix-how-material = choose which material stays (--choice { $names })
cli-fix-how-unit = choose which unit stays (--choice { $names })
cli-fix-how-common = change to the common class, such as IfcWall
cli-fix-how-place = choose the place (--place)
cli-fix-how-fill = fill in { $attr } (--value)
cli-fix-how-clean = unused: the clean command removes it
cli-fix-how-shape = leave each shape with a single owner
cli-fix-how-none = no automatic fix
