rules-group-off = Grupo desligado
rules-incomplete = Regra incompleta
rules-no-elements = Nenhum elemento encontrado
rules-failed-error = Reprovada (erro)
rules-failed-warning = Reprovada (aviso)
rules-has-no-data = Há elementos sem dado
rules-passed = Aprovada
rules-rule = Regra
rules-rule-tip = Criar uma regra: "Elementos onde…" + "devem ter…"
rules-group = Grupo
rules-group-tip = Criar um grupo de regras
rules-new-group = Novo grupo
rules-step-group = Criar grupo de regras
rules-more-tip = Importar e exportar regras
rules-import = Importar regras…
rules-import-tip = Juntar às atuais os grupos de um arquivo
rules-export-all = Exportar todas…
rules-empty =
    Nenhuma regra.
    Crie uma em "Regra" ou importe um arquivo pelo menu ao lado.
    As regras ficam guardadas na sessão.
rules-isolate-tip = Mostrar no 3D só os elementos reprovados
rules-focus-all = Foco: todas as regras
rules-focus-clear = Voltar a considerar todas as regras
rules-count = Regras:
rules-count-passed = Aprovadas
rules-count-failed = Reprovadas
rules-count-no-data = Sem reprovação, mas com elementos sem dado
rules-count-incomplete = Incompletas ou sem nenhum elemento encontrado
rules-need-model = Abra um modelo para verificar.
rules-group-check-tip = Verificar as regras deste grupo
rules-group-more = Opções do grupo
rules-new-in-group = Nova regra neste grupo
rules-group-empty = Grupo sem regras.
rules-step-rename = Renomear grupo { $name }
rules-step-duplicate = Duplicar regra { $name }
rules-step-delete = Excluir regra { $name }
rules-deleted = Regra "{ $name }" excluída.
rules-step-group-delete = Excluir grupo { $name }
rules-group-deleted = Grupo "{ $name }" excluído.
rules-import-title = Importar regras
rules-file-kind = Regras do Clareza
rules-step-import = Importar { $name }{ $mark }
rules-import-known = Os grupos do arquivo já estavam aqui.
rules-imported =
    { $n ->
        [1] { $n } grupo importado
       *[other] { $n } grupos importados
    }.
rules-imported-some =
    { $n ->
        [1] { $n } grupo importado
       *[other] { $n } grupos importados
    }; { $k ->
        [1] { $k } já estava
       *[other] { $k } já estavam
    } aqui.
rules-file-default = regras
rules-export-title = Exportar regras
rules-exported = Regras gravadas em { $file }.
rules-export-failed = Não foi possível exportar as regras: { $e }
rules-edit = Editar regra
rules-new = Nova regra
rules-save = Salvar regra
rules-name-hint = Ex.: Largura mínima das portas
rules-severity = Gravidade
rules-of-data = Dados dos elementos
rules-of-data-tip = Classe, nome, propriedades, medidas e ambientes
rules-of-space = Espaço livre
rules-of-space-tip = Folga em volta dos elementos, para manutenção ou uso
rules-of-files = Nome dos arquivos
rules-of-files-tip = O nome e a revisão de cada arquivo IFC aberto
rules-where-all = Todos os elementos dos modelos abertos.
rules-where = Elementos onde…
rules-ignore-none = Todo elemento com geometria conta.
rules-ignore = Não contar como obstáculo…
rules-must-none = Diga o que verificar nesses elementos.
rules-must = devem ter…
rules-need-model-result = Abra um modelo para ver o resultado.
rules-element-ok = Atende a todas as regras que se aplicam a ele.
rules-new-rule = Nova regra…
rules-export-group = Exportar grupo…
rules-group-delete =
    Excluir grupo ({ $n ->
        [1] { $n } regra
       *[other] { $n } regras
    })
rules-duplicate = Duplicar…
rules-color-one = Colorir esta regra
rules-isolate-failed = Isolar reprovados ({ $n })
rules-select-failed = Selecionar reprovados
rules-issue-failed = Criar issue dos reprovados…
rules-select-no-data = Selecionar os sem dado ({ $n })
rules-nothing-matches = Nenhum elemento atende ao "onde": a regra não verifica nada.
rules-derived =
    { $n ->
        [1] { $n } elemento
       *[other] { $n } elementos
    } com valor medido ou deduzido da geometria: o IFC não informa.
rules-no-unit = Valor sem unidade: comparado em { $u }, como está no modelo.
rules-mixed-units = Os modelos usam unidades diferentes ({ $units }). Escreva a unidade no valor, como "800 mm".
rules-options = Opções da regra
rules-ratio-tip = Aprovados / verificados
rules-name-tip-files =
    { $name }
    Dois cliques editam
rules-name-tip =
    { $name }
    Clique colore no 3D; dois cliques editam
rules-text-files = O nome de cada arquivo deve seguir { $pattern }
rules-text-all = Todos os elementos devem ter { $must }.
rules-text = Elementos onde { $filter } devem ter { $must }.
rules-element-tip =
    { $head }
    Clique para ir até o elemento no 3D (botão direito: criar issue)
rules-select-obstacles = Selecionar com os obstáculos ({ $n })
rules-no-data-count = Sem dado ({ $n })
rules-revision = revisão { $r }
rules-space-must = devem ter livres…
rules-distance-tip = Distância com a unidade, como "80 cm". Vazio: não é exigido.
space-around = Em volta
rules-sides-4 = Equipamento solto no ambiente
rules-sides-3 = Encostado em uma parede, como vaso e pia
rules-sides-2 = No canto
rules-sides-1 = Basta um lado
rules-sides-note = os lados mais apertados são dispensados
space-access = Acesso
rules-access-tip = O IFC não diz qual é a frente: basta um dos lados estar livre
rules-access-width = por pelo menos um lado; largura
rules-of-element = do elemento
rules-access-height = altura
rules-access-height-tip = A partir da base do elemento
space-above = Acima
space-below = Abaixo
rules-skip-connected = Não contar tubos, dutos, conexões e registros ligados ao elemento
rules-files-must = O nome de cada arquivo, sem o .ifc, deve seguir…
rules-pattern-from = Partir de um arquivo
rules-pattern-hint = {"*-[ARQ|EST|HID]-###_R<##>"}
rules-pattern-from-tip = Monta um padrão inicial com o nome de um arquivo aberto
rules-pattern-symbols = Símbolos do padrão
rules-pattern-example = Aceita, por exemplo: { $example }
rules-and-tip = Todas as condições precisam valer
rules-or-tip = Basta uma das condições valer
rules-condition-remove = Remover condição
rules-condition = Condição
rules-bad-pattern = O padrão de { $title } não vale: { $e }.
rules-missing-value = Falta o valor de { $title }.
rules-not-number = O valor de { $title } precisa ser um número.
rules-summary-files = Arquivos: { $pattern }
rules-summary-space = { $space } livres
rules-files-missing = Falta o padrão do nome dos arquivos.
rules-files-bad = O padrão não vale: { $e }.
rules-require-missing = Falta dizer o que os elementos devem ter.
rules-why-no-data = { $title }: sem dado (exigido: { $want })
rules-why-not-comparable = { $title }: { $cell }{ $how } não é comparável (exigido: { $want })
rules-why-not-number = { $title }: "{ $cell }" não é um número (exigido: { $want })
rules-why-empty = { $title }: vazio (exigido: { $want })
rules-why = { $title }: { $cell }{ $how } (exigido: { $want })
rules-file-newer = a revisão { $revision } do mesmo arquivo também está aberta
rules-file-other = há outra revisão do mesmo arquivo aberta: { $revision }
rules-err-file-why = não é um arquivo de regras do Clareza ({ $e })
rules-err-file = não é um arquivo de regras do Clareza
space-access-width = Largura do acesso
space-access-height = Altura do acesso
space-bad-distance = { $title }: escreva a distância com a unidade, como "80 cm".
space-missing = Falta dizer quanto espaço deve ficar livre.
space-text-around = em volta
space-text-access = { $distance } de acesso por um lado
space-no-geometry = Sem geometria própria para medir o espaço
space-around-sides = Em volta ({ $n } de 4 lados)
space-access-best = Acesso, no melhor lado
space-more = mais { $n }
space-none-free = nenhum espaço livre
space-free = { $distance } livres
space-why = { $side }: { $free } (exigido: { $wanted }), por causa de { $by }
rules-default-group = Geral
rules-copy-name = { $name } (cópia)
rules-step-group-on = Ligar grupo { $name }
rules-step-group-off = Desligar grupo { $name }
rules-step-edit = Editar regra { $name }
rules-step-create = Criar regra { $name }
rules-element-passed =
    Regras: { $n ->
        [1] { $n } aprovada
       *[other] { $n } aprovadas
    }
rules-element-failed =
    { $n ->
        [1] { $n } reprovada
       *[other] { $n } reprovadas
    }
rules-number-passed =
    { $n ->
        [1] { $n } aprovado
       *[other] { $n } aprovados
    }
rules-number-failed =
    { $n ->
        [1] { $n } reprovado
       *[other] { $n } reprovados
    }
rules-number-no-data = { $n } sem dado
rules-text-space = Elementos onde { $filter } devem ter livres: { $space }.
rules-text-space-all = Todos os elementos devem ter livres: { $space }.
rules-no-geometry = sem geometria
rules-all-sides = nos 4 lados
space-text-sides =
    { $n ->
        [1] em { $n } lado
       *[other] em { $n } lados
    }
rules-pattern-mark = Marque a revisão com < e > para apontar revisões antigas abertas.
rules-err-version = regras da versão { $version } (esta versão lê até a { $newest })
space-text-width = com { $distance } de largura
space-text-height = com { $distance } de altura
space-text-above = { $distance } acima
space-text-below = { $distance } abaixo
