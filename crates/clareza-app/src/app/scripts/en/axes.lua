-- The line of each beam and column, drawn over the model. Click one to see its
-- length and its section. When the window closes, the drawing goes away.
local bars, drawing = {}, {}
for _, class in ipairs{ "IfcBeam", "IfcColumn" } do
  for _, e in ipairs(clareza.axes{ class = class }.items) do
    if e.axis then
      bars[e.guid] = e
      drawing[#drawing + 1] = {
        line = e.axis,
        color = class == "IfcBeam" and "#2f80ed" or "#eb5757",
        on_top = true,
        id = e.guid,
      }
    end
  end
end
if #drawing == 0 then return "The open models have no beams or columns." end

local w = clareza.open{ title = "Axes", width = 330, height = 220 }

-- Everything again, with this bar highlighted and the others faded.
local function show(bar)
  local all = {}
  for i, line in ipairs(drawing) do
    line.alpha = bar and 0.25 or 1
    all[i] = line
  end
  local content = {
    #drawing .. " beams and columns",
    { button = "Choose one in 3D", action = "choose" },
  }
  if bar then
    local a, b = bar.axis[1], bar.axis[#bar.axis]
    local length = string.format("%.2f m", bar.length)
    all[#all + 1] = { line = bar.axis, color = "#f2c94c", width = 6, on_top = true }
    all[#all + 1] = {
      text = length,
      at = { (a[1] + b[1]) / 2, (a[2] + b[2]) / 2, (a[3] + b[3]) / 2 },
      size = 15,
    }
    local section = bar.sections[1]
    content[#content + 1] = { fields = {
      { "Name", bar.name or "" },
      { "Length", length },
      { "Section", section and section.name or "not in the file" },
    } }
  end
  w:draw_3d(all)
  w:show(content)
end
show()

function w.action() w:pick{ what = "item", text = "Click a line" } end

function w.picked(hit)
  if hit then show(bars[hit.item]) end
end
