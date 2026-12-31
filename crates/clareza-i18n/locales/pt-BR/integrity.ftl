integrity-clean = Sem achados
integrity-has-warning = Com aviso
integrity-has-error = Com erro
integrity-loose =
    { $loose ->
        [1] { $loose } achado
       *[other] { $loose } achados
    } sem elemento 3D
integrity-need-model = Abra um modelo IFC para verificar sua integridade.
integrity-check-tip = Executar verificação completa de integridade nos modelos abertos
integrity-orphans = Órfãs
integrity-orphans-tip = Detectar entidades não referenciadas por nenhuma instância
integrity-where-tip = Avaliar regras WHERE do schema EXPRESS
integrity-running = Verificando integridade…
integrity-start = Clique em Verificar para auditar STEP, schema, GlobalId, estrutura espacial e regras WHERE.
integrity-stale = Modelos alterados: o resultado está desatualizado.
integrity-loose-tip = O problema está em dados que nenhum elemento 3D usa: colorir e isolar não os mostram. Na lista, aparecem com “sem elemento 3D”.
integrity-color-tip = Colorir elementos no 3D por Erro / Aviso / OK
integrity-isolate-tip = Isolar no 3D os elementos afetados por achados de integridade
integrity-isolate-none = Os achados não têm elemento 3D associado (ex.: entidades órfãs, placements, propriedades)
integrity-severity-all = Todos
integrity-errors = Erros
integrity-warnings = Avisos
integrity-category-all = Todas
integrity-filter-clear = Limpar filtro
integrity-filter = Filtrar por código, regra, classe ou #id…
integrity-issue-group-tip = Criar issue destes achados
integrity-goto-tip = Ir até o elemento no 3D
integrity-no-element = { $line_text } (sem elemento 3D)
integrity-issue-one = Criar issue deste achado…
integrity-more =
    … e mais { $n ->
        [1] { $n } ocorrência
       *[other] { $n } ocorrências
    }
integrity-none = Nenhum problema de integridade encontrado.
integrity-none-filtered = Nenhum achado corresponde aos filtros.
integrity-line = linha { $l }
integrity-file = arquivo
integrity-cat-step = STEP e header
integrity-cat-reference = Referências
integrity-cat-schema = Schema e tipos
integrity-cat-spatial = Estrutura espacial e órfãs
integrity-cat-where = Regras WHERE
integrity-guid-bad = GlobalId inválido "{ $guid }" (esperados 22 caracteres em [0-9A-Za-z_$], começando em 0 a 3)
integrity-guid-repeated = GlobalId "{ $guid }" duplicado entre { $list }
integrity-dangling = referência quebrada para instância inexistente #{ $target }{ $attr_desc }
integrity-unknown-class = classe "{ $name }" não existe no schema { $schema }
integrity-abstract = entidade abstrata { $class } não pode ser instanciada
integrity-attribute-count =
    { $class } deveria ter { $expected ->
        [1] { $expected } atributo
       *[other] { $expected } atributos
    }, mas tem { $found }
integrity-derived = atributo derivado { $attr } deve aparecer como '*'
integrity-required = atributo obrigatório { $attr } ausente ($)
integrity-not-derived = atributo { $attr } não é derivado (encontrado '*')
integrity-want-ref = esperada referência a { $want }, encontrado: { $found }
integrity-ref-class = #{ $id } é { $class }, esperado { $want } (ou subtipo)
integrity-boxed-type = tipo { $name }, esperado { $want }
integrity-select-untyped = valor em SELECT deve indicar o tipo explicitamente: { $select }
integrity-want-enum = esperada enumeração { $want }, encontrado: { $found }
integrity-enum-value = valor .{ $raw }. não pertence a { $want }
integrity-want-list = esperada lista, encontrado: { $found }
integrity-list-short =
    a lista tem { $n ->
        [1] { $n } item
       *[other] { $n } itens
    }; o mínimo é { $min }
integrity-list-long =
    a lista tem { $n ->
        [1] { $n } item
       *[other] { $n } itens
    }; o máximo é { $max }
integrity-list-null = valor não definido ($) dentro de lista obrigatória
integrity-select-class = #{ $id } ({ $class }) não é aceito em { $select_name }
integrity-select-type = tipo { $name } não faz parte de { $select_name }
integrity-select-value = valor não aceito em { $select_name }: { $found }
integrity-kind-integer = inteiro
integrity-kind-real = número real
integrity-kind-string = texto
integrity-kind-enum = enumeração
integrity-kind-binary = binário
integrity-kind-ref = referência
integrity-kind-list = lista
integrity-kind-typed = valor tipado
integrity-no-project = o arquivo não tem nenhum IfcProject
integrity-projects = esperado exatamente 1 IfcProject, encontrados { $n } ({ $ids })
integrity-loose-opening = abertura sem vínculo com um elemento hospedeiro (IfcRelVoidsElement)
integrity-spatial-outside = elemento espacial { $class } fora da hierarquia de IfcProject
integrity-unplaced = elemento { $class } não está contido nem agregado na estrutura espacial
integrity-orphan = entidade órfã (não referenciada por nenhuma instância)
integrity-syntax = erro de sintaxe nos argumentos: { $why }
integrity-header-missing = entidade obrigatória ausente no HEADER: { $req }
integrity-header-repeated = entidade duplicada no HEADER: { $req } ({ $count }×)
integrity-header-order = o HEADER está fora da ordem da ISO 10303-21 (FILE_DESCRIPTION, FILE_NAME, FILE_SCHEMA)
integrity-header-args =
    { $want ->
        [1] esperado { $want } argumento
       *[other] esperados { $want } argumentos
    }, encontrados { $n }
integrity-header-description = description deve ser uma lista não vazia de strings
integrity-header-level = implementation_level ausente ou inválido (esperado ex.: '2;1')
integrity-header-time = time_stamp fora do formato ISO 8601: "{ $ts }"
integrity-header-author = author deve ser uma lista de strings
integrity-header-organization = organization deve ser uma lista de strings
integrity-header-schema = lista de identificadores de schema vazia ou inválida
integrity-where = regra WHERE { $owner }.{ $rule } violada
integrity-where-type = { $attr_name }: regra WHERE { $owner }.{ $rule } violada
integrity-isolate-warnings = Isolar avisos
integrity-unchecked =
    { $n ->
        [1] { $n } regra do padrão IFC não pôde ser verificada
       *[other] { $n } regras do padrão IFC não puderam ser verificadas
    }: { $rules }
integrity-want-simple = esperado { $want }, encontrado: { $found }
fix-button = Corrigir…
fix-tip = Ver como corrigir estes achados, antes de mudar qualquer coisa
fix-one = Corrigir este achado…
fix-stale = Atualize a verificação antes de corrigir.
fix-clean = Limpeza…
fix-clean-tip = Nenhum elemento usa estes dados: Limpar dados os remove.
fix-no-fix = Sem correção automática
fix-no-fix-tip = O Clareza não sabe corrigir este achado. Crie uma issue para quem exportou o modelo.
fix-title = Corrigir achados
fix-what-id = Cada item recebe um GlobalId novo. Issues, BCF e comparações de revisões que usam o antigo podem perder o vínculo.
fix-what-id-kept = O primeiro do arquivo mantém o GlobalId; os outros recebem um novo. Issues, BCF e comparações de revisões que usam o antigo podem perder o vínculo.
fix-what-type = O elemento e o seu tipo são de classes que não combinam. O que deve mudar?
fix-type = O tipo
fix-type-tip = O elemento continua como está
fix-element = O elemento
fix-element-tip = O elemento passa a ser da classe que o tipo pede
fix-what-measure = Este tipo de medida não aceita o número: um comprimento positivo, por exemplo, não pode ser zero. O que fazer com ele?
fix-number = Manter o número
fix-number-tip = O valor passa para um tipo de medida comum, que aceita qualquer número
fix-blank = Deixar em branco
fix-blank-tip = O valor sai do arquivo
fix-what-name = O mesmo nome aparece mais de uma vez, com valores diferentes. Qual deles fica?
fix-what-material = Cada elemento só pode ter um material associado, e estes têm mais de um. Qual fica?
fix-what-unit = O projeto tem mais de uma unidade para a mesma medida. Qual fica? O Clareza usa a primeira: com outra, as medidas do modelo mudam.
fix-first = O primeiro
fix-first-tip = Fica o que vem antes no arquivo
fix-last = O último
fix-last-tip = Fica o que vem por último no arquivo
fix-all = Todos, com outro nome
fix-all-tip = Nenhum valor se perde: o segundo ganha “(2)” no nome, e assim por diante
fix-what-common = Uma parede desta classe (IfcWallStandardCase) precisa ter camadas de material, e estas não têm. Elas passam para a classe comum, IfcWall, com a mesma forma e os mesmos dados. O mesmo vale para vigas, lajes e outros.
fix-what-place = Estes itens estão fora da estrutura do projeto. Onde eles ficam? A posição no 3D não muda.
fix-place-pick = Escolha o lugar…
fix-place-none = O arquivo não tem onde colocar estes itens. Crie uma issue para quem exportou o modelo.
fix-what-fill = Escreva o que falta. O mesmo valor vale para todos os itens da lista.
fix-what-owner = Os itens passam a apontar para o autor e o programa (IfcOwnerHistory) que o arquivo já tem ou, se não houver, para um novo.
fix-what-shape = Cada forma deve ser de um só elemento ou tipo. Os registros repetidos são removidos, e a forma dividida ganha uma cópia para cada dono. O 3D não muda.
fix-changes =
    { $n ->
        [1] { $n } mudança
       *[other] { $n } mudanças
    }
fix-more =
    … e mais { $n ->
        [1] { $n } mudança
       *[other] { $n } mudanças
    }
fix-line-id = { $what }: { $old } → novo GlobalId
fix-line-type =
    { $what } → { $to }, usado por { $n ->
        [1] { $n } elemento
       *[other] { $n } elementos
    }
fix-line-type-copy =
    { $what } → cópia como { $to }, para { $n ->
        [1] { $n } elemento
       *[other] { $n } elementos
    }
fix-line-shape-extra =
    { $what }: { $n ->
        [1] { $n } registro repetido removido
       *[other] { $n } registros repetidos removidos
    }
shape-owners = Donos da forma
fix-line-shape-copy =
    { $what }: { $n ->
        [1] { $n } cópia, para o outro dono
       *[other] { $n } cópias, uma para cada um dos outros donos
    }
fix-line-shape-both = { $what }: registros repetidos removidos: { $extra }; cópias para os outros donos: { $n }
rewrite-notation = Os valores passam a ser escritos do jeito que o padrão IFC pede. O conteúdo é o mesmo.
rewrite-ending = O final do registro é ajustado: saem os campos vazios que sobram ou entram os que faltam, também vazios.
rewrite-unit = A unidade passa a ser escrita do jeito que o padrão IFC pede. É a mesma unidade: Pa é N/m², e W é J/s.
rewrite-unit-kind = A unidade diz medir uma coisa e mede outra, como ft² marcada como comprimento. Ela passa a dizer o que mede. Os números não mudam.
rewrite-north = O norte do projeto passa a ter só duas direções. A terceira é zero, e o norte não muda.
rewrite-date = O registro diz que os dados foram criados, mas não quando mudaram pela última vez. A data de criação também vale para isso.
rewrite-address = Todos os campos do endereço estão vazios. Ele sai do arquivo.
rewrite-repeated = O mesmo dado aparece mais de uma vez, com o mesmo valor ou em branco. Os repetidos se juntam em um só, e nenhum valor se perde.
rewrite-layer = A layer passa a listar as peças de cada forma. Os elementos continuam na mesma layer.
rewrite-shape-type = O nome do tipo passa a combinar com o que a forma tem. A geometria não muda.
rewrite-empty-link = Estas relações não ligam nada a ninguém. Elas saem do arquivo.
rewrite-trim = Os vértices já dizem onde a aresta começa e termina, e a curva repete isso. A repetição sai, e a geometria não muda.
rewrite-origin = Estes itens não dizem onde estão, e por isso aparecem na origem. A origem passa a estar escrita, e o 3D não muda.
rewrite-space-link = Os ambientes passam a fazer parte do lugar em que estão, em vez de aparecer na lista de elementos dele. A posição no 3D não muda.
rewrite-items = { $n } itens
rewrite-line-removed = { $what }: removido
rewrite-line-joined = { $what }: conjuntos com o mesmo nome juntados
rewrite-stay =
    { $n ->
        [1] { $n } item fica como está: a correção não serve para ele.
       *[other] { $n } itens ficam como estão: a correção não serve para eles.
    }
rewrite-record = Registro
decide-line = fica { $kept }; sai { $out }
rewrite-repeated-sets = Conjuntos com nome repetido
fix-lost = Não existe na classe nova e será perdido: { $names }.
fix-stay =
    { $n ->
        [1] { $n } elemento não pode mudar de classe e fica como está.
       *[other] { $n } elementos não podem mudar de classe e ficam como estão.
    }
fix-nothing = Não há o que mudar com esta escolha.
fix-testing = Verificando como o modelo fica…
fix-result = Depois da correção: { $errors } e { $warnings } (antes, { $errors_before } e { $warnings_before })
fix-apply = Corrigir
fix-undo = O arquivo só muda ao salvar, e dá para desfazer.
fix-crashed = a verificação da correção parou por um erro interno
fix-step = Correção: { $what }
fix-err-none = Nenhum achado “{ $finding }” nestes modelos.
fix-err-many = Mais de uma correção com esse nome. Diga qual: { $names }.
fix-err-no-fix = Este achado não tem correção automática.
fix-err-clean = Nenhum elemento usa estes dados: Limpar dados os remove.
fix-err-choice = Diga o que escolher (choice): { $names }.
fix-err-value = Diga o valor de { $attr }.
fix-err-place = Diga o lugar: pavimento, edifício ou outro, por nome ou #id.
fix-err-cannot-hold = “{ $place }” não pode conter estes itens.
fix-place-left =
    { $n ->
        [1] 1 item continua como está
       *[other] { $n } itens continuam como estão
    }: “{ $place }” não pode contê-los.

# O que as regras WHERE pedem e o que o erro causa.
where-name = Este item precisa de nome. Sem ele, listas e verificações só mostram a classe ou o número.
where-type-class = O elemento e o seu tipo precisam combinar, como uma parede com um tipo de parede. Senão, outros programas podem ignorar o tipo ou colocar o elemento na classe errada.
where-user-defined = A opção escolhida foi USERDEFINED, e o arquivo precisa dizer também por escrito qual é. Sem o texto, não dá para saber o que o autor quis dizer.
where-derived-unit = Uma unidade composta, como m³/h, precisa juntar duas unidades ou elevar uma a uma potência. Esta é uma unidade simples escrita como composta, e alguns programas podem não a ler.
where-unit-dimensions = A unidade precisa combinar com o que ela mede, como metro para comprimento. Senão, outros programas podem converter os valores de forma errada.
where-unit-repeated = O projeto só pode ter uma unidade para cada tipo de medida. Com duas, cada programa pode escolher uma, e os valores deixam de bater.
where-north = O norte verdadeiro é uma direção no plano, com dois números (X e Y). Este tem um terceiro número, e alguns programas podem ignorar o norte.
where-dimension-count = A geometria tem 1, 2 ou 3 dimensões, e o arquivo diz outro número. Alguns programas podem não desenhar o que depende dele.
where-angle = A latitude ou a longitude tem graus, minutos ou segundos fora do limite, ou com sinais misturados. O lugar do projeto no mapa pode estar errado.
where-shape-items = A forma diz ser de um tipo, como uma extrusão, mas contém outro. Alguns programas podem não desenhar o elemento.
where-shape-kind = A forma precisa dizer de que tipo é, como uma extrusão ou um conjunto de faces. Sem isso, alguns programas podem não desenhar o elemento.
where-shape-context = A forma precisa estar ligada a um contexto geométrico do projeto, como Model ou Plan. Sem isso, alguns programas podem não desenhar o elemento.
where-shape-owner = Cada forma deve ser de um só elemento ou tipo. Esta é de vários ou de nenhum. O 3D pode estar certo, mas um programa mais rígido pode recusar o arquivo.
where-position = Este item precisa dizer onde fica. Sem a posição, os programas podem colocá-lo na origem do modelo.
where-axes = Uma posição precisa dar as duas direções, a de cima e a da frente, ou nenhuma. Com só uma, cada programa pode girar o item de um jeito.
where-profile-flat = O contorno de um perfil precisa ser plano, com duas coordenadas por ponto. Este tem três, e alguns programas podem não desenhar os elementos que o usam.
where-face-edges = Esta face tem uma borda com um tipo de curva que o padrão IFC não aceita ali. Alguns programas podem não desenhar a face.
where-edge-loop = As bordas de uma face precisam seguir uma à outra e fechar o contorno. Com uma falha, a face pode sumir ou sair errada.
where-curve-end = Uma curva aberta termina na sua única interrupção, e uma fechada não tem nenhuma. Os trechos desta estão marcados de outro jeito, e parte dela pode faltar em alguns programas.
where-curve-pieces = Os trechos de uma curva precisam seguir um ao outro, cada um começando onde o anterior termina. Aqui isso não acontece, e a linha pode sair quebrada.
where-path-end = O caminho desta forma não tem fim, e o arquivo não diz onde começar e parar. Os programas podem desenhá-la com o comprimento errado, ou não desenhar.
where-grid-axis = Cada eixo precisa estar em uma só direção de uma só malha. Este está em várias ou em nenhuma, e pode faltar em alguns programas.
where-same-property = Duas propriedades do mesmo conjunto têm o mesmo nome. Cada programa pode mostrar e verificar uma diferente.
where-same-set = Dois conjuntos de propriedades do mesmo item têm o mesmo nome. Cada programa pode mostrar e verificar um diferente.
where-same-quantity = Duas quantidades do mesmo conjunto têm o mesmo nome. Cada programa pode usar uma diferente.
where-range = Esta propriedade guarda uma faixa de valores, mas não tem mínimo nem máximo. Na prática, está vazia.
where-quantity-negative = Uma quantidade não pode ser negativa. Qualquer total que a use sai errado.
where-positive = Este valor precisa ser maior que zero. Um zero costuma indicar que o programa que exportou o arquivo não o preencheu.
where-not-negative = Este valor não pode ser negativo. A forma que o usa pode sair errada.
where-change-date = O histórico diz que o item foi criado ou alterado, mas não diz quando. Os elementos e o 3D não são afetados.
where-person = Uma pessoa precisa estar identificada, ao menos por nome ou sobrenome. Sem isso, não dá para saber quem fez o item.
where-address = O endereço está vazio: precisa ter ao menos a rua, a cidade, o país ou outra parte. Os elementos e o 3D não são afetados.
where-wall-layers = Uma parede desta classe precisa ter um conjunto de camadas de material, posicionado no seu eixo. Sem isso, outros programas podem não saber as camadas nem a espessura da parede.
where-one-material = Um elemento só pode ter um vínculo de material. Com mais de um, cada programa pode mostrar um material diferente.
where-material-target = Um material só pode ir para elementos, tipos, portas de conexão e peças estruturais. Este está ligado a outra coisa, e outros programas podem ignorá-lo.
where-layer-items = Uma layer que também guarda a aparência precisa listar as peças da geometria, e não as formas inteiras. Outros programas podem ignorar a cor ou a layer.
where-place-parent = Terrenos, edifícios, pavimentos e ambientes precisam estar dentro do projeto ou de outro lugar. Este está solto, e pode faltar na árvore de outros programas, junto com o que ele contém.
where-place-contained = Pavimentos, ambientes e outros lugares formam a estrutura do projeto, e não podem estar na lista de elementos de um lugar. Outros programas podem não os mostrar na árvore.
where-space-boundary = O limite de um ambiente precisa estar ligado ao tipo de elemento que ele indica: físico, como uma parede, ou virtual. Aqui os dois não combinam, e estudos de energia podem sair errados.
