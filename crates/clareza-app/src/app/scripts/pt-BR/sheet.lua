-- Leva a resistência ao fogo das portas para uma planilha e traz de volta.
-- Preencha a última coluna no Excel, salve e leia aqui: você revisa o que mudou
-- antes de ir para o modelo.
local SET, NAME = "Pset_DoorCommon", "FireRating"
local HEADER = { "GlobalId", "Nome", "Pavimento", NAME }

-- As portas, e a resistência que cada uma tem agora.
local function doors()
  local found = clareza.find{
    conditions = { { field = "class", value = "IfcDoor" } },
    show = { SET .. "." .. NAME },
  }
  local rows = {}
  for i, door in ipairs(found.items) do
    local rating = door.properties and door.properties[1]
    rows[i] = { door.guid, door.name or "", door.storey or "", rating and rating.value or "" }
  end
  return rows
end

local function save()
  local rows = { HEADER }
  for _, row in ipairs(doors()) do rows[#rows + 1] = row end
  local name = clareza.write_file{
    name = "portas.xlsx",
    rows = rows,
    header = { bold = true, color = "#ffffff", fill = "#1f4e79" },
    freeze = 1,
    filter = true,
    -- A coluna para preencher fica em destaque.
    columns = { { width = 26 }, { width = 50 }, { width = 16 }, { width = 16, fill = "#fff2cc" } },
  }
  return name and #rows - 1 .. " portas em " .. name
end

local function read()
  local file = clareza.read_file{ types = { "xlsx", "csv" } }
  if not file then return end
  local rows = file.sheets and file.sheets[1].rows or {}
  if not rows[1] or rows[1][1] ~= HEADER[1] or rows[1][4] ~= NAME then
    return "A primeira linha precisa ser a que foi salva."
  end
  local now, changes, unknown = {}, {}, 0
  for _, row in ipairs(doors()) do now[row[1]] = row[4] end
  for i = 2, #rows do
    local guid, value = rows[i][1], tostring(rows[i][4])
    if not now[guid] then
      unknown = unknown + 1
    elseif value ~= "" and value ~= now[guid] then
      changes[#changes + 1] = {
        elements = { guid }, field = "property", set = SET, name = NAME, value = value,
      }
    end
  end
  if #changes > 0 then
    clareza.edit_model{ title = "Resistência ao fogo de " .. file.name, changes = changes }
  end
  local said = #changes .. " portas para mudar"
  if unknown > 0 then said = said .. "; " .. unknown .. " não estão nos modelos abertos" end
  return said
end

local w = clareza.open{ title = "Portas em planilha", width = 380, height = 120 }
local function show(said)
  w:show{
    { row = {
      { button = "Salvar planilha", action = "save" },
      { button = "Ler planilha", action = "read" },
    } },
    { text = said, tone = "dim" },
  }
end
show(#doors() .. " portas nos modelos abertos")

function w.action(name)
  local said = name == "save" and save() or name == "read" and read()
  if said then show(said) end
end
