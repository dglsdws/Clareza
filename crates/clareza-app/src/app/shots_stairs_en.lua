-- No space can be too far from a stair, in a straight line.
local MAX = 25 -- meters

-- The middle of each element of a class, seen from above.
local function middles(class)
  local all = {}
  for _, e in ipairs(clareza.geometry{ class = class }.items) do
    local x, y, n = 0, 0, 0
    for _, mesh in ipairs(e.meshes) do
      for _, p in ipairs(mesh.points) do
        x, y, n = x + p[1], y + p[2], n + 1
      end
    end
    if n > 0 then all[#all + 1] = { element = e, x = x / n, y = y / n } end
  end
  return all
end

local stairs = middles("IfcStairFlight")
if #stairs == 0 then return { not_checked = "the models have no stairs" } end

local spaces, problems = middles("IfcSpace"), {}
for _, space in ipairs(spaces) do
  local nearest = math.huge
  for _, stair in ipairs(stairs) do
    nearest = math.min(nearest, math.sqrt((space.x - stair.x)^2 + (space.y - stair.y)^2))
  end
  if nearest > MAX then
    problems[#problems + 1] = {
      element = space.element,
      text = string.format("%.1f m from the nearest stair", nearest),
    }
  end
end
return { problems = problems, checked = #spaces }
