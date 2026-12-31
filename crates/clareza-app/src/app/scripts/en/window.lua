-- Asks for the class and the storey in a window, and lists what it finds.
local function options(field)
  local all = { "All" }
  for _, v in ipairs(clareza.values{ field = field }.items) do
    if v.value then all[#all + 1] = v.value end
  end
  return all
end

local answer = clareza.window{
  title = "List elements",
  ok = "List",
  content = {
    "Choose what goes in the list.",
    { input = "class", label = "Class", options = options("class") },
    { input = "storey", label = "Storey", options = options("storey") },
    { input = "isolate", label = "Isolate in 3D", value = false },
  },
}
-- Closed or canceled.
if not answer then return end

local conditions = {}
for _, field in ipairs{ "class", "storey" } do
  local value = answer.values[field]
  if value ~= "All" then
    conditions[#conditions + 1] = { field = field, value = value }
  end
end
local found = clareza.find{ conditions = conditions }

if answer.values.isolate and found.total > 0 then
  local guids = {}
  for i, e in ipairs(found.items) do guids[i] = e.guid end
  clareza.view_elements{ ["do"] = "isolate", elements = guids }
end
return found
