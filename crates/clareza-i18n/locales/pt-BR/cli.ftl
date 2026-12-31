cli-about = Clareza — ferramenta de coordenação BIM (linha de comando)
cli-info = Lê um IFC e mostra um resumo: cabeçalho, schema, contagem de instâncias e problemas de leitura
cli-arg-ifc = Arquivo .ifc
cli-arg-top = Quantos tipos mais frequentes listar
cli-arg-coordinates = Diz também onde o arquivo fica: georreferência, terreno, norte verdadeiro e distância da origem
cli-arg-full = Interpreta os argumentos de todas as instâncias (mais lento; valida a sintaxe completa)
cli-tree = Mostra a árvore espacial (projeto → site → edifício → pavimento → elementos)
cli-arg-depth = Profundidade máxima exibida
cli-props = Mostra as informações de um elemento (atributos, tipo, localização, psets, quantidades...)
cli-arg-element = Número da instância (`#123` ou `123`) ou GlobalId
cli-mesh = Gera a geometria 3D: estatísticas, falhas por tipo e exportação OBJ
cli-arg-obj = Grava a geometria em OBJ (com .mtl ao lado)
cli-arg-volumes = Compara o volume das malhas com NetVolume/GrossVolume dos Qtos
cli-check-all = Verifica tudo o que uma sessão .clz tem (integridade, IDS, regras, clashes, duplicados e revisões) e mostra o que é novo ou foi resolvido
cli-check-ids = Verifica um modelo IFC contra um ou mais arquivos (ou pastas) IDS 1.0
cli-arg-ifczip = Arquivo .ifc ou .ifczip
cli-arg-ids = Arquivos .ids ou pastas com arquivos .ids (busca recursiva)
cli-arg-json = Saída em JSON em vez de texto legível
cli-arg-all = No modo texto, exibe também especificações aprovadas e ignoradas
cli-check-integrity = Verifica a integridade de um modelo IFC (STEP, header, schema, GlobalId, espacial e WHERE)
cli-arg-no-orphans = Ignora a detecção de entidades órfãs
cli-arg-no-where = Ignora a avaliação das regras WHERE do schema
cli-arg-max-found = Máximo de ocorrências listadas por grupo no modo texto (0 = todas)
cli-check-clashes = Detecta clashes 3D (Hard ou Soft) entre um ou mais modelos IFC federados
cli-arg-models = Um ou mais arquivos .ifc / .ifczip (federados nas coordenadas do arquivo)
cli-arg-tolerance = Tolerância Hard horizontal, em milímetros: menor largura da sobreposição em planta para contar como clash
cli-arg-vertical = Tolerância Hard vertical (altura da sobreposição), em milímetros. Sem ela, vale a mesma de `--tolerance-mm`
cli-arg-soft = Quando definido, executa teste Soft (folga mínima em milímetros) em vez de Hard
cli-arg-group-by = Agrupamento da saída: `storey`, `element`, `proximity` ou `none`
cli-arg-radius = Raio em metros quando `--group-by proximity`
cli-arg-max-clashes = Máximo de clashes exibidos por grupo no modo texto (0 = todos)
cli-check-duplicates = Procura elementos duplicados (mesma forma no mesmo lugar), dentro de cada modelo e entre modelos
cli-arg-apart = Maior afastamento entre as duas superfícies, em milímetros
cli-arg-remove = Remove os duplicados de um arquivo, num arquivo novo
cli-arg-remove-element = Quais saem: GlobalId ou #123. Sem isto, de cada par sai o que tem menos dados e vínculos
cli-remove-one-file = --remove aceita um arquivo só
cli-remove-skipped = { $n } sem remover: { $why }
cli-arg-max-pairs = Máximo de pares exibidos por grupo no modo texto (0 = todos)
cli-compare = Compara duas revisões de um modelo: adicionados, removidos, movidos, forma e informações alteradas
cli-arg-old = Revisão anterior (.ifc / .ifczip)
cli-arg-new = Revisão nova (.ifc / .ifczip)
cli-arg-moved = Diferença de posição ou forma aceita, em milímetros
cli-arg-compare-output = Grava também as mudanças neste arquivo .xlsx ou .csv
cli-arg-max-elements = Máximo de elementos listados por grupo no modo texto (0 = todos)
cli-export = Grava as issues (BCF) ou a tabela de elementos (Excel ou CSV) para outros programas
cli-clean = Limpa os dados do IFC (vazios, sem uso, repetidos) num arquivo novo
cli-mcp = Liga um programa de IA à janela aberta do Clareza (MCP). Quem inicia é o programa de IA; veja Arquivo › Configurações › MCP
cli-script = Roda um script Lua sobre os arquivos de --open. O script em si só alcança os arquivos que você indicar aqui, e nenhum outro programa
cli-bench = Mede a leitura + geometria de vários modelos: um após o outro e todos ao mesmo tempo
cli-arg-ifcs = Arquivos .ifc
cli-arg-inputs = Uma sessão .clz, ou um ou mais arquivos .ifc / .ifczip
cli-arg-more-ids = Arquivos .ids ou pastas com arquivos .ids, além dos da sessão
cli-arg-rules = Arquivos de regras .clzr, além das da sessão
cli-arg-extension = Pastas de extensões cujas verificações também rodam
cli-no-check = { $path } não tem nenhuma verificação (“checks”, no extension.json)
cli-arg-save = Grava na sessão esta rodada e a de clashes, para comparar com a próxima
cli-arg-server = Computadores da rede onde a sessão pode procurar arquivos, além do dela
cli-arg-max-problems = Máximo de problemas listados por verificação no modo texto (0 = todos)
cli-arg-save-as = Grava tudo num arquivo de sessão novo, que o programa abre. Um arquivo que já existe não é trocado
cli-arg-report = Grava também um relatório em HTML, que o navegador salva em PDF. Usa as opções guardadas na sessão
cli-arg-report-level = Quanto entra no relatório, em vez do que está na sessão
cli-arg-report-title = Título do relatório
cli-arg-report-project = Nome do projeto, no cabeçalho do relatório
cli-level-summary = Só os totais
cli-level-coordination = Os principais problemas e as issues abertas
cli-level-complete = Todas as seções com todos os problemas
cli-arg-clean-file = Arquivo .ifc / .ifczip (nunca é alterado)
cli-arg-output = Arquivo novo a gravar. Sem ele, só mostra a prévia
cli-arg-list-psets = Lista os conjuntos de propriedades do modelo e sai
cli-arg-keep-empty = Mantém propriedades e conjuntos vazios
cli-arg-keep-types = Mantém tipos sem ocorrências
cli-arg-keep-materials = Mantém materiais e estilos sem uso
cli-arg-keep-orphans = Mantém entidades órfãs
cli-arg-keep-geometry = Não unifica geometria idêntica
cli-arg-keep-equal-materials = Não unifica materiais e estilos idênticos
cli-arg-keep-equal-properties = Não unifica propriedades idênticas
cli-arg-empty-storeys = Remove também os pavimentos sem nada dentro
cli-arg-remove-pset = Remove os conjuntos com este nome (`*` vale qualquer trecho); pode repetir
cli-arg-clean-ids = Regras IDS: o que elas exigem nunca é removido; pode repetir
cli-arg-only-ids = Remove as propriedades que os IDS não exigem, nos elementos a que eles se aplicam
cli-arg-ids-all = Com `--only-ids`, limpa também os elementos a que nenhuma regra se aplica
cli-arg-ids-quantities = Com `--only-ids`, inclui os conjuntos de quantidades
cli-arg-lua = Arquivo .lua
cli-arg-values = Argumentos `nome=valor`; o script recebe em `clareza.args`
cli-arg-seconds = Tempo máximo, em segundos
cli-arg-open = Arquivos a abrir juntos: .ifc / .ifczip, .ids, .bcf / .bcfzip e .clzr, e no máximo uma sessão .clz
cli-arg-export-output = Arquivo a gravar: .bcfzip ou .bcf para as issues, .xlsx ou .csv para a tabela. Se já existir, é substituído
cli-arg-search = Na tabela: só o que esta busca encontrar, escrita como na busca da janela, por exemplo `IfcDoor` ou `FireRating=EI60`. Sem ela, todos os elementos
cli-arg-columns = Na tabela: colunas, como `name`, `storey`, `FireRating` ou `Pset_DoorCommon.FireRating`. Sem elas, as da sessão, ou as de sempre
cli-arg-bcf = Nas issues: versão do BCF. Sem ela, 2.1, que mais programas leem
cli-arg-script-output = Onde gravar os modelos que o script mudar: outro arquivo .ifc / .ifczip ou, com vários modelos, uma pasta. Sem ele, as mudanças se perdem
cli-arg-read = Arquivos que o script lê com clareza.read_file, nesta ordem
cli-arg-write = Arquivos que o script grava com clareza.write_file, nesta ordem
cli-no-read = o script pediu mais um arquivo para ler: diga qual com --read
cli-no-write = o script pediu mais um arquivo para gravar: diga qual com --write
cli-arg-script-save = Grava na sessão o que o script mudar no projeto, como issues e regras
cli-exit-codes = Códigos de saída: 0 = aprovado · 1 = reprovado (falhas de IDS, erros de integridade, clashes, duplicados, limpeza não confirmada, duplicado que não pôde ser removido, correção que deixa mais erros ou revisões diferentes) · 2 = erro de execução
cli-arg-lang = Idioma da ajuda e das mensagens
cli-error = Erro: { $e }
cli-cannot-read = não foi possível ler { $path }
cli-not-ifc = { $path } não é um arquivo IFC válido
cli-file = Arquivo
cli-size = Tamanho
cli-schema = Schema
cli-header = Cabeçalho
cli-instances = Instâncias
cli-types = Tipos
cli-indexing = Indexação
cli-frequent-types = Tipos mais frequentes:
cli-complex = instâncias complexas
cli-full-read =
    Leitura completa dos argumentos: { $ms } ms, { $n } { $n ->
        [1] erro
       *[other] erros
    }
cli-no-reading-problems = Nenhum problema de leitura.
cli-reading-problems = Problemas de leitura ({ $n }):
cli-report-html = --report grava um arquivo .html, e não { $path }
cli-session-or-ifc = informe uma sessão ou arquivos IFC, não os dois
cli-save-session =
    --save grava na sessão: informe um .clz (ou crie uma com --save-as), e não { $n } { $n ->
        [1] arquivo
       *[other] arquivos
    } IFC
cli-no-ids = nenhum arquivo .ids encontrado nos caminhos informados
cli-no-model = nenhum modelo aberto: { $names }
cli-session-name = o arquivo da sessão termina em .clz
cli-session-not-saved = não foi possível gravar a sessão: { $e }
cli-write-error = não foi possível gravar { $path }: { $e }
cli-models = Modelos: { $names } ({ $ms } ms)
cli-compared = Comparado com a rodada de { $date }
cli-first-run = Primeira rodada: não há com o que comparar
cli-not-checked = Não verificado
cli-total =
    Total: { $failed } { $failed ->
        [1] reprovada
       *[other] reprovadas
    }, { $warned } com avisos, { $passed } { $passed ->
        [1] aprovada
       *[other] aprovadas
    }, { $skipped } { $skipped ->
        [1] não verificada
       *[other] não verificadas
    }
cli-problems =
    Problemas: { $new } { $new ->
        [1] novo
       *[other] novos
    }, { $persists } { $persists ->
        [1] persiste
       *[other] persistem
    }, { $resolved } { $resolved ->
        [1] resolvido
       *[other] resolvidos
    }
cli-problems-closed = , { $n } de arquivos não abertos
cli-problems-first = , { $n } de verificações novas
cli-accepted =
    { $n } { $n ->
        [1] aceito
       *[other] aceitos
    }
cli-new =
    { $n } { $n ->
        [1] novo
       *[other] novos
    }
cli-persists =
    { $n } { $n ->
        [1] persiste
       *[other] persistem
    }
cli-resolved =
    { $n } { $n ->
        [1] resolvido
       *[other] resolvidos
    }
cli-new-tag = novo
cli-pairs =
    { $n } { $n ->
        [1] par duplicado
       *[other] pares duplicados
    }
cli-clashes =
    { $n } { $n ->
        [1] clash
       *[other] clashes
    }
cli-bad-group = valor inválido para --group-by: '{ $other }' (use storey, element, proximity ou none)
cli-cannot-open = não foi possível abrir { $path }
cli-cut-short = Aviso: { $path } está incompleto: termina no meio dos dados, e podem faltar elementos. Obtenha o arquivo de novo.
cli-models-read = Modelos carregados ({ $ms } ms):
cli-model-line = • { $name } [{ $discipline }] — { $elements } elementos, { $triangles } triângulos
cli-scene-origin = Origem da cena (m): ({ $xyz }); pontos dos clashes em coordenadas absolutas.
cli-matrix =
    Matriz ({ $n } { $n ->
        [1] teste
       *[other] testes
    }):
cli-detected =
    Detecção concluída em { $ms } ms: { $what } em { $groups } { $groups ->
        [1] grupo
       *[other] grupos
    }.
cli-pset = conjunto
cli-pset-elements = elementos
cli-pset-props = props
cli-pset-origin = origem
cli-pset-standard = padrão
cli-pset-software = software
cli-fix-reread = o arquivo novo não pôde ser relido; nada foi gravado
cli-clean-same = a saída precisa ser um arquivo diferente do original
cli-clean-no-set = aviso: nenhum conjunto com o nome '{ $pattern }'
cli-cannot-write = não foi possível gravar { $path }
cli-clean-time = Limpeza em { $clean_ms } ms, conferência em { $check_ms } ms.
cli-written = Gravado: { $path }
cli-compare-output = { $path }: o arquivo tem de terminar em .xlsx ou .csv
cli-preview = Prévia: nada foi gravado (use --output para gravar).
cli-nothing-written = Nada foi gravado.
cli-verified = Conferido: { $objects } objetos mantidos, { $meshes } geometrias idênticas, nenhum erro novo.
cli-verify-failed = A conferência reprovou o resultado:
cli-compare-stopped = comparação interrompida
cli-compare-time = Leitura: { $read } ms · comparação: { $ms } ms
cli-shifted = O modelo inteiro foi deslocado: { $xyz } m (descontado abaixo)
cli-reidentified =
    GlobalId trocado: { $n } { $n ->
        [1] elemento
       *[other] elementos
    }
cli-repeated = GlobalIds repetidos: { $old } na anterior, { $new } na nova
cli-unchanged = Sem mudança: { $n }
cli-added = Adicionados
cli-removed = Removidos
cli-moved = Movidos
cli-reshaped = Forma alterada
cli-reworded = Informação alterada
cli-motion = { $m } m ({ $xyz }) · giro { $deg }°
cli-no-geometry = sem geometria
cli-reshape = caixa { $old } → { $new } · volume { $v1 } → { $v2 } m³
cli-ids-unread =
    { $n } { $n ->
        [1] arquivo .ids não pôde ser lido
       *[other] arquivos .ids não puderam ser lidos
    }
cli-no-path = arquivo ou pasta não encontrado: { $path }
cli-cannot-read-folder = não foi possível ler a pasta { $path }
cli-model = Modelo
cli-ids-files =
    IDS:    { $n } { $n ->
        [1] arquivo
       *[other] arquivos
    } · leitura { $read } ms · verificação { $ms } ms
cli-tag-error = ERRO
cli-ids-warning = aviso IDS
cli-tag-ok = OK
cli-tag-fail = FALHA
cli-tag-skip = IGN
cli-ids-passed = { $n }/{ $total } aprovados
cli-tag-warning = AVISO
cli-ids-read-errors =
    , { $n } { $n ->
        [1] erro
       *[other] erros
    } de leitura
cli-ids-summary =
    Resumo: { $n } { $n ->
        [1] especificação
       *[other] especificações
    } — { $passed } { $passed ->
        [1] aprovada
       *[other] aprovadas
    }, { $failed } { $failed ->
        [1] reprovada
       *[other] reprovadas
    }, { $skipped } { $skipped ->
        [1] ignorada
       *[other] ignoradas
    }{ $errors }
cli-passed = APROVADO
cli-failed = REPROVADO
cli-result = Resultado
cli-time = Tempo
cli-time-parts = { $read } ms (leitura) + { $check } ms (verificação)
cli-found =
    { $n } { $n ->
        [1] ocorrência
       *[other] ocorrências
    }
cli-the-file = arquivo
cli-where = Regras WHERE: { $done } avaliadas, { $open } sem conclusão pelo próprio padrão, { $skipped } não verificadas
cli-where-skipped =
    não verificada: { $rule } ({ $n } { $n ->
        [1] vez
       *[other] vezes
    })
cli-integrity-none = Nenhum problema de integridade encontrado.
cli-by-category = Resumo por categoria:
cli-details =
    Detalhes ({ $n } { $n ->
        [1] grupo
       *[other] grupos
    }):
cli-line = linha { $line }
cli-triangles = Triângulos
cli-reading = Leitura
cli-mesh-time = { $read } ms · geometria: { $geometry } ms
cli-elements = Elementos
cli-with-geometry = { $n } com geometria
cli-only-lines = Só linhas
cli-origin = Origem
cli-mesh-origin = ({ $xyz }) m · escala do arquivo → m: { $scale }
cli-dimensions = Dimensões
cli-products = Produtos
cli-in-file = { $n } no arquivo
cli-example = ex.:
cli-different = DIFERENTE
cli-no-failures = Nenhuma falha de geometria.
cli-failures = Falhas de geometria ({ $n }):
cli-obj = OBJ gravado em { $path }
cli-in-sequence = Em sequência:
cli-in-parallel = Em paralelo:
cli-bench-one = leitura { $read } s · geometria { $geometry } s · { $elements } elementos · { $triangles } triângulos
cli-bench-at = leitura { $read } s · geometria { $geometry } s · pronto em { $at } s
cli-bench-total = total: { $s } s
cli-bench-share = total: { $s } s ({ $pct }% do tempo em sequência)
cli-no-volumes = Volumes: nenhum elemento com NetVolume/GrossVolume para comparar.
cli-volumes = Volume da malha × Qto (m³):
cli-the-mesh = malha
cli-volumes-ok = { $ok }/{ $n } dentro de 2%
cli-no-guid = GlobalId '{ $target }' não encontrado
cli-no-instance = instância #{ $id } não existe
cli-identification = Identificação
cli-type = Tipo
cli-location = Localização
cli-psets = Property Sets
cli-quantities = Quantidades
cli-materials = Materiais
cli-classifications = Classificações
cli-systems = Sistemas
cli-layers = Layers
cli-attributes = Atributos
cli-class = Classe
cli-name = Nome
cli-description = Descrição
cli-no-type = (sem tipo)
cli-not-placed = (fora da estrutura espacial)
cli-none = (nenhum)
cli-from-type = do tipo
cli-name-value = use nome=valor
cli-no-program = não foi possível achar o clareza
cli-export-output = { $path }: use .xlsx ou .csv para a tabela, ou .bcfzip ou .bcf para as issues
cli-export-only-issues = --bcf só vale para as issues (.bcfzip ou .bcf)
cli-export-only-table = --search e --columns só valem para a tabela (.xlsx ou .csv)
cli-output-folder = há mais de um modelo: informe uma pasta em --output, não um arquivo
cli-same-names = dois modelos seriam gravados em { $path }
cli-models-same = O script não mudou nenhum modelo: nada foi gravado.
cli-models-lost =
    { $n ->
        [one] O script mudou 1 modelo, e nada foi gravado (use --output para gravar).
       *[other] O script mudou { $n } modelos, e nada foi gravado (use --output para gravar).
    }
cli-project-lost = O script mudou o projeto (issues, regras, vistas ou conjuntos), e isso não foi salvo (use --save, com uma sessão, ou --save-as).
cli-lines-cut =
    (mais { $n } { $n ->
        [1] linha
       *[other] linhas
    } além do limite)
cli-no-project = (sem IfcProject)
cli-unplaced =
    Fora da estrutura espacial: { $n } { $n ->
        [1] elemento
       *[other] elementos
    }
cli-tree-time =
    Carregamento: { $read } ms · árvore: { $tree } ms · { $nodes } nós · { $broken } { $broken ->
        [1] referência quebrada
       *[other] referências quebradas
    }
cli-elevation = [cota { $e } m]
cli-items =
    { $n } { $n ->
        [1] item
       *[other] itens
    }
cli-fix = Corrige achados de integridade num arquivo novo
cli-arg-finding = O que corrigir: o código, a regra ou o nome que a lista mostra. Sem isto, lista o que tem correção
cli-arg-fix-element = Só estes elementos: GlobalId ou #123. Sem isto, todos os do achado
cli-arg-fix-choice = O que escolher, quando a correção tem mais de uma saída. A lista de achados diz quais valem
cli-arg-fix-place = Onde fica o que está fora da estrutura: pavimento, edifício ou outro, por nome ou #123
cli-arg-fix-value = O que escrever no atributo vazio
cli-move = Move o modelo inteiro para o lugar certo, num arquivo novo
cli-arg-move-east = Quanto mover para leste (X), em metros
cli-arg-move-north = Quanto mover para norte (Y), em metros
cli-arg-move-height = Quanto subir, em metros
cli-arg-move-rotation = Quanto girar em torno do centro do modelo, em graus, no sentido anti-horário
cli-arg-move-axes = Encaixa pelos eixos que tem em comum com este arquivo
cli-arg-move-from = Ponto do modelo, em metros. Duas vezes, com dois --to, também gira
cli-arg-move-to = Onde o ponto deve ficar, em metros
cli-arg-move-georeference = Muda a georreferência do arquivo e deixa a geometria como está
cli-move-point = três números em metros, separados por vírgula: 10.5,-3,0
cli-move-pairs = Cada --from precisa do seu --to
cli-move-no-project = O arquivo não tem IfcProject
cli-fix-none = Nenhum achado de integridade.
cli-fix-how-id = novo GlobalId
cli-fix-how-owner = usar o autor e o programa do arquivo
cli-fix-how-class = mudar a classe do tipo ou a do elemento (--choice { $names })
cli-fix-how-measure = manter o número numa medida comum ou deixar em branco (--choice { $names })
cli-fix-how-name = escolher qual valor fica, ou manter todos com outro nome (--choice { $names })
cli-fix-how-material = escolher qual material fica (--choice { $names })
cli-fix-how-unit = escolher qual unidade fica (--choice { $names })
cli-fix-how-common = passar para a classe comum, como IfcWall
cli-fix-how-place = escolher o lugar (--place)
cli-fix-how-fill = preencher { $attr } (--value)
cli-fix-how-clean = sem uso: o comando clean remove
cli-fix-how-shape = deixar cada forma com um só dono
cli-fix-how-none = sem correção automática
