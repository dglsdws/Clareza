nav-reloading = Recarregando { $file }
nav-opening = Abrindo { $file }
class-wall = Paredes
class-curtain-wall = Fachadas-cortina
class-slab = Lajes
class-roof = Coberturas
class-door = Portas
class-window = Janelas
class-column = Pilares
class-beam = Vigas
class-member = Perfis
class-plate = Placas
class-stair = Escadas
class-stair-flight = Lances de escada
class-ramp = Rampas
class-railing = Guarda-corpos
class-covering = Revestimentos
class-footing = Fundações
class-pile = Estacas
class-space = Ambientes
class-furniture = Mobiliário
class-proxy = Genéricos (proxy)
class-pipe = Tubos
class-pipe-fitting = Conexões de tubulação
class-duct = Dutos
class-duct-fitting = Conexões de dutos
class-cable-tray = Eletrocalhas
class-cable-tray-fitting = Conexões de eletrocalha
class-terminal = Terminais
class-valve = Válvulas
class-controller = Controladores
class-light = Luminárias
class-landscape = Paisagismo
class-opening = Aberturas
class-rebar = Armaduras
class-grid = Eixos
class-transport = Transporte vertical
class-distribution = Elementos de distribuição
class-appliance = Equipamentos elétricos
class-fastener = Fixações
class-annotation = Anotações
class-accessory = Acessórios
class-assembly = Conjuntos montados
class-part = Partes de elementos
class-mesh = Telas de aço
class-referent = Referências do traçado
class-bearing = Aparelhos de apoio
class-course = Camadas de pavimentação
class-protective = Dispositivos de proteção
class-shading = Brises
class-tank = Reservatórios
class-alignment = Traçados
class-signal = Sinais
class-flow-segment = Trechos de rede
class-flow-fitting = Conexões de rede
class-flow-moving = Bombas e ventiladores
class-virtual = Limites virtuais
class-stratum = Camadas de solo
nav-unplaced = Fora da estrutura espacial
nav-unplaced-tip = Produtos que não estão em nenhum pavimento ou espaço
nav-reference = { $name } (versão anterior)
nav-model-tip =
    { $path }
    { $schema } · { $count ->
        [1] { $count } elemento
       *[other] { $count } elementos
    }
    Origem local: { $origin }
nav-open-tip = Abre modelos junto com os que já estão abertos
nav-reload-all = Recarregar todos
nav-show-models = Mostrar todos os modelos
nav-align-by = Alinhar por
nav-align-file-tip = Usa as coordenadas gravadas em cada IFC (coordenadas compartilhadas)
nav-align-georef-tip = Leva cada modelo às coordenadas do mapa ({ $with_map } de { $total } têm georreferência)
nav-model-off = Desligar o modelo
nav-model-on = Ligar o modelo
nav-model-color = Cor do modelo (Cores › Modelo)
nav-origin-tip =
    { $path }
    Origem local: { $origin }
nav-discipline-tip = Disciplina (Cores › Disciplina)
nav-close-model = Fechar o modelo
nav-save-model = Salvar alterações no IFC
nav-reload-model = Recarregar do disco
nav-isolate-model = Isolar o modelo
nav-fit-model = Enquadrar o modelo
nav-model-info =
    { $schema } · { $count ->
        [1] { $count } elemento
       *[other] { $count } elementos
    } · { $triangles } triângulos · { $time }
nav-reference-info = versão anterior · { $info }
nav-other-edition = Outra edição do IFC
nav-cut-short = Arquivo incompleto
nav-cut-short-tip = O arquivo termina no meio dos dados, como quando um download ou uma cópia para na metade. Podem faltar elementos: obtenha o arquivo de novo.
nav-newer = Na pasta há { $file }
nav-newer-tip = Pelo nome, { $file } é uma revisão mais nova deste modelo. Abre e pergunta o que fazer com ela.
nav-adjust = Ajuste de posição
nav-adjusted = Ajuste: { $offset } · { $rotation }°
nav-east = Leste (X)
nav-north = Norte (Y)
nav-height = Altura (Z)
nav-rotation = Giro em planta
nav-rotation-tip = Em torno do centro do modelo, anti-horário
nav-adjust-reset = Zerar ajuste
nav-match = Encaixar em
nav-by-grids = Pelos eixos
nav-by-grids-tip = Desloca e gira este modelo para os eixos de mesmo nome coincidirem. Só em planta: a altura não muda.
nav-by-points = Por pontos
nav-by-points-tip = Clique num canto deste modelo e no mesmo canto do outro. Um segundo canto, opcional, acerta o giro.
nav-left-out = Não abertos
nav-left-out-tip = Arquivos desta sessão que não foram encontrados ou não puderam ser lidos. Para trazer um de volta, abra-o de onde ele está agora.
nav-checks = Verificações
nav-checks-one-model = Abra mais de um modelo para comparar origem, unidades, pavimentos e eixos.
nav-checks-ok = Origem, unidades, pavimentos e eixos conferem.
nav-align-grids = Alinhar pelos eixos
nav-align-grids-tip = Desloca e gira, em planta, o modelo citado primeiro até os eixos do outro
nav-isolate-models = Isolar estes modelos
nav-clear-search = Limpar busca e filtros
nav-search-hint = Nome, GUID, classe, propriedade=valor…
nav-group-by = Agrupar
nav-filters-on = Filtros ●
nav-filters = Filtros
nav-results =
    { $count ->
        [1] { $count } resultado
       *[other] { $count } resultados
    }
nav-select-inside = Selecionar elementos contidos
nav-save-as-set = Salvar como conjunto
nav-fit-results = Enquadrar resultados
nav-isolate-results = Isolar resultados
nav-select-results = Selecionar resultados
nav-sets-need-model = Abra um modelo para criar conjuntos.
nav-save-set-tip = Salvar a seleção atual
nav-set-name-hint = Nome do conjunto…
nav-sets-note = Ctrl+clique no 3D ou na árvore seleciona vários elementos.
nav-no-sets = Nenhum conjunto salvo.
nav-set-update = Atualizar com a seleção
nav-step-set-update = Atualizar conjunto { $name }
nav-step-set-delete = Excluir conjunto { $name }
nav-show = Mostrar
nav-expand-below = Expandir abaixo
nav-collapse-below = Recolher abaixo
nav-filter-all = (Todos)
nav-spatial = Espacial
align-no-common = Os dois modelos não têm eixos de mesmo nome suficientes. Use "Por pontos".
align-parallel = Os eixos em comum são todos paralelos: falta um na outra direção. Use "Por pontos".
align-disagree = Os eixos de mesmo nome estão a distâncias diferentes em cada modelo; nenhum movimento faz a maioria coincidir. Use "Por pontos".
fed-position = Posição
fed-georef = Georreferência
fed-units = Unidades
fed-storeys = Pavimentos
fed-grids = Eixos
fed-no-grids = Nenhum em comum para comparar
fed-no-grids-why = Sem eixos de mesmo nome em dois modelos, a posição não é confirmada. Confira no 3D.
fed-far = { $name } está a { $distance } dos demais modelos
fed-far-why = As caixas envolventes não se tocam: o modelo provavelmente usa outra origem.
fed-far-try = Tente outro modo de alinhamento ou ajuste o deslocamento do modelo.
fed-map-scale = { $name }: fator de escala do mapa { $scale } não aplicado
fed-map-scale-why = A geometria é mostrada em escala real (1:1).
fed-some-georef = Só parte dos modelos tem georreferência
fed-no-georef = { $name }: sem georreferência
fed-crs-differ = Sistemas de coordenadas (CRS) diferentes entre os modelos
fed-georef-applied = Georreferências diferentes (aplicadas a cada modelo)
fed-georef-differ = Georreferências diferentes entre os modelos
fed-georef-line = { $name }: E { $e } · N { $n } · H { $h } · rotação { $rotation }° · { $crs }
fed-site-differ = Latitude/longitude do terreno diferem
fed-units-differ = Unidades diferentes entre os modelos (convertidas automaticamente)
fed-units-line = { $name }: comprimento { $length } · ângulo { $angle }
fed-storey-levels =
    { $count ->
        [1] { $count } pavimento
       *[other] { $count } pavimentos
    } com cotas diferentes (até { $max })
fed-storey-single =
    { $count ->
        [1] { $count } pavimento existe
       *[other] { $count } pavimentos existem
    } em um só modelo
fed-grids-off = { $count } de { $compared } eixos desalinhados entre { $a } e { $b } (até { $max })
fed-grid-line = Eixo { $tag }: { $distance } de afastamento, { $angle }° de giro
nav-element-model =
    { $tooltip }
    Modelo: { $model }
class-chimney = Chaminés
class-complex = (complexa)
fed-no-crs = CRS não informado
fed-undeclared = não declarado
