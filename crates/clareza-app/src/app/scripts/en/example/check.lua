-- Goes into "Check all": two spaces on the same storey cannot have the same
-- name. It gives back the problems it found.
local rooms = clareza.find{ conditions = { { field = "class", value = "IfcSpace" } } }
if rooms.total == 0 then return { not_checked = "the models have no spaces" } end

local groups, order = {}, {}
for _, room in ipairs(rooms.items) do
  local name = room.name or ""
  local key = (room.model or "") .. "|" .. (room.storey or "") .. "|" .. name
  if name ~= "" then
    if not groups[key] then
      groups[key] = {}
      order[#order + 1] = key
    end
    table.insert(groups[key], room)
  end
end

local problems = {}
for _, key in ipairs(order) do
  local group = groups[key]
  if #group > 1 then
    problems[#problems + 1] = {
      elements = group,
      text = #group .. " spaces called " .. group[1].name .. " on " .. (group[1].storey or "no storey"),
    }
  end
end
return { problems = problems, checked = rooms.total }
