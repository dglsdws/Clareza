-- Numbers the doors of each storey in the Tag attribute: D01-001, D01-002...
local floors, order = {}, {}
local doors = clareza.find{ conditions = { { field = "class", value = "IfcDoor" } } }
for _, door in ipairs(doors.items) do
  local storey = door.storey or "(no storey)"
  if not floors[storey] then
    floors[storey] = {}
    order[#order + 1] = storey
  end
  table.insert(floors[storey], door)
end
table.sort(order)

for f, storey in ipairs(order) do
  for n, door in ipairs(floors[storey]) do
    clareza.edit_model{
      title = "Number the doors",
      changes = {
        {
          elements = { door.guid },
          field = "attribute",
          name = "Tag",
          value = string.format("D%02d-%03d", f, n),
        },
      },
    }
  end
end
print(doors.total .. " doors on " .. #order .. " storeys")
