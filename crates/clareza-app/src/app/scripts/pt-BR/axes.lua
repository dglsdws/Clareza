-- A linha de cada viga e pilar, desenhada sobre o modelo. Clique em uma para ver
-- o comprimento e a seção. Quando a janela fecha, o desenho some.
local barras, desenho = {}, {}
for _, classe in ipairs{ "IfcBeam", "IfcColumn" } do
  for _, e in ipairs(clareza.axes{ class = classe }.items) do
    if e.axis then
      barras[e.guid] = e
      desenho[#desenho + 1] = {
        line = e.axis,
        color = classe == "IfcBeam" and "#2f80ed" or "#eb5757",
        on_top = true,
        id = e.guid,
      }
    end
  end
end
if #desenho == 0 then return "Os modelos abertos não têm vigas nem pilares." end

local w = clareza.open{ title = "Eixos", width = 330, height = 220 }

-- Tudo de novo, com esta barra em destaque e as outras apagadas.
local function mostrar(barra)
  local tudo = {}
  for i, linha in ipairs(desenho) do
    linha.alpha = barra and 0.25 or 1
    tudo[i] = linha
  end
  local conteudo = {
    #desenho .. " vigas e pilares",
    { button = "Escolher uma no 3D", action = "escolher" },
  }
  if barra then
    local a, b = barra.axis[1], barra.axis[#barra.axis]
    local comprimento = string.format("%.2f m", barra.length):gsub("%.", ",")
    tudo[#tudo + 1] = { line = barra.axis, color = "#f2c94c", width = 6, on_top = true }
    tudo[#tudo + 1] = {
      text = comprimento,
      at = { (a[1] + b[1]) / 2, (a[2] + b[2]) / 2, (a[3] + b[3]) / 2 },
      size = 15,
    }
    local secao = barra.sections[1]
    conteudo[#conteudo + 1] = { fields = {
      { "Nome", barra.name or "" },
      { "Comprimento", comprimento },
      { "Seção", secao and secao.name or "não está no arquivo" },
    } }
  end
  w:draw_3d(tudo)
  w:show(conteudo)
end
mostrar()

function w.action() w:pick{ what = "item", text = "Clique em uma linha" } end

function w.picked(achado)
  if achado then mostrar(barras[achado.item]) end
end
