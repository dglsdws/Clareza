-- Uma janela com um gráfico dos elementos por classe, desenhado pelo script. Ela
-- fica aberta: aponte para uma barra para ver, e clique para selecionar.
local g = clareza.graphics
local bars, most, over = {}, 1, nil

local function count()
  bars, most = clareza.values{ field = "class" }.items, 1
  for _, bar in ipairs(bars) do most = math.max(most, bar.elements) end
end
count()

local w = clareza.open{ title = "Elementos por classe", width = 560, height = 360 }

-- O lugar de uma barra: esquerda, topo, largura e altura.
local function place(i)
  local height = w.height / math.max(#bars, 1)
  return 190, (i - 1) * height, (w.width - 260) * bars[i].elements / most, height
end

function w.draw()
  local colors = g.getTheme()
  over = nil
  -- Com muitas barras, letras menores.
  local font = g.newFont(math.min(14, w.height / math.max(#bars, 1) * 0.75))
  g.setFont(font)
  for i, bar in ipairs(bars) do
    local x, y, width, height = place(i)
    local mouse = clareza.mouse.getY()
    if mouse >= y and mouse < y + height then over = i end
    g.setColor(over == i and colors.warn or colors.accent)
    g.rectangle("fill", x, y + height * 0.15, width, height * 0.7, 3)
    local line = y + (height - font:getHeight()) / 2
    g.setColor(colors.text)
    g.printf(bar.value or "(vazio)", 0, line, 180, "right")
    g.print(bar.elements, x + width + 8, line)
  end
end

function w.mousepressed()
  if not over then return end
  local found = clareza.find{ conditions = { { field = "class", value = bars[over].value } } }
  local guids = {}
  for i, e in ipairs(found.items) do guids[i] = e.guid end
  clareza.view_elements{ ["do"] = "select", elements = guids }
end

-- Os modelos mudaram: conta de novo.
w.changed = count
