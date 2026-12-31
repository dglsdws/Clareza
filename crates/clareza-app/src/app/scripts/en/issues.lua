-- One issue for each space without a name.
local rooms = clareza.find{
  conditions = {
    { field = "class", value = "IfcSpace" },
    { field = "name", op = "empty" },
  },
}
for _, room in ipairs(rooms.items) do
  clareza.create_issue{
    title = "Space without a name: " .. room.id .. " (" .. (room.storey or "no storey") .. ")",
    elements = { room.guid },
    labels = { "Spaces" },
  }
end
print(rooms.total .. " issues created")
