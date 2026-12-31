-- Doors without a fire rating, by storey. In a panel, this updates by itself
-- when the models change.
local door = { field = "class", value = "IfcDoor" }
local all = clareza.find{ conditions = { door } }
local missing = clareza.find{
  conditions = { door, { property = "FireRating", op = "empty" } },
}

-- The person clicked the button: the script runs again, with its name.
if clareza.args.action == "isolate" then
  local guids = {}
  for i, d in ipairs(missing.items) do guids[i] = d.guid end
  clareza.view_elements{ ["do"] = "isolate", elements = guids }
elseif clareza.args.action == "show_all" then
  clareza.view_elements{ ["do"] = "show" }
end

if all.total == 0 then return "No doors in the open models." end

local by_storey, storeys = {}, {}
for _, d in ipairs(missing.items) do
  local s = d.storey or "(no storey)"
  if not by_storey[s] then
    by_storey[s] = 0
    storeys[#storeys + 1] = s
  end
  by_storey[s] = by_storey[s] + 1
end
table.sort(storeys)
local rows = {}
for i, s in ipairs(storeys) do rows[i] = { s, by_storey[s] } end

local filled = all.total - missing.total
return {
  content = {
    { title = "Doors and FireRating" },
    { row = {
      { number = all.total, label = "doors" },
      { number = missing.total, label = "without FireRating",
        tone = missing.total > 0 and "warn" or "ok" },
    } },
    { progress = filled / all.total, label = "Filled in" },
    -- With none missing, the table and the button do not appear.
    #rows > 0 and { table = { columns = { "Storey", "Without FireRating" }, rows = rows } },
    { row = {
      #rows > 0 and { button = "Isolate in 3D", action = "isolate" },
      { button = "Show all", action = "show_all" },
    } },
  },
}
