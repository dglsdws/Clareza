-- What a script with open windows has: `clareza.open`, `clareza.graphics`,
-- `mouse`, `keyboard` and `timer`. They are only the basis: charts, buttons and
-- whole screens come from the script or from the libraries it brings. Runs
-- before the script, so what it changes in the functions of Lua does not reach
-- here.
local host, known = ...
local type, error, ipairs, pairs, rawget, tostring, setmetatable, select =
  type, error, ipairs, pairs, rawget, tostring, setmetatable, select
local floor, ceil, sqrt, sin, cos, atan, abs, min, max, pi =
  math.floor, math.ceil, math.sqrt, math.sin, math.cos, math.atan, math.abs, math.min, math.max, math.pi
local concat = table.concat

local windows, last = {}, 0
-- The window that the function running now is about.
local active
local theme = host.theme
local x_now, y_now, buttons, keys = 0, 0, {}, {}
-- When each window drew for the last time, and how long before that.
local drew, delta = {}, 0

-- ----------------------------------------------------------------- windows

local Window = {}
Window.__index = Window
Window.__metatable = false

local function ask(w, args)
  args.window = w.id
  local ok, given = host.screen(args)
  if not ok then error(given, 3) end
  if given and given.values then w.values = given.values end
  if given and given.theme then theme = given.theme end
  return given
end

local function open(args)
  local sent = { ["do"] = "open" }
  local w = setmetatable({ id = last + 1, values = {}, width = 0, height = 0 }, Window)
  if args ~= nil and type(args) ~= "table" then error(host.say("live-open-table"), 2) end
  for name, value in pairs(args or {}) do
    if type(value) == "function" then w[name] = value else sent[name] = value end
  end
  ask(w, sent)
  last = w.id
  windows[w.id], drew[w.id] = w, host.now()
  return w
end

function Window:show(content)
  if self.closed then return end
  ask(self, { ["do"] = "show", content = content })
end

function Window:set_title(title)
  if self.closed then return end
  ask(self, { ["do"] = "title", title = title })
end

function Window:redraw() self.again = true end

-- Takes the place of what this window had over the model. Gives the elements
-- that do not exist.
function Window:draw_3d(items)
  if self.closed then return {} end
  local given = ask(self, { ["do"] = "draw_3d", items = items })
  return type(given) == "table" and given.missing or {}
end

-- The next click in the 3D view goes to `picked`.
function Window:pick(args)
  if self.closed then return end
  if type(rawget(self, "picked")) ~= "function" then error(host.say("live-picked"), 2) end
  local sent = {}
  if type(args) == "table" then
    for name, value in pairs(args) do sent[name] = value end
  end
  sent["do"] = "pick"
  ask(self, sent)
end

function Window:stop_picking()
  if not self.closed then ask(self, { ["do"] = "stop_picking" }) end
end

function Window:close()
  if self.closed then return end
  ask(self, { ["do"] = "close" })
  self.closed = true
  windows[self.id], drew[self.id] = nil, nil
end

-- ----------------------------------------------------------------- drawing

local graphics = {}
local is_drawing = false
local color, back, line_width, font, scissor
-- A point goes from (x, y) to (a*x + c*y + e, b*x + d*y + f).
local a, b, c, d, e, f
local saved
local Font = {}
Font.__index = Font
Font.__metatable = false

local function new_font(size, mono)
  size = min(max(size, 1), 400)
  return setmetatable({ size = size, mono = mono, known = {}, count = 0 }, Font)
end
local plain_font = new_font(14, false)

local function reset()
  color, line_width, font, scissor = { 1, 1, 1, 1 }, 1, plain_font, nil
  a, b, c, d, e, f = 1, 0, 0, 1, 0, 0
  saved = {}
end
reset()

local function need(level)
  if not is_drawing then error(host.say("live-only-draws"), (level or 2) + 1) end
end

local function number(value, name)
  if type(value) ~= "number" then error(host.say("live-number", name), 3) end
  return value
end

local function rgba(r, g, b, a)
  if type(r) == "table" then r, g, b, a = r[1], r[2], r[3], r[4] end
  if type(r) ~= "number" or type(g) ~= "number" or type(b) ~= "number" then
    error(host.say("live-color"), 3)
  end
  return { r, g, b, a or 1 }
end

local function scale() return sqrt(abs(a * d - b * c)) end

local function is_fill(mode)
  if mode == "fill" then return true end
  if mode == "line" then return false end
  error(host.say("live-mode"), 3)
end

-- Flat list of points, already in place.
local function placed(points)
  local out = {}
  for i = 1, #points - 1, 2 do
    local x, y = points[i], points[i + 1]
    out[i], out[i + 1] = a * x + c * y + e, b * x + d * y + f
  end
  return out
end

local function shape(fill, points)
  if fill then host.fill(placed(points), color)
  else host.line(placed(points), true, line_width * scale(), color) end
end

local function list(first, ...)
  if type(first) ~= "table" then return { first, ... } end
  if type(first[1]) ~= "table" then return first end
  local out = {}
  for _, p in ipairs(first) do out[#out + 1] = p[1]; out[#out + 1] = p[2] end
  return out
end

local function check_points(points, least)
  if #points < least * 2 or #points % 2 == 1 then error(host.say("live-points", least), 3) end
  for i = 1, #points do
    if type(points[i]) ~= "number" then error(host.say("live-points", least), 3) end
  end
  return points
end

local function around(x, y, rx, ry, from, to, points, n)
  n = n or min(max(ceil(sqrt(max(abs(rx), abs(ry)) * scale()) * 6), 12), 160)
  for i = 0, n do
    local t = from + (to - from) * i / n
    points[#points + 1] = x + cos(t) * rx
    points[#points + 1] = y + sin(t) * ry
  end
  return points
end

function graphics.setColor(...) color = rgba(...) end
function graphics.getColor() return color[1], color[2], color[3], color[4] end
function graphics.setBackgroundColor(...) back = rgba(...) end
function graphics.getBackgroundColor()
  local k = back or theme.background
  return k[1], k[2], k[3], k[4]
end
function graphics.setLineWidth(width) line_width = max(number(width, "width"), 0) end
function graphics.getLineWidth() return line_width end
function graphics.getTheme() return theme end

function graphics.rectangle(mode, x, y, w, h, rx)
  need()
  local fill = is_fill(mode)
  number(x, "x"); number(y, "y"); number(w, "width"); number(h, "height")
  if w < 0 then x, w = x + w, -w end
  if h < 0 then y, h = y + h, -h end
  if b == 0 and c == 0 and a > 0 and d > 0 then
    local round = min(rx or 0, w / 2, h / 2) * scale()
    host.rect(a * x + e, d * y + f, a * w, d * h, round, not fill and line_width * scale() or nil, color)
  else
    shape(fill, { x, y, x + w, y, x + w, y + h, x, y + h })
  end
end

function graphics.line(...)
  need()
  local points = check_points(list(...), 2)
  host.line(placed(points), false, line_width * scale(), color)
end

function graphics.polygon(mode, ...)
  need()
  local fill = is_fill(mode)
  shape(fill, check_points(list(...), 3))
end

function graphics.points(...)
  need()
  local all = placed(check_points(list(...), 1))
  for i = 1, #all, 2 do
    host.circle(all[i], all[i + 1], max(line_width * scale() / 2, 0.75), nil, color)
  end
end

function graphics.circle(mode, x, y, radius)
  need()
  local fill = is_fill(mode)
  number(x, "x"); number(y, "y"); number(radius, "radius")
  if abs(a * a + b * b - c * c - d * d) < 1e-6 and abs(a * c + b * d) < 1e-6 then
    local s = scale()
    host.circle(a * x + c * y + e, b * x + d * y + f, abs(radius) * s, not fill and line_width * s or nil, color)
  else
    shape(fill, around(x, y, radius, radius, 0, 2 * pi, {}))
  end
end

function graphics.ellipse(mode, x, y, rx, ry)
  need()
  local fill = is_fill(mode)
  number(x, "x"); number(y, "y"); number(rx, "radiusx")
  shape(fill, around(x, y, rx, ry or rx, 0, 2 * pi, {}))
end

-- `arc(mode, x, y, ...)` or `arc(mode, "open", x, y, ...)`.
function graphics.arc(mode, kind, x, y, radius, from, to)
  need()
  local fill = is_fill(mode)
  if type(kind) == "number" then kind, x, y, radius, from, to = "pie", kind, x, y, radius, from end
  number(x, "x"); number(y, "y"); number(radius, "radius"); number(from, "angle1"); number(to, "angle2")
  local points = around(x, y, radius, radius, from, to, kind == "pie" and { x, y } or {})
  if not fill and kind == "open" then
    host.line(placed(points), false, line_width * scale(), color)
  else
    shape(fill, points)
  end
end

local function words(text)
  if type(text) ~= "table" then return tostring(text) end
  -- Text in parts with colors: only the texts.
  local out = {}
  for _, part in ipairs(text) do
    if type(part) ~= "table" then out[#out + 1] = tostring(part) end
  end
  return concat(out)
end

local function write(text, x, y, limit, align, angle, sx, sy, ox, oy)
  angle, sx = angle or 0, sx or 1
  sy = sy or sx
  -- The corner of the text, with its own turn and size.
  local px = x - (ox or 0) * sx * cos(angle) + (oy or 0) * sy * sin(angle)
  local py = y - (ox or 0) * sx * sin(angle) - (oy or 0) * sy * cos(angle)
  local s = scale() * sqrt(abs(sx * sy))
  host.text(a * px + c * py + e, b * px + d * py + f, words(text), font.size * s, font.mono,
    limit and limit * s or nil, align or "left", atan(b, a) + angle, color)
end

function graphics.print(text, x, y, ...)
  need()
  write(text, number(x or 0, "x"), number(y or 0, "y"), nil, nil, ...)
end

function graphics.printf(text, x, y, limit, align, ...)
  need()
  write(text, number(x, "x"), number(y, "y"), number(limit, "limit"), align, ...)
end

local Image = {}
Image.__index = Image
Image.__metatable = false
function Image:getWidth() return self.width end
function Image:getHeight() return self.height end
function Image:getDimensions() return self.width, self.height end
local images = {}

-- A PNG of the folder of the extension, read only the first time.
function graphics.newImage(file)
  if type(file) ~= "string" then error(host.say("live-image"), 2) end
  if not images[file] then
    local ok, size = host.picture(file)
    if not ok then error(size, 2) end
    images[file] = setmetatable({ file = file, width = size[1], height = size[2] }, Image)
  end
  return images[file]
end

-- The color of the moment tints it: white leaves it as it is.
function graphics.draw(image, x, y, angle, sx, sy, ox, oy)
  need()
  if type(image) ~= "table" or not images[image.file] then error(host.say("live-image"), 2) end
  x, y, angle, sx = number(x or 0, "x"), number(y or 0, "y"), angle or 0, sx or 1
  sy, ox, oy = sy or sx, ox or 0, oy or 0
  local s, k, w, h = sin(angle), cos(angle), image.width, image.height
  local points = {}
  for i, p in ipairs({ { 0, 0 }, { w, 0 }, { w, h }, { 0, h } }) do
    local u, v = (p[1] - ox) * sx, (p[2] - oy) * sy
    points[2 * i - 1], points[2 * i] = x + u * k - v * s, y + u * s + v * k
  end
  host.image(image.file, placed(points), color)
end

-- `newFont(18)`, `newFont("mono", 18)`.
function graphics.newFont(kind, size)
  if type(kind) == "number" then kind, size = nil, kind end
  return new_font(number(size or 14, "size"), kind == "mono")
end
function graphics.setFont(new) font = new end
function graphics.setNewFont(...) font = graphics.newFont(...); return font end
function graphics.getFont() return font end

local function measure(self, text)
  local size = self.known[text]
  if not size then
    if self.count > 2000 then self.known, self.count = {}, 0 end
    size = { host.measure(text, self.size, self.mono) }
    self.known[text], self.count = size, self.count + 1
  end
  return size
end

function Font:getWidth(text) return measure(self, words(text))[1] end
function Font:getHeight() return measure(self, "Ag")[2] end
function Font:getLineHeight() return 1 end

-- The widest line, and the text of each one.
function Font:getWrap(text, limit)
  local lines, widest = {}, 0
  for whole in (words(text) .. "\n"):gmatch("(.-)\n") do
    local line = ""
    for word in whole:gmatch("%S+") do
      local more = line == "" and word or line .. " " .. word
      if line ~= "" and self:getWidth(more) > limit then
        lines[#lines + 1], line = line, word
      else
        line = more
      end
    end
    lines[#lines + 1] = line
  end
  for _, line in ipairs(lines) do widest = max(widest, self:getWidth(line)) end
  return widest, lines
end

function graphics.push(what)
  saved[#saved + 1] = { a, b, c, d, e, f, what == "all" and { color, line_width, font, scissor } }
  if #saved > 1000 then error(host.say("live-push"), 2) end
end
function graphics.pop()
  local s = saved[#saved]
  if not s then error(host.say("live-pop"), 2) end
  saved[#saved] = nil
  a, b, c, d, e, f = s[1], s[2], s[3], s[4], s[5], s[6]
  if s[7] then
    color, line_width, font = s[7][1], s[7][2], s[7][3]
    scissor = s[7][4]
    if is_drawing then host.clip(scissor) end
  end
end
function graphics.origin() a, b, c, d, e, f = 1, 0, 0, 1, 0, 0 end
function graphics.translate(x, y)
  number(x, "x"); number(y, "y")
  e, f = a * x + c * y + e, b * x + d * y + f
end
function graphics.scale(x, y)
  y = y or x
  number(x, "x"); number(y, "y")
  a, b, c, d = a * x, b * x, c * y, d * y
end
function graphics.rotate(angle)
  local s, k = sin(number(angle, "angle")), cos(angle)
  a, b, c, d = a * k + c * s, b * k + d * s, c * k - a * s, d * k - b * s
end
function graphics.transformPoint(x, y) return a * x + c * y + e, b * x + d * y + f end

-- This one ignores `translate`, `scale` and `rotate`.
function graphics.setScissor(x, y, w, h)
  need()
  if x == nil then scissor = nil
  else scissor = { number(x, "x"), number(y, "y"), max(number(w, "width"), 0), max(number(h, "height"), 0) } end
  host.clip(scissor)
end
function graphics.getScissor()
  if scissor then return scissor[1], scissor[2], scissor[3], scissor[4] end
end
function graphics.intersectScissor(x, y, w, h)
  if scissor then
    local left, top = max(x, scissor[1]), max(y, scissor[2])
    w = min(x + w, scissor[1] + scissor[3]) - left
    h = min(y + h, scissor[2] + scissor[4]) - top
    x, y = left, top
  end
  graphics.setScissor(x, y, max(w, 0), max(h, 0))
end
function graphics.clear(...)
  need()
  local k = select("#", ...) > 0 and rgba(...) or back or theme.background
  host.rect(0, 0, active.width, active.height, 0, nil, k)
end
function graphics.getWidth() return active and active.width or 0 end
function graphics.getHeight() return active and active.height or 0 end
function graphics.getDimensions() return graphics.getWidth(), graphics.getHeight() end

-- ------------------------------------------------- mouse, keyboard and time

local mouse, keyboard, timer = {}, {}, {}
function mouse.getPosition() return x_now, y_now end
function mouse.getX() return x_now end
function mouse.getY() return y_now end
local function any(set, ...)
  for i = 1, select("#", ...) do
    if set[(select(i, ...))] then return true end
  end
  return false
end
function mouse.isDown(...) return any(buttons, ...) end
function keyboard.isDown(...) return any(keys, ...) end
function timer.getTime() return host.now() end
function timer.getDelta() return delta end

-- ------------------------------------------------------------------ events

local function call(w, name, ...)
  local answer = rawget(w, name)
  if type(answer) == "function" then return answer(...) end
end

-- Between its blocks, the window may have no place for a drawing now.
local has_canvas = true

local function frame(w)
  local now = host.now()
  delta, drew[w.id] = min(now - (drew[w.id] or now), 0.25), now
  call(w, "update", delta)
  if w.closed or not has_canvas then return end
  reset()
  is_drawing = true
  if back then graphics.clear() end
  call(w, "draw")
end

local function set_of(names)
  local set = {}
  for _, name in ipairs(names) do set[name] = true end
  return set
end

local function dispatch(id, what, now, ...)
  -- One that failed in the middle left this on.
  is_drawing = false
  local w = windows[id]
  if not w then return end
  active = w
  x_now, y_now, buttons, keys = now.x, now.y, set_of(now.buttons), set_of(now.keys)
  w.width, w.height = now.width, now.height
  if now.theme then theme = now.theme end
  has_canvas = now.canvas ~= false
  if now.values then w.values = now.values end
  if what == "frame" then
    frame(w)
    is_drawing = false
    return
  end
  if what == "action" then w.values = select(3, ...) end
  if what == "quit" then
    windows[id], drew[id] = nil, nil
    w.closed = true
  end
  call(w, what, ...)
end

-- A turn that waits for the program gives its place to others, which may draw in
-- another window: what it had goes with it, and comes back with it.
local function put_away()
  local had = {
    active = active, is_drawing = is_drawing, has_canvas = has_canvas, delta = delta,
    color = color, line_width = line_width, font = font, scissor = scissor,
    place = { a, b, c, d, e, f }, saved = saved,
  }
  is_drawing = false
  return had
end
local function put_back(had)
  active, is_drawing, has_canvas, delta = had.active, had.is_drawing, had.has_canvas, had.delta
  color, line_width, font, scissor = had.color, had.line_width, had.font, had.scissor
  local place = had.place
  a, b, c, d, e, f = place[1], place[2], place[3], place[4], place[5], place[6]
  saved = had.saved
end

-- `ends`: the turn is over, and what it asked for counts from here.
local function wants(ends)
  local out = {}
  for id, w in pairs(windows) do
    local events = {}
    for _, name in ipairs(known) do
      if type(rawget(w, name)) == "function" then events[#events + 1] = name end
    end
    out[id] = { events = events, redraw = w.again or false }
    if ends then w.again = false end
  end
  return out
end

return open, graphics, mouse, keyboard, timer, dispatch, wants, put_away, put_back
