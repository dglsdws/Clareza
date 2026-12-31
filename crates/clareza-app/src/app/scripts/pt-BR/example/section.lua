-- Uma seção nas propriedades: o que falta no elemento selecionado, e um botão
-- que cria uma issue com isso. Sem nada a dizer, ela não aparece.
local e = clareza.args.element
if not e.guid then return end

local wanted = { "FireRating", "IsExternal", "Reference" }
local values = {}
for _, found in ipairs(clareza.elements{ elements = { e.guid }, model = e.model, show = wanted }.items) do
  for _, p in ipairs(found.properties or {}) do values[p.name] = p.value end
end

local fields, missing = {}, {}
for i, name in ipairs(wanted) do
  local value = values[name]
  if value == nil or value == "" then
    missing[#missing + 1] = name
    fields[i] = { name, "falta", "warn" }
  else
    fields[i] = { name, value, "ok" }
  end
end

if clareza.args.action == "issue" then
  local note = clareza.args.values.note
  clareza.create_issue{
    title = "Faltam dados: " .. (e.name or e.class),
    description = "Sem " .. table.concat(missing, ", ") .. ".\n" .. note,
    elements = { e.guid },
    model = e.model,
  }
end

return {
  content = {
    { fields = fields },
    #missing > 0 and { input = "note", label = "Observação", hint = "Opcional", keep = false },
    #missing > 0 and { button = "Criar issue", action = "issue" },
  },
}
