-- Spaces with the same name on the same storey.
local groups = {}
local rooms = clareza.find{ conditions = { { field = "class", value = "IfcSpace" } } }
for _, room in ipairs(rooms.items) do
  local key = (room.storey or "") .. "|" .. (room.name or "(no name)")
  groups[key] = groups[key] or {}
  table.insert(groups[key], room)
end

local repeated = {}
for _, group in pairs(groups) do
  if #group > 1 then
    for _, room in ipairs(group) do repeated[#repeated + 1] = room end
  end
end
print(rooms.total .. " spaces, " .. #repeated .. " with a repeated name")
return repeated
