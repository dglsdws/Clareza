discipline-architecture = Arquitetura
discipline-structure = Estrutura
discipline-plumbing = Hidrossanitário
discipline-mechanical = Climatização (HVAC)
discipline-electrical = Elétrica
discipline-fire = Incêndio
discipline-other = Outra
window-geometry-failures =
    { $count ->
        [1] { $count } falha de geometria
       *[other] { $count } falhas de geometria
    }
window-cut-short =
    { $count ->
        [1] Arquivo incompleto
       *[other] { $count } arquivos incompletos
    }
window-no-geometry = sem geometria
window-geometry-in-parts = geometria nas partes
window-select-openings =
    { $count ->
        [1] Selecionar { $count } porta, janela ou vidro
       *[other] Selecionar { $count } portas, janelas e vidros
    }
window-select-spaces =
    { $count ->
        [1] Selecionar { $count } ambiente
       *[other] Selecionar { $count } ambientes
    }
window-read-interrupted = a leitura foi interrompida
window-models-and-sessions = Modelos IFC e sessões
window-set-name = Seleção { $number }
window-save-set = Salvar conjunto { $name }
window-error = Erro: { $err }
window-dismiss = Fechar o aviso
window-no-model = Nenhum modelo aberto. Use Arquivo › Abrir ou arraste arquivos .ifc/.ifczip para a janela.
window-model-summary =
    { $name } · { $schema } · { $elements ->
        [1] { $elements } elemento
       *[other] { $elements } elementos
    } · { $triangles } triângulos · { $time }
window-models-summary = { $models } modelos · { $elements } elementos · { $triangles } triângulos
window-meshless =
    { $meshless ->
        [1] { $meshless } elemento sem geometria própria entra
       *[other] { $meshless } elementos sem geometria própria entram
    } na tabela, nas regras e na busca
window-model-line = { $name } · { $schema } · { $elements } elementos · { $time }
window-nothing-to-isolate = Nada a isolar: esses elementos não têm geometria
window-measure-second-point = Medição: clique no 2º ponto (Esc cancela)
window-measure-first-point = Medição: clique no 1º ponto
window-measure-second-element = Medição: clique no 2º elemento (Esc cancela)
window-measure-first-element = Medição: clique no 1º elemento
window-measure-elevation = Elevação Z: passe o mouse ou clique para fixar cota
window-measure-coordinates = Coordenadas: passe o mouse para ler ou clique para fixar
window-click-to-see = Clique para ver os elementos
window-unsaved-ifc = Alterações IFC não salvas (Ctrl+S)
window-click-an-element = Clique em um elemento no 3D ou no navegador.
window-selected-and-class = { $count } selecionados  ·  { $sub }
window-previous-version = Versão anterior (somente leitura)
window-no-renderer = Renderizador wgpu indisponível
window-identification = Identificação
window-dimensions = Medidas
window-stated = Informado no IFC em { $s }
window-measured = O IFC não informa; medido na forma do elemento
window-space = Ambiente
window-attribute-missing = Vazio, mas o padrão exige
window-location = Localização
window-quantities = Quantidades
window-from-type = { $set } (do tipo)
window-materials = Materiais
window-classifications = Classificações
window-systems = Sistemas e grupos
window-panel-count = { $count } painéis
window-tab-tip =
    { $name }
    Arraste para mover; botão direito: opções
window-dock-left = À esquerda
window-dock-right = À direita
window-dock-top = Em cima
window-dock-bottom = Embaixo
window-move-panel = Mover painel
window-move-group = Mover grupo
walk-place = Clique num piso para começar a andar
walk-place-help = Esc: cancelar
walk-flying = Voando  ·  { $speed }
walk-flying-help = W A S D: mover  ·  E Q: subir e descer  ·  botão direito: olhar  ·  Shift: rápido  ·  scroll: velocidade  ·  Esc: sair
walk-no-floor = Andando  ·  { $speed }  ·  sem piso abaixo
walk-no-floor-help = A altura é mantida até haver um piso. Dois cliques num piso: ir até lá  ·  Esc: sair
walk-walking = Andando  ·  { $speed }
walk-walking-help = W A S D: mover  ·  botão direito: olhar  ·  Shift: correr  ·  scroll: velocidade  ·  dois cliques: ir até lá  ·  Esc: sair
window-extension-gone = A extensão deste painel está desligada, saiu da pasta ou tem um erro.
window-manage-extensions = Gerenciar extensões
window-open-a-model = Abra um modelo.
window-extension = Extensão { $name }
window-data-changed = Os dados mudaram
window-not-finished = Não terminou: { $e }
window-undo = Desfazer
window-redo = Refazer
window-redone = Refeito: { $label }
window-undone = Desfeito: { $label }
window-from-extension = Da extensão { $name }
window-from-script = Do script que você rodou
pane-models = Modelos
pane-tree = Árvore
pane-sets = Seleções
pane-views = Vistas
pane-checks = Resumo
pane-clashes = Clashes
pane-issues = Issues
pane-properties = Propriedades
window-reading = Lendo arquivo…
window-geometry = Geometria { $done }/{ $total }
window-indexing = Indexando propriedades…
view-iso = Isométrica
view-top = Superior
view-bottom = Inferior
view-front = Frontal
view-back = Posterior
view-left = Esquerda
view-right = Direita
cube-top = SUPERIOR
cube-bottom = INFERIOR
cube-front = FRONTAL
cube-back = POSTERIOR
cube-left = ESQUERDA
cube-right = DIREITA
compass-north = N
compass-east = L
compass-south = S
compass-west = O
window-mcp-failed = MCP: não foi possível ligar
window-mcp-on = MCP ligado
window-mcp-tip = O que a IA pediu, e como desligar
window-running = Rodando "{ $name }"
window-stop = Parar
window-stop-tip = O que ele já tinha mudado é desfeito
window-failed-to-open =
    O Clareza não conseguiu abrir a janela.

    Talvez falte ao vídeo deste computador algo de que o 3D precisa. Atualizar o driver de vídeo costuma resolver.

    Detalhes: { $error }
window-menu-title = Pôr o Clareza no menu de aplicativos?
window-menu-about = Ele aparece no menu com o próprio ícone, e as sessões .clz abrem com dois cliques.
window-menu-note = Dá para mudar depois em Configurações › Aparência.
window-menu-yes = Pôr no menu
window-menu-no = Agora não
window-menu-failed = Não foi possível mudar o menu de aplicativos: { $error }
file-info = Informações do arquivo
file-info-tip = Cabeçalho do arquivo, coordenadas, pessoas, organizações e programas
file-info-lines = Um por linha
file-info-people = Pessoas
file-info-organizations = Organizações
file-info-programs = Programas
file-info-role = Função
file-info-role-tip = Acrescenta uma função, como arquiteto ou cliente
file-info-postal = Endereço postal
file-info-postal-tip = Acrescenta um endereço com rua e cidade
file-info-contact = Contato
file-info-contact-tip = Acrescenta telefone, e-mail e página na internet
file-info-new = novo
file-info-remove = Remover
file-info-keep = Não remover
file-info-schema-tip = Diz como os programas devem ler o arquivo. Mudar aqui não converte os dados: um valor errado faz o arquivo inteiro ser lido errado.
file-info-more = Mostrar mais ({ $count })
file-info-apply = Aplicar
file-info-apply-tip = Muda o modelo aberto. O arquivo muda quando você salvar.
file-info-step = Editar informações do arquivo
coord-title = Coordenadas
coord-none = Este arquivo não tem georreferência: ele não diz onde fica no mapa.
coord-create = Para criar uma, preencha o sistema de coordenadas, o Leste e o Norte.
coord-crs = Sistema de coordenadas (CRS)
coord-crs-about = Sistema do mapa em que estão as coordenadas, como EPSG:31983
coord-eastings = Leste
coord-northings = Norte
coord-height = Altura
coord-map-about = Posição, no mapa, da origem do arquivo
coord-rotation = Rotação
coord-rotation-about = Do Leste até o eixo X do arquivo, no sentido anti-horário
coord-scale = Escala
coord-scale-about = Dos comprimentos do arquivo para os do mapa, além da troca de unidades. O Clareza desenha sem ela.
coord-latitude = Latitude do terreno
coord-longitude = Longitude do terreno
coord-site-about = Em graus decimais; Sul e Oeste são negativos
coord-elevation = Elevação do terreno
coord-elevation-about = Do ponto de referência do terreno, acima do nível do mar
coord-true-north = Norte verdadeiro
coord-true-north-about = A partir do eixo Y do arquivo, no sentido horário. Quando o arquivo não informa, é o próprio eixo Y.
coord-distance = Distância da origem
coord-distance-about = Da origem do arquivo até o centro do modelo. Muito longe, alguns programas mostram a geometria tremendo ou fora do lugar.
coord-distance-value = { $distance } (centro do modelo em { $at })
coord-not-number = { $name }: “{ $text }” não é um número
coord-needs-value = { $name } não pode ficar vazio
coord-unknown = não há a coordenada “{ $name }”; há: { $names }
position-in-file = Posição no arquivo
position-none = { $name } não tem ajuste de posição para gravar
position-which-crs = este arquivo não tem georreferência, e os modelos abertos não dizem qual sistema de coordenadas usar: preencha em Coordenadas, nas Informações do arquivo
position-new-georef = O arquivo não tinha georreferência: ganha uma, em { $crs }, o sistema dos outros modelos.
position-keeps-georef = A georreferência do arquivo fica como está: no mapa, o modelo se move junto.
position-next-file = O próximo arquivo do autor volta à posição antiga, até que ela seja corrigida no programa em que foi modelado.
position-write = Gravar no IFC…
position-write-tip = Coloca esta posição no arquivo, para qualquer programa abrir aqui
position-title = Gravar a posição no IFC
position-by-file = O modelo se move nas próprias coordenadas, com tudo o que tem.
position-by-map = Muda onde o arquivo diz que fica no mapa. A geometria fica como está.
position-after = Na tela nada sai do lugar, e o ajuste volta a zero. O arquivo só muda com Salvar IFC, e Ctrl+Z desfaz.
position-step = Gravar a posição de { $name }
position-write-ok = Gravar
position-before = Antes
position-now = Depois
window-material-whole-tip = Este elemento não tem material próprio
window-color-tip = No arquivo, o estilo da forma vem antes da cor do material. Sem nenhum dos dois, o Clareza usa uma cor para a classe.
