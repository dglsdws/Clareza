-- How many elements of each class there are on each storey.
local count = {}
for _, e in ipairs(clareza.find{}.items) do
  local storey = e.storey or "(no storey)"
  count[storey] = count[storey] or {}
  count[storey][e.class] = (count[storey][e.class] or 0) + 1
end

local rows = {}
for storey, classes in pairs(count) do
  for class, n in pairs(classes) do
    rows[#rows + 1] = { storey, class, n }
  end
end
table.sort(rows, function(a, b)
  if a[1] ~= b[1] then return a[1] < b[1] end
  if a[3] ~= b[3] then return a[3] > b[3] end
  return a[2] < b[2]
end)
return { columns = { "Storey", "Class", "Count" }, rows = rows }
