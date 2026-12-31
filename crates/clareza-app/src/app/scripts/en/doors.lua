-- Doors without a fire rating: isolates them on screen and lists them.
local found = clareza.find{
  conditions = {
    { field = "class", value = "IfcDoor" },
    { property = "FireRating", op = "empty" },
  },
}
print(found.total .. " doors without FireRating")
if found.total == 0 then return end

local guids = {}
for i, door in ipairs(found.items) do guids[i] = door.guid end
clareza.view_elements{ ["do"] = "isolate", elements = guids }
return found
