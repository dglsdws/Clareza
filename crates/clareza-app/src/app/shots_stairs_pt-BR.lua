-- Nenhum ambiente pode ficar longe demais de uma escada, em linha reta.
local MAXIMO = 25 -- metros

-- O meio de cada elemento de uma classe, visto de cima.
local function meios(classe)
  local todos = {}
  for _, e in ipairs(clareza.geometry{ class = classe }.items) do
    local x, y, n = 0, 0, 0
    for _, malha in ipairs(e.meshes) do
      for _, p in ipairs(malha.points) do
        x, y, n = x + p[1], y + p[2], n + 1
      end
    end
    if n > 0 then todos[#todos + 1] = { elemento = e, x = x / n, y = y / n } end
  end
  return todos
end

local escadas = meios("IfcStairFlight")
if #escadas == 0 then return { not_checked = "os modelos não têm escadas" } end

local ambientes, problemas = meios("IfcSpace"), {}
for _, a in ipairs(ambientes) do
  local perto = math.huge
  for _, e in ipairs(escadas) do
    perto = math.min(perto, math.sqrt((a.x - e.x)^2 + (a.y - e.y)^2))
  end
  if perto > MAXIMO then
    problemas[#problemas + 1] = {
      element = a.elemento,
      text = string.format("a %.1f m da escada mais próxima", perto),
    }
  end
end
return { problems = problemas, checked = #ambientes }
