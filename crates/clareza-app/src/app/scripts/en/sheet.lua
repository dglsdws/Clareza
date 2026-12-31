-- Takes the fire rating of the doors to a spreadsheet and brings it back. Fill
-- in the last column in Excel, save, and read it here: what changed is reviewed
-- before it goes to the model.
local SET, NAME = "Pset_DoorCommon", "FireRating"
local HEADER = { "GlobalId", "Name", "Storey", NAME }

-- The doors, and the rating that each one has now.
local function doors()
  local found = clareza.find{
    conditions = { { field = "class", value = "IfcDoor" } },
    show = { SET .. "." .. NAME },
  }
  local rows = {}
  for i, door in ipairs(found.items) do
    local rating = door.properties and door.properties[1]
    rows[i] = { door.guid, door.name or "", door.storey or "", rating and rating.value or "" }
  end
  return rows
end

local function save()
  local rows = { HEADER }
  for _, row in ipairs(doors()) do rows[#rows + 1] = row end
  local name = clareza.write_file{
    name = "doors.xlsx",
    rows = rows,
    header = { bold = true, color = "#ffffff", fill = "#1f4e79" },
    freeze = 1,
    filter = true,
    -- The column to fill in stands out.
    columns = { { width = 26 }, { width = 50 }, { width = 16 }, { width = 16, fill = "#fff2cc" } },
  }
  return name and #rows - 1 .. " doors in " .. name
end

local function read()
  local file = clareza.read_file{ types = { "xlsx", "csv" } }
  if not file then return end
  local rows = file.sheets and file.sheets[1].rows or {}
  if not rows[1] or rows[1][1] ~= HEADER[1] or rows[1][4] ~= NAME then
    return "The first row has to be the one that was saved."
  end
  local now, changes, unknown = {}, {}, 0
  for _, row in ipairs(doors()) do now[row[1]] = row[4] end
  for i = 2, #rows do
    local guid, value = rows[i][1], tostring(rows[i][4])
    if not now[guid] then
      unknown = unknown + 1
    elseif value ~= "" and value ~= now[guid] then
      changes[#changes + 1] = {
        elements = { guid }, field = "property", set = SET, name = NAME, value = value,
      }
    end
  end
  if #changes > 0 then
    clareza.edit_model{ title = "Fire rating from " .. file.name, changes = changes }
  end
  local said = #changes .. " doors to change"
  if unknown > 0 then said = said .. "; " .. unknown .. " are not in the open models" end
  return said
end

local w = clareza.open{ title = "Doors in a spreadsheet", width = 380, height = 120 }
local function show(said)
  w:show{
    { row = {
      { button = "Save spreadsheet", action = "save" },
      { button = "Read spreadsheet", action = "read" },
    } },
    { text = said, tone = "dim" },
  }
end
show(#doors() .. " doors in the open models")

function w.action(name)
  local said = name == "save" and save() or name == "read" and read()
  if said then show(said) end
end
