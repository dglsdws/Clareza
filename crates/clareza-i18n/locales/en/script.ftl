script-no-program = the clareza program, where scripts run, is missing next to this one
script-only-reads = a panel or a section only queries until the person clicks one of its buttons. Do this when clareza.args.action says which one
script-crashed = the script crashed
script-bad-screen = in the screen the script returned, { $e }
script-window-gone = the window is no longer attending this script
script-running = Running…
script-result-here = The result appears here.
script-open = Open script
script-open-failed = Could not open the script: { $e }
script-save = Save script
script-save-failed = Could not save the script: { $e }
script-export = Export result
script-export-name = result.{ $ext }
script-export-failed = Could not export the result: { $e }
script-stop = Stop
script-run = Run
script-run-tip = Ctrl+Enter. What it changes in the project is undone with a single Ctrl+Z. What it changes in the models, you review before applying.
script-examples = Examples
script-example-tip = Replaces what is written
script-save-dialog = Save…
ext-save-as = Save as extension…
ext-save-as-tip = A button in the Extensions tab or in the right-click menu
script-functions = Functions
script-functions-tip = What a script can call
script-ai-since = An AI script has been running for { $secs } s
script-ext-since = An extension has been running for { $secs } s
script-since = Running for { $secs } s
script-hint = Write or paste a script in Lua, or start from one of the examples.
script-unfinished = Did not finish
script-finished = Finished
script-took = in { $time } ms
script-took-long = in { $time }
script-copy-tip = Everything below, as text
script-omitted =
    { $n } more { $n ->
        [one] line
       *[other] lines
    } of print left out: they went over the limit.
script-read = Read
script-view = Change the view
script-project = Change the project
script-models = Change the models
script-n-changes = { $all } changes by a script
script-models-failed = the changes to the models could not be made: { $e }
script-model-closed = a model the script changed was closed or reloaded
script-all-closed = the models were closed while the script was running
script-one-change = 1 change in the project. Undo it with Ctrl+Z.
script-split-changes = { $n } changes in the project. Undo them with Ctrl+Z.
script-many-changes = { $n } changes in the project. A single Ctrl+Z undoes them all.
script-nothing-new = Nothing changed in the models: the data was already like that.
script-models-untouched = Nothing was changed in the models.
script-undone = What it had already changed was undone.
script-partly-kept = You changed the project while it was running: part of what it did stays, and can be undone with Ctrl+Z.
script-data-big = the data is too large
script-table-deep = the table has too many levels, or contains itself
script-type-out = a value of type { $kind } cannot leave the script
script-number-out = an infinite or invalid number cannot leave the script
script-key-out = a table with a key of type { $kind } cannot leave the script
script-bad-date = “{ $text }” is not a date: use 2026-12-31 or 31/12/2026
script-too-long = the script went over the limit of { $n } s and was interrupted
script-too-slow = the script took more than { $n } s, counting what it asked Clareza to do, and was interrupted
script-too-many = the script reached the limit of changes in one run ({ $max }, or fewer when they are very large)
script-message-cut = message cut or too large
script-no-function = the function { $name } does not exist
script-process-died = the script brought down the process it ran in and was closed
script-stopped-by-user = stopped by the user
script-answer-of = answer of { $name }: { $e }
script-start-failed = the script could not be started: { $e }
script-memory = the script went over the memory limit of { $n } MB
script-program-closed = the program was closed
script-mark = {""} (script)
script-example-count = Elements by storey and class
script-example-doors = Doors without a fire rating
script-example-names = Spaces with repeated names
script-example-issues = Issue for each space without a name (changes the project)
script-example-number = Number the doors by storey (changes the models)
script-example-window = Ask first, in a window
script-example-panel = Summary with numbers and buttons, for a panel
script-example-chart = Window with a chart, which stays open
script-example-axes = Axes of beams and columns, drawn in 3D
script-example-sheet = Doors to a spreadsheet and back (changes the models)
script-fn-print = print(...)
script-fn-print-about = Shows a text or value in the result.
script-fn-dates = clareza.today() and clareza.now()
script-fn-dates-about = Today's date; date and time.
script-fn-days = clareza.days(from, to)
script-fn-days-about = Days between two dates: 2026-12-31 or 31/12/2026.
script-fn-return = return value
script-fn-return-about = Shows the value in the result. A list becomes a table; to choose the columns, use return {"{"} columns = {"{"}...{"}"}, rows = {"{"}...{"}"} {"}"}.
script-fn-content = return {"{"} content = {"{"}...{"}"} {"}"}
script-fn-content-about = Shows a screen made of blocks, in order: a text, or {"{"} title = {"}"}, {"{"} text = , tone = {"}"}, {"{"} fields = {"{"} {"{"}name, value{"}"}, ... {"}"} {"}"}, {"{"} table = {"}"}, {"{"} number = , label = {"}"}, {"{"} progress = 0.5, label = {"}"}, {"{"} button = , action = , value = , confirm = {"}"}, {"{"} input = , label = , value = , options = {"{"}...{"}"}, lines = , action = {"}"}, {"{"} row = {"{"}...{"}"} {"}"}, {"{"} group = , content = {"{"}...{"}"} {"}"} and {"{"} line = true {"}"}. tone: ok, warn, error, dim or accent.
script-fn-check = return {"{"} problems = {"{"}...{"}"} {"}"}
script-fn-check-about = What a check of an extension found, for Check all and the report. Each problem has text = and, if it is about elements, element = or elements = (as the functions give them, or the GlobalId). Optional: warning = true, so that it does not fail; id =, what tells it apart in the next run; model =, the file. Beside problems: checked =, how many it looked at, and note =. If it could not be checked: return {"{"} not_checked = "why" {"}"}.
script-fn-args = clareza.args
script-fn-args-about = When the person clicks a button on the screen, the script runs again with clareza.args.action (which button), clareza.args.value and clareza.args.values (the fields). In a section of the properties, clareza.args.element is the element (guid, model, class, name).
script-fn-window = clareza.window{"{"} title = , content = {"{"}...{"}"}, ok = , cancel = {"}"}
script-fn-window-about = Opens a window with the same blocks and waits. Returns {"{"} action = , value = , values = {"}"}, or nil if the person closes it. action is "ok" for the main button; ok = false hides it.
script-fn-open = local w = clareza.open{"{"} title = , width = , height = , content = {"{"}...{"}"} {"}"}
script-fn-open-about = Opens a window that stays, and the script goes on while it is open. Without content, all of it is for drawing; among the blocks, the drawing goes in {"{"} canvas = true, height = {"}"}. What happens in it calls the functions you define: w.draw(), w.update(seconds), w.action(name, value, values), w.mousepressed(x, y, button), w.mousereleased, w.mousemoved(x, y, dx, dy), w.wheelmoved(dx, dy), w.keypressed(key), w.keyreleased, w.textinput(text), w.resize(width, height), w.focus(on), w.changed() (the project or the selection changed) and w.quit(). There are also w:show{"{"}...{"}"} (other blocks), w:set_title(text), w:redraw(), w:close(), w.width, w.height and w.values. draw, update, resize and changed can only query.
script-fn-graphics = clareza.graphics
script-fn-graphics-about = Draws, inside w.draw: setColor(r, g, b, a) from 0 to 1, setLineWidth, line, polygon, rectangle, circle, ellipse, arc, points, print(text, x, y), printf(text, x, y, width, "center"), clear, setScissor, push, pop, translate, scale and rotate. Shapes start with "fill" or "line". newImage("file.png") reads an image of the folder of the extension, and draw(image, x, y, angle, scale) shows it. newFont(size) and setFont change the letters; getFont():getWidth(text) measures them. getTheme() gives the colors of the program: background, text, dim, line, accent, ok, warn, error and dark.
script-fn-draw3d = w:draw_3d{"{"} {"{"} line = {"{"}...{"}"} {"}"}, ... {"}"}
script-fn-draw3d-about = Draws over the model, in place of what this window had drawn there. Points are {"{"} x, y, z {"}"}, in meters. Each item is one of these: {"{"} line = points, width = , closed = {"}"}, {"{"} point = , size = {"}"}, {"{"} face = points, holes = {"}"}, {"{"} points = , triangles = , colors = {"}"} (as clareza.geometry gives), {"{"} text = , at = , size = , background = {"}"} or {"{"} elements = , model = {"}"}, which changes the color of elements. All take color ("#ff8000" or {"{"} r, g, b {"}"} from 0 to 1) and alpha. on_top = true draws in front of the model; light = false keeps the exact color of a face; id is the name for w:pick. Gives the elements that were not found. It all goes away with the window.
script-fn-pick = w:pick{"{"} what = , text = , keep = {"}"}
script-fn-pick-about = The next click in the 3D view goes to w.picked(hit), which you define. what is "element", "point" (which snaps to corners) or "item" (what was drawn with an id). hit has point and, of the element, guid, id, class, name and model, or item. With Esc, hit is nil. keep = true goes on until Esc. text says what to click. w:stop_picking() gives up. It only works in response to the person.
script-fn-hands = clareza.mouse, clareza.keyboard and clareza.timer
script-fn-hands-about = For a window that stays: mouse.getPosition(), mouse.isDown(1), keyboard.isDown("shift"), timer.getTime() and timer.getDelta().
script-fn-read = clareza.read_file{"{"} types = {"{"} "csv", "xlsx" {"}"} {"}"}
script-fn-read-about = Asks for a file and gives what is in it. The person chooses it: the script only knows its name. A spreadsheet (.csv, .xlsx) gives {"{"} name = , sheets = {"{"} {"{"} name = , rows = {"}"} {"}"} {"}"}, with the empty cells as ""; any other gives {"{"} name = , text = {"}"}. The cells of a .csv are always texts, and the dates of an .xlsx come as 2026-12-30. as_text = true gives a .csv as text. nil if the person gives up. It only works in response to the person. On the command line, --read says which one.
script-fn-write = clareza.write_file{"{"} name = "doors.xlsx", rows = {"}"}
script-fn-write-about = Asks where to save a file and gives its name, or nil if the person gives up. What goes in it is text = , rows = (a list of rows, each a list of cells) or sheets = {"{"} {"{"} name = , rows = {"}"}, ... {"}"}. In an .xlsx, columns, header, freeze, filter and merge give its look, and a cell can be {"{"} value = , bold = true {"}"}. It does not write programs or what is open in Clareza. It only works in response to the person. On the command line, --write says where.
script-fn-settings = clareza.load_settings() and clareza.save_settings(table)
script-fn-settings-about = What the extension keeps from one time to the next, on this computer: up to 1 MB. load_settings gives an empty table while nothing was saved. save_settings replaces everything, and only works in response to the person.
script-fn-json = clareza.json.decode(text) and clareza.json.encode(value, true)
script-fn-json-about = From JSON to a table and back. true writes one field per line. A null inside a list becomes clareza.null.
script-fn-require = require("common.texts")
script-fn-require-about = Runs common/texts.lua (or common/texts/init.lua), from the same folder, once, and gives what it returned. This is how to use a library written in Lua: put its files in the folder. Only in extensions and on the command line.
script-done = done.
script-rows =
    { $n } { $n ->
        [one] row
       *[other] rows
    }
script-use-copy = (use Copy)
script-line = line { $line }
script-line-of = { $file }, line { $line }
script-require-name = require needs the name of a file, such as require("common.texts")
script-load-big = the code given to load is too big: up to { $n } MB
script-load = load needs a text with code in Lua, or a function that gives it in pieces
script-circle = these files call each other in a circle: { $files }
script-no-file = there is no { $file } in the folder of the script
script-no-files = require only works in an extension that is already saved, or on the command line, where the script has a folder
script-missing = clareza.{ $name } does not exist

# Mistakes in the screen made by a script. $at: where it was ("block 2 (button)"); names such as tone and rows are part of the language.
content-beside = { $key } cannot be beside content
content-text = { $at }: { $key } must be a text
content-long = { $at }: { $key } is too long; use a table
content-flag = { $at }: { $key } must be true or false
content-tone = { $at }: tone can be { $names }
content-deep = { $at }: too many groups, one inside the other
content-block = block { $n }
content-many = there are too many blocks (the limit is { $max }); for many items, use a table
content-heavy = there is too much text (the limit is { $max } letters); for many items, use a table
content-table-big = the table is too big (the limit is { $columns } columns and { $cells } cells)
content-table-heavy = the tables have too much text (the limit is { $max } MB)
content-two = { $at }: { $a } and { $b } are separate blocks
content-which = { $at }: say what it is. It can be { $names }
content-no-key = { $at }: there is no { $key }
content-has-keys = { $at }: there is no { $key }. There are { $names }
content-progress = { $at }: progress goes from 0 to 1
content-table = { $at }: table is a list, or columns and rows
content-field-name = { $at }: the name of the field is missing
content-field-twice = { $at }: there is already a field "{ $name }"
content-options = { $at }: options is a list of texts
content-lines = { $at }: lines goes from 1 to 40
content-canvas = { $at }: only one drawing, and only in a window opened with clareza.open
content-height = { $at }: the width and the height are numbers from 1 to 10000
content-value = { $at }: value is a text, a number, or true and false
content-field = { $at }: each field is {"{"} name, value {"}"}, with an optional tone
ask-table = clareza.window takes a table: clareza.window{"{"} title = , content = {"}"}
ask-from-ai = a script written by the AI does not open windows: hand over what matters with return

## A script with open windows
live-open-table = clareza.open takes a table: clareza.open{"{"} title = , width = , height = {"}"}
live-only-draws = drawing only works inside the function draw of a window
live-number = { $name } must be a number
live-color = a color is three or four numbers from 0 to 1: red, green, blue and opacity
live-mode = the first argument is "fill" or "line"
live-points = this needs at least { $n } points, as x, y, x, y…
live-push = too many graphics.push without a graphics.pop
live-pop = there is a graphics.pop without a graphics.push
live-corners = a filled shape can have up to { $n } points
live-too-much = there is too much to draw at once
live-yield = coroutine.yield only works inside a coroutine of the script
live-many-windows = a script can have up to { $n } windows open
live-closing = a window cannot open another one while it closes
live-only-asks = { $name } only works in response to the person, such as a click, a key or a button
live-withdrawn = The authorization of this extension was withdrawn, and what it was doing ended.
live-ended = The script stopped working. Its windows no longer answer.
live-again = Open again
live-clear = Clear

## What a script draws over the model
draw3d-list = draw_3d takes a list of things to draw: w:draw_3d{"{"} {"{"} line = {"{"}...{"}"} {"}"}, ... {"}"}
draw3d-item = draw_3d, item { $n }: { $error }
draw3d-kind = each item is a table with one of these: { $kinds }
draw3d-key = “{ $key }” does not go with { $kind }, only: { $names }
draw3d-points = this needs a list of at least { $n } points, each one {"{"} x, y, z {"}"} in meters
draw3d-point = a point is {"{"} x, y, z {"}"}, in meters
draw3d-color = a color is three or four numbers from 0 to 1, or a text such as "#ff8000"
draw3d-number = { $key } must be a number greater than 0, up to { $most }
draw3d-yes = { $key } must be true or false
draw3d-flat = this outline has no area
draw3d-triangles = triangles is a list of three positions in points, starting from 1
draw3d-colors = colors needs one color for each of the { $n } points
draw3d-elements = elements is a list of GlobalIds or ids of the file (#123), and model is the name of the file
draw3d-text = a text needs the words in text and the point in at
draw3d-id = id must be a text or a number
draw3d-too-much = there is too much to draw over the model
live-image = newImage takes the name of a PNG in the folder of the extension, and draw takes what newImage gave
live-picked = define the function picked of the window before calling pick
live-in-3d = Drawing in 3D
live-in-3d-tip = Shows or hides what this window drew over the model
pick-table = pick takes a table: w:pick{"{"} what = "element", text = "Choose a column" {"}"}
pick-what = what must be "element", "point" or "item"
pick-script = Script
pick-element = click an element
pick-point = click a point
pick-item = click something in the drawing

# Files that a script reads and writes, chosen by the user.
sheet-bad = this is not an Excel spreadsheet, or it is damaged
sheet-big = too big: up to { $n } cells, counting the empty ones in the middle
sheet-options-long = { $at }: the options, together, can have up to { $n } letters
sheet-options-comma = { $at }: an option cannot have a comma
sheet-name = Sheet
file-table = { $at } takes a table
file-types = { $at }: types is a list such as {"{"} "csv", "xlsx" {"}"}
file-not-read = could not read { $name }: { $e }
file-not-written = could not save { $name }: { $e }
file-big = it has more than { $n } MB
file-not-text = it is not a text or a spreadsheet
file-inside = { $at } takes text, rows or sheets: one of them
file-rows = { $at }: rows is a list of rows, and each row a list of texts, numbers or true and false
file-runs = { $name } is a type of file that the computer can run, and a script cannot write it
file-text-in-sheet = { $name } is a spreadsheet: use rows or sheets instead of text
file-formula = this text has a cell with a formula. In { $name }, use rows in place of text: each cell is written as it is
file-csv-one = { $name } only has room for one sheet: use .xlsx
file-sheet-kinds = { $name }: a spreadsheet is saved as .xlsx or .csv
file-many-canceled = the user canceled the choice of the file several times
file-is-open = { $name } is open in Clareza: choose another name
file-ai = a script of an AI cannot choose files
file-read-title = Open file
file-write-title = Save file
file-kinds = Files
json-bad = this is not JSON: { $e }
settings-only-extension = only an extension that is already saved keeps settings
settings-table = clareza.save_settings takes a table
settings-big = the settings are larger than { $n } MB
settings-failed = could not save the settings: { $e }
picture-only-extension = images only work in an extension that is already saved
picture-many = too many images: they add up to more than { $n } million pixels
