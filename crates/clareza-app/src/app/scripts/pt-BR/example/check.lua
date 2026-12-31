-- Entra em "Verificar tudo": dois ambientes do mesmo pavimento não podem ter o
-- mesmo nome. Devolve os problemas que encontrou.
local rooms = clareza.find{ conditions = { { field = "class", value = "IfcSpace" } } }
if rooms.total == 0 then return { not_checked = "os modelos não têm ambientes" } end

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
      text = #group .. " ambientes com o nome " .. group[1].name .. " em " .. (group[1].storey or "nenhum pavimento"),
    }
  end
end
return { problems = problems, checked = rooms.total }
