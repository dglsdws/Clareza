### Words used all over the program.

# "," or ".": how decimal numbers are written when the user has not chosen.
decimal-mark = .
# How dates are written: %d day, %m month, %Y year. The due date of an issue is typed in the same order.
date-format = %Y-%m-%d
# The letters of day, month and year, for whoever types a date: yyyy-mm-dd.
date-day = dd
date-month = mm
date-year = yyyy
close = Close
remove = Remove
copy = Copy
open-dialog = Open…
save-ifc = Save IFC
save-session = Save session
fit = Fit
selection = Selection
orthographic = Orthographic
hide = Hide
isolate = Isolate
show-all = Show all
save = Save
clear = Clear
section = Section
planes = Planes
measurement = Measurement
point-to-point = Point to point
between-elements = Between elements
elevation = Elevation
colors = Colors
model = Model
discipline = Discipline
class = Class
storey = Storey
system = System
check-all = Check all
rules = Rules
integrity = Integrity
check = Check
revisions = Revisions
table = Table
edit = Edit
tools = Tools
open-models = Open models
selected-count = { $count } selected
expand-all = Expand all
collapse-all = Collapse all
name = Name
description = Description
type = Type
ifc-models = IFC models
rename = Rename
delete = Delete
open = Open
collapse = Collapse
close-panel = Close panel
cancel = Cancel
refresh = Refresh
align-file = File coordinates
align-georef = File georeference
colors-original = Original
no-class = (No class)
no-storey = (No storey)
no-system = (No system)
no-value = (No value)
unknown = Unknown
and-word = and
or-word = or
edition-earlier = an earlier edition of the standard
edition-draft = a draft of the standard
edition-note = The file uses { $declared }, { $what }, and was read as { $schema }. The differences between the two may show up as errors.
edition-classes =
    Classes that do not exist in the final edition: { $names } ({ $total ->
        [one] { $total } entity
       *[other] { $total } entities
    }).
and-more = and { $n } more
no-model-open = No model open.
select = Select
model-not-found = model not found
value = Value
material = Material
add = Add
reclassify = Reclassify
element-count =
    { $total ->
        [one] { $total } element
       *[other] { $total } elements
    }
nothing-found = Nothing found.
and-button = AND
and-tip = The element has to pass all the filters
or-button = OR
or-tip = Passing one of the filters is enough
yes = Yes
no = No
geometry = Geometry
no-type = (No type)
not-applicable = Not applicable
passed = Passed
no-data = No data
failed-warning = Failed (warning)
failed-error = Failed (error)
isolate-failures = Isolate failures ({ $n })
focus-on = Focus: { $name }
only-failures = Only failures
filter-rules = Filter rules…
edit-dialog = Edit…
isolate-count = Isolate ({ $n })
issue-button = Issue
issue-failed-tip = Create an issue for the elements that failed
issue-element = Create issue for this element…
more-elements =
    … and { $n ->
        [one] { $n } more element
       *[other] { $n } more elements
    }
error = Error
warning = Warning
failed = Failed
checking = Checking…
file-count =
    { $total ->
        [one] { $total } file
       *[other] { $total } files
    }
error-count =
    { $n ->
        [one] { $n } error
       *[other] { $n } errors
    }
warning-count =
    { $n ->
        [one] { $n } warning
       *[other] { $n } warnings
    }
more = … and { $n } more
n-of = { $n } of { $total }
create-issue = Create issue
none-of = — of { $total }
write-failed = Could not write: { $e }
empty-value = (empty)
unnamed = no name
no-globalid = no GlobalId
no-name = (no name)
# Idioma do relatório e dos scripts de exemplo.
language-code = en

# Kinds of measure, in the unit settings.
kind-length = Length
kind-area = Area
kind-volume = Volume
kind-angle = Angle
kind-mass = Mass
kind-temperature = Temperature
kind-flow = Flow rate
kind-pressure = Pressure
kind-power = Power
kind-transmittance = Thermal transmittance

# Units of a value.
unit = Unit
unit-default = As in Settings
unit-model = From the model
unit-decimals = Decimals
unit-decimals-auto = Automatic
unit-fraction = Smallest fraction
unit-in-file = In the file: { $value }
unit-with-file = { $shown } ({ $file } in the file)
unit-step = unit of { $name }
unit-wrong = "{ $typed }" cannot be converted to the unit of the file ({ $unit })
color = Color
colors-no-system = No element is in a system of the IFC. Some programs write the system as a property: color by it.
material-of-whole = From { $whole }, which this element is part of
