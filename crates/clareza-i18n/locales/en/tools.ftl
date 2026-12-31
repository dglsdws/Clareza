tools-box = Box
tools-planes-on = Planes { $planes }
tools-measurement-count =
    { $n ->
        [one] { $n } measurement
       *[other] { $n } measurements
    }
tools-minimize-tip =
    Minimize: whatever is on stays on.
    Ctrl+3 hides the panel
tools-minimize = Minimize
tools-open-one-tip =
    { $tool } · { $detail }
    Click to open
tools-open-tip = Open the panel
tools-show-box = Box and handles in 3D
tools-show-box-tip = The handles can be dragged directly in 3D
tools-real-elevations = Real elevation: { $from } … { $to }
tools-invert-tip = The { $side } side stays visible. Click to invert
tools-invert = Invert side
tools-real-elevation = Real Z elevation: { $z }
tools-second-point = Click the 2nd point (Esc cancels).
tools-first-point = Click the 1st point.
tools-second-element = Click the 2nd element (Esc cancels).
tools-first-element = Click the 1st element.
tools-hover-elevation = Hover to read the elevation; click to pin it.
tools-hover-coordinates = Hover to read the coordinates; click to pin them.
tools-copy-line = Copy the three numbers, in meters
tools-copy-places = Copy all the points
tools-copy-places-tip = As a table, in meters, to paste in a spreadsheet
tools-under-cursor = Under the cursor: Z = { $z }
tools-intersection = { $distance } (intersection)
tools-property-filter = Filter Pset or property…
tools-no-values = No values found to color.
tools-legend-tip = Click to select; right-click to isolate or hide
tools-drag-tip = Drag to move the panel
tools-turn-off = Turn off { $tool }
tools-metres-tip = { $name }, in meters. Click to type
tools-min = Minimum
tools-range-tip = Drag one end, or the middle to move both
tools-max = Maximum
align-note-same =
    { $n ->
        [one] { $n } common grid line already matched
       *[other] { $n } common grid lines already matched
    }.
align-note-axes =
    Fitted in plan by { $n ->
        [one] { $n } common grid line
       *[other] { $n } common grid lines
    }.
align-note-point = Fitted by one point.
align-note-points = Fitted by two points, rotated { $degrees }°.
align-step-from = 1 of 2 · Click a corner of { $moving }
align-step-to = 2 of 2 · Click the same corner in { $target }
align-step-turn = Fitted. If it looks rotated, click another corner of { $moving }, far from the first
align-step-turn-to = Now the same corner in { $target }, to rotate
align-esc-cancel = Esc to cancel
align-esc-finish = Esc to finish
align-esc-back = Esc to go back
align-note-off = Still off: { $names }.
tools-color-property = Color by property
tools-drawing = Drawing
tools-drawing-note = Made by an extension or script, over the model. To show it again, use “Drawing in 3D” in its window.
