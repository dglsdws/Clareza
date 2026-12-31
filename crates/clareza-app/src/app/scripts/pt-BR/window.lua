-- Pergunta a classe e o pavimento numa janela, e lista o que encontrar.
local function options(field)
  local all = { "Todos" }
  for _, v in ipairs(clareza.values{ field = field }.items) do
    if v.value then all[#all + 1] = v.value end
  end
  return all
end

local answer = clareza.window{
  title = "Listar elementos",
  ok = "Listar",
  content = {
    "Escolha o que entra na lista.",
    { input = "class", label = "Classe", options = options("class") },
    { input = "storey", label = "Pavimento", options = options("storey") },
    { input = "isolate", label = "Isolar no 3D", value = false },
  },
}
-- Fechou ou cancelou.
if not answer then return end

local conditions = {}
for _, field in ipairs{ "class", "storey" } do
  local value = answer.values[field]
  if value ~= "Todos" then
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
