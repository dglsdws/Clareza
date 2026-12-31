discipline-architecture = Architecture
discipline-structure = Structure
discipline-plumbing = Plumbing
discipline-mechanical = Mechanical (HVAC)
discipline-electrical = Electrical
discipline-fire = Fire protection
discipline-other = Other
window-geometry-failures =
    { $count ->
        [one] { $count } geometry failure
       *[other] { $count } geometry failures
    }
window-cut-short =
    { $count ->
        [one] Incomplete file
       *[other] { $count } incomplete files
    }
window-no-geometry = no geometry
window-geometry-in-parts = geometry in the parts
window-select-openings =
    { $count ->
        [one] Select { $count } door, window or glazing
       *[other] Select { $count } doors, windows and glazing
    }
window-select-spaces =
    { $count ->
        [one] Select { $count } space
       *[other] Select { $count } spaces
    }
window-read-interrupted = reading was interrupted
window-models-and-sessions = IFC models and sessions
window-set-name = Selection { $number }
window-save-set = Save selection set { $name }
window-error = Error: { $err }
window-dismiss = Dismiss
window-no-model = No model open. Use File › Open or drop .ifc/.ifczip files on the window.
window-model-summary = { $name } · { $schema } · { $elements } elements · { $triangles } triangles · { $time }
window-models-summary = { $models } models · { $elements } elements · { $triangles } triangles
window-meshless =
    { $meshless ->
        [one] { $meshless } element without its own geometry is
       *[other] { $meshless } elements without their own geometry are
    } included in the table, rules and search
window-model-line = { $name } · { $schema } · { $elements } elements · { $time }
window-nothing-to-isolate = Nothing to isolate: these elements have no geometry
window-measure-second-point = Measure: click the 2nd point (Esc cancels)
window-measure-first-point = Measure: click the 1st point
window-measure-second-element = Measure: click the 2nd element (Esc cancels)
window-measure-first-element = Measure: click the 1st element
window-measure-elevation = Z elevation: hover to read it, or click to pin it
window-measure-coordinates = Coordinates: hover to read them, or click to pin them
window-click-to-see = Click to see the elements
window-unsaved-ifc = Unsaved IFC changes (Ctrl+S)
window-click-an-element = Click an element in 3D or in the navigator.
window-selected-and-class = { $count } selected  ·  { $sub }
window-previous-version = Previous version (read-only)
window-no-renderer = wgpu renderer not available
window-identification = Identification
window-dimensions = Dimensions
window-stated = Stated in the IFC, in { $s }
window-measured = Not stated in the IFC; measured from the shape of the element
window-space = Space
window-attribute-missing = Empty, but the standard requires it
window-location = Location
window-quantities = Quantities
window-from-type = { $set } (from type)
window-materials = Materials
window-classifications = Classifications
window-systems = Systems and groups
window-panel-count = { $count } panels
window-tab-tip =
    { $name }
    Drag to move; right-click for options
window-dock-left = Left
window-dock-right = Right
window-dock-top = Top
window-dock-bottom = Bottom
window-move-panel = Move panel
window-move-group = Move group
walk-place = Click a floor to start walking
walk-place-help = Esc: cancel
walk-flying = Flying  ·  { $speed }
walk-flying-help = W A S D: move  ·  E Q: up and down  ·  right button: look  ·  Shift: fast  ·  wheel: speed  ·  Esc: exit
walk-no-floor = Walking  ·  { $speed }  ·  no floor below
walk-no-floor-help = The height is kept until there is a floor. Double-click a floor: go there  ·  Esc: exit
walk-walking = Walking  ·  { $speed }
walk-walking-help = W A S D: move  ·  right button: look  ·  Shift: run  ·  wheel: speed  ·  double-click: go there  ·  Esc: exit
window-extension-gone = The extension of this panel is off, was removed from the folder or has an error.
window-manage-extensions = Manage extensions
window-open-a-model = Open a model.
window-extension = Extension { $name }
window-data-changed = The data has changed
window-not-finished = Did not finish: { $e }
window-undo = Undo
window-redo = Redo
window-redone = Redone: { $label }
window-undone = Undone: { $label }
window-from-extension = From the extension { $name }
window-from-script = From the script you ran
pane-models = Models
pane-tree = Tree
pane-sets = Selections
pane-views = Views
pane-checks = Summary
pane-clashes = Clashes
pane-issues = Issues
pane-properties = Properties
window-reading = Reading file…
window-geometry = Geometry { $done }/{ $total }
window-indexing = Indexing properties…
view-iso = Isometric
view-top = Top
view-bottom = Bottom
view-front = Front
view-back = Back
view-left = Left
view-right = Right
cube-top = TOP
cube-bottom = BOTTOM
cube-front = FRONT
cube-back = BACK
cube-left = LEFT
cube-right = RIGHT
compass-north = N
compass-east = E
compass-south = S
compass-west = W
window-mcp-failed = MCP: could not be turned on
window-mcp-on = MCP on
window-mcp-tip = What the AI asked for, and how to turn it off
window-running = Running "{ $name }"
window-stop = Stop
window-stop-tip = Whatever it had already changed is undone
window-failed-to-open =
    Clareza could not open its window.

    This computer's graphics may lack what the 3D needs. Updating the graphics driver usually solves it.

    Details: { $error }
window-menu-title = Add Clareza to the applications menu?
window-menu-about = It shows up in the menu with its icon, and .clz sessions open with a double click.
window-menu-note = You can change this later in Settings › Appearance.
window-menu-yes = Add
window-menu-no = Not now
window-menu-failed = The applications menu could not be changed: { $error }
file-info = File information
file-info-tip = Header of the file, coordinates, people, organizations and programs
file-info-lines = One per line
file-info-people = People
file-info-organizations = Organizations
file-info-programs = Programs
file-info-role = Role
file-info-role-tip = Adds a role, such as architect or client
file-info-postal = Postal address
file-info-postal-tip = Adds a street address
file-info-contact = Contact
file-info-contact-tip = Adds telephone, email and web page
file-info-new = new
file-info-remove = Remove
file-info-keep = Do not remove
file-info-schema-tip = Says how programs must read the file. Changing it does not convert the data: a wrong value makes the whole file be read wrongly.
file-info-more = Show more ({ $count })
file-info-apply = Apply
file-info-apply-tip = Changes the open model. The file changes when you save.
file-info-step = Edit the file information
coord-title = Coordinates
coord-none = This file has no georeference: it does not say where it is on the map.
coord-create = To create one, fill in the coordinate system, the easting and the northing.
coord-crs = Coordinate system (CRS)
coord-crs-about = Map system of the coordinates, such as EPSG:31983
coord-eastings = Easting
coord-northings = Northing
coord-height = Height
coord-map-about = Position on the map of the origin of the file
coord-rotation = Rotation
coord-rotation-about = From East to the X axis of the file, counterclockwise
coord-scale = Scale
coord-scale-about = From the lengths of the file to those of the map, besides the change of units. Clareza draws without it.
coord-latitude = Latitude of the site
coord-longitude = Longitude of the site
coord-site-about = In decimal degrees; South and West are negative
coord-elevation = Elevation of the site
coord-elevation-about = Of the reference point of the site, above sea level
coord-true-north = True north
coord-true-north-about = From the Y axis of the file, clockwise. When the file does not say it, it is the Y axis itself.
coord-distance = Distance from the origin
coord-distance-about = From the origin of the file to the center of the model. Far away, some programs show the geometry shaking or out of place.
coord-distance-value = { $distance } (center of the model at { $at })
coord-not-number = { $name }: “{ $text }” is not a number
coord-needs-value = { $name } cannot be empty
coord-unknown = there is no coordinate “{ $name }”; there are: { $names }
position-in-file = Position in the file
position-none = { $name } has no position adjustment to write
position-which-crs = this file has no georeference, and the open models do not say which coordinate system to use: fill it in under Coordinates, in File information
position-new-georef = The file had no georeference: it gets one, in { $crs }, the system of the other models.
position-keeps-georef = The georeference of the file stays as it is: on the map, the model moves along.
position-next-file = The next file from the author goes back to the old position, until it is corrected in the program where it was modeled.
position-write = Write to the IFC…
position-write-tip = Puts this position in the file, so that any program opens it here
position-title = Write the position to the IFC
position-by-file = The model moves in its own coordinates, with everything in it.
position-by-map = What changes is where the file says it is on the map. The geometry stays as it is.
position-after = On screen nothing moves, and the adjustment goes back to zero. The file only changes with Save IFC, and Ctrl+Z undoes it.
position-step = Write the position of { $name }
position-write-ok = Write
position-before = Before
position-now = After
window-material-whole-tip = This element has no material of its own
window-color-tip = In the file, the style of the shape comes before the color of the material. Without either, Clareza uses a color for the class.
