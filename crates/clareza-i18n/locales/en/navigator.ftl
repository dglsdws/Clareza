nav-reloading = Reloading { $file }
nav-opening = Opening { $file }
class-wall = Walls
class-curtain-wall = Curtain walls
class-slab = Slabs
class-roof = Roofs
class-door = Doors
class-window = Windows
class-column = Columns
class-beam = Beams
class-member = Members
class-plate = Plates
class-stair = Stairs
class-stair-flight = Stair flights
class-ramp = Ramps
class-railing = Railings
class-covering = Coverings
class-footing = Footings
class-pile = Piles
class-space = Spaces
class-furniture = Furniture
class-proxy = Generic (proxy)
class-pipe = Pipes
class-pipe-fitting = Pipe fittings
class-duct = Ducts
class-duct-fitting = Duct fittings
class-cable-tray = Cable trays
class-cable-tray-fitting = Cable tray fittings
class-terminal = Terminals
class-valve = Valves
class-controller = Controllers
class-light = Light fixtures
class-landscape = Landscaping
class-opening = Openings
class-rebar = Rebar
class-grid = Grids
class-transport = Vertical transport
class-distribution = Distribution elements
class-appliance = Electric appliances
class-fastener = Fasteners
class-annotation = Annotations
class-accessory = Accessories
class-assembly = Assemblies
class-part = Element parts
class-mesh = Reinforcing mesh
class-referent = Alignment referents
class-bearing = Bearings
class-course = Pavement courses
class-protective = Protective devices
class-shading = Shading devices
class-tank = Tanks
class-alignment = Alignments
class-signal = Signals
class-flow-segment = Network segments
class-flow-fitting = Network fittings
class-flow-moving = Pumps and fans
class-virtual = Virtual boundaries
class-stratum = Soil layers
nav-unplaced = Outside the spatial structure
nav-unplaced-tip = Products that are not in any storey or space
nav-reference = { $name } (earlier revision)
nav-model-tip =
    { $path }
    { $schema } · { $count ->
        [one] { $count } element
       *[other] { $count } elements
    }
    Local origin: { $origin }
nav-open-tip = Opens models alongside the ones already open
nav-reload-all = Reload all
nav-show-models = Show all models
nav-align-by = Align by
nav-align-file-tip = Uses the coordinates written in each IFC (shared coordinates)
nav-align-georef-tip = Takes each model to its map coordinates ({ $with_map } of { $total } are georeferenced)
nav-model-off = Turn the model off
nav-model-on = Turn the model on
nav-model-color = Model color (Colors › Model)
nav-origin-tip =
    { $path }
    Local origin: { $origin }
nav-discipline-tip = Discipline (Colors › Discipline)
nav-close-model = Close the model
nav-save-model = Save changes to the IFC
nav-reload-model = Reload from disk
nav-isolate-model = Isolate the model
nav-fit-model = Fit the model
nav-model-info =
    { $schema } · { $count ->
        [one] { $count } element
       *[other] { $count } elements
    } · { $triangles } triangles · { $time }
nav-reference-info = earlier revision · { $info }
nav-other-edition = Another edition of IFC
nav-cut-short = Incomplete file
nav-cut-short-tip = The file ends in the middle of the data, as when a download or a copy stops halfway. Elements may be missing: get the file again.
nav-newer = The folder has { $file }
nav-newer-tip = By its name, { $file } is a newer revision of this model. Opens it and asks what to do with it.
nav-adjust = Position adjustment
nav-adjusted = Adjustment: { $offset } · { $rotation }°
nav-east = East (X)
nav-north = North (Y)
nav-height = Height (Z)
nav-rotation = Rotation in plan
nav-rotation-tip = Around the center of the model, counterclockwise
nav-adjust-reset = Reset adjustment
nav-match = Match to
nav-by-grids = By grids
nav-by-grids-tip = Moves and rotates this model so that grid axes with the same name coincide. In plan only: the height does not change.
nav-by-points = By points
nav-by-points-tip = Click a corner of this model and the same corner of the other one. A second corner, optional, sets the rotation.
nav-left-out = Not opened
nav-left-out-tip = Files of this session that were not found or could not be read. To put one back, open it from where it is now.
nav-checks = Checks
nav-checks-one-model = Open more than one model to compare origin, units, storeys and grids.
nav-checks-ok = Origin, units, storeys and grids match.
nav-align-grids = Align by grids
nav-align-grids-tip = Moves and rotates, in plan, the model mentioned first to match the grids of the other one
nav-isolate-models = Isolate these models
nav-clear-search = Clear search and filters
nav-search-hint = Name, GUID, class, property=value…
nav-group-by = Group by
nav-filters-on = Filters ●
nav-filters = Filters
nav-results =
    { $count ->
        [one] { $count } result
       *[other] { $count } results
    }
nav-select-inside = Select contained elements
nav-save-as-set = Save as selection set
nav-fit-results = Fit results
nav-isolate-results = Isolate results
nav-select-results = Select results
nav-sets-need-model = Open a model to create selection sets.
nav-save-set-tip = Save the current selection
nav-set-name-hint = Selection set name…
nav-sets-note = Ctrl+click in 3D or in the tree selects several elements.
nav-no-sets = No saved selection sets.
nav-set-update = Update with the selection
nav-step-set-update = Update selection set { $name }
nav-step-set-delete = Delete selection set { $name }
nav-show = Show
nav-expand-below = Expand below
nav-collapse-below = Collapse below
nav-filter-all = (All)
nav-spatial = Spatial
align-no-common = The two models do not have enough grid axes with the same name. Use "By points".
align-parallel = The grid axes in common are all parallel: one in the other direction is missing. Use "By points".
align-disagree = The grid axes with the same name are at different distances in each model; no movement makes most of them coincide. Use "By points".
fed-position = Position
fed-georef = Georeference
fed-units = Units
fed-storeys = Storeys
fed-grids = Grids
fed-no-grids = None in common to compare
fed-no-grids-why = Without grids with the same name in two models, the position is not confirmed. Check it in 3D.
fed-far = { $name } is { $distance } away from the other models
fed-far-why = The bounding boxes do not touch: the model probably uses another origin.
fed-far-try = Try another alignment mode or adjust the model's offset.
fed-map-scale = { $name }: map scale factor { $scale } not applied
fed-map-scale-why = The geometry is shown at real scale (1:1).
fed-some-georef = Only some of the models are georeferenced
fed-no-georef = { $name }: no georeference
fed-crs-differ = Different coordinate systems (CRS) between the models
fed-georef-applied = Different georeferences (applied to each model)
fed-georef-differ = Different georeferences between the models
fed-georef-line = { $name }: E { $e } · N { $n } · H { $h } · rotation { $rotation }° · { $crs }
fed-site-differ = The latitude/longitude of the site differ
fed-units-differ = Different units between the models (converted automatically)
fed-units-line = { $name }: length { $length } · angle { $angle }
fed-storey-levels =
    { $count ->
        [one] { $count } storey has
       *[other] { $count } storeys have
    } different elevations (up to { $max })
fed-storey-single =
    { $count ->
        [one] { $count } storey exists
       *[other] { $count } storeys exist
    } in only one model
fed-grids-off = { $count } of { $compared } grid axes misaligned between { $a } and { $b } (up to { $max })
fed-grid-line = Grid axis { $tag }: { $distance } apart, rotated { $angle }°
nav-element-model =
    { $tooltip }
    Model: { $model }
class-chimney = Chimneys
class-complex = (complex)
fed-no-crs = CRS not given
fed-undeclared = not declared
