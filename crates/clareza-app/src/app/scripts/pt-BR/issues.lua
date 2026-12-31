-- Uma issue para cada ambiente sem nome.
local rooms = clareza.find{
  conditions = {
    { field = "class", value = "IfcSpace" },
    { field = "name", op = "empty" },
  },
}
for _, room in ipairs(rooms.items) do
  clareza.create_issue{
    title = "Ambiente sem nome: " .. room.id .. " (" .. (room.storey or "sem pavimento") .. ")",
    elements = { room.guid },
    labels = { "Ambientes" },
  }
end
print(rooms.total .. " issues criadas")
