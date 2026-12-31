-- Portas sem resistência ao fogo, por pavimento. Num painel, isto se atualiza
-- sozinho quando os modelos mudam.
local door = { field = "class", value = "IfcDoor" }
local all = clareza.find{ conditions = { door } }
local missing = clareza.find{
  conditions = { door, { property = "FireRating", op = "empty" } },
}

-- A pessoa apertou o botão: o script roda de novo, com o nome dele.
if clareza.args.action == "isolate" then
  local guids = {}
  for i, d in ipairs(missing.items) do guids[i] = d.guid end
  clareza.view_elements{ ["do"] = "isolate", elements = guids }
elseif clareza.args.action == "show_all" then
  clareza.view_elements{ ["do"] = "show" }
end

if all.total == 0 then return "Nenhuma porta nos modelos abertos." end

local by_storey, storeys = {}, {}
for _, d in ipairs(missing.items) do
  local s = d.storey or "(sem pavimento)"
  if not by_storey[s] then
    by_storey[s] = 0
    storeys[#storeys + 1] = s
  end
  by_storey[s] = by_storey[s] + 1
end
table.sort(storeys)
local rows = {}
for i, s in ipairs(storeys) do rows[i] = { s, by_storey[s] } end

local filled = all.total - missing.total
return {
  content = {
    { title = "Portas e FireRating" },
    { row = {
      { number = all.total, label = "portas" },
      { number = missing.total, label = "sem FireRating",
        tone = missing.total > 0 and "warn" or "ok" },
    } },
    { progress = filled / all.total, label = "Preenchidas" },
    -- Sem nenhuma faltando, a tabela e o botão não aparecem.
    #rows > 0 and { table = { columns = { "Pavimento", "Sem FireRating" }, rows = rows } },
    { row = {
      #rows > 0 and { button = "Isolar no 3D", action = "isolate" },
      { button = "Mostrar tudo", action = "show_all" },
    } },
  },
}
