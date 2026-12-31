-- A section in the properties: what the selected element is missing, and a button
-- that creates an issue with it. With nothing to say, it does not appear.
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
    fields[i] = { name, "missing", "warn" }
  else
    fields[i] = { name, value, "ok" }
  end
end

if clareza.args.action == "issue" then
  local note = clareza.args.values.note
  clareza.create_issue{
    title = "Missing data: " .. (e.name or e.class),
    description = "Without " .. table.concat(missing, ", ") .. ".\n" .. note,
    elements = { e.guid },
    model = e.model,
  }
end

return {
  content = {
    { fields = fields },
    #missing > 0 and { input = "note", label = "Note", hint = "Optional", keep = false },
    #missing > 0 and { button = "Create issue", action = "issue" },
  },
}
