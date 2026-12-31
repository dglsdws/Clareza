-- Numera as portas de cada pavimento no atributo Tag: P01-001, P01-002...
local floors, order = {}, {}
local doors = clareza.find{ conditions = { { field = "class", value = "IfcDoor" } } }
for _, door in ipairs(doors.items) do
  local storey = door.storey or "(sem pavimento)"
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
      title = "Numerar as portas",
      changes = {
        {
          elements = { door.guid },
          field = "attribute",
          name = "Tag",
          value = string.format("P%02d-%03d", f, n),
        },
      },
    }
  end
end
print(doors.total .. " portas em " .. #order .. " pavimentos")
