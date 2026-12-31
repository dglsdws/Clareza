clean-reread-failed = o arquivo limpo não pôde ser relido: { $e }
clean-crashed = a limpeza foi interrompida por um erro interno
clean-safe = Limpeza segura
clean-empty = Propriedades e conjuntos vazios
clean-empty-tip = Propriedades sem valor (ou só com espaços) e os conjuntos que ficam sem nenhuma.
clean-types = Tipos sem uso
clean-types-tip = Tipos sem nenhum elemento, com os conjuntos deles. Tipos de biblioteca ficam.
clean-materials = Materiais e estilos sem uso
clean-materials-tip = Materiais e estilos a que nenhum elemento ou tipo se refere.
clean-orphans = Entidades órfãs
clean-orphans-tip = Entidades que nada no arquivo usa: sobras de exportação.
clean-merge = Unificar geometria idêntica
clean-merge-tip = Pontos, perfis e sólidos escritos várias vezes passam a ser gravados uma só. A forma, a posição e a cor dos elementos não mudam.
clean-merge-materials = Unificar materiais e estilos idênticos
clean-merge-materials-tip = Materiais, camadas, estilos e cores escritos várias vezes passam a ser gravados uma só. Só os iguais em tudo, também nos dados.
clean-merge-properties = Unificar propriedades idênticas
clean-merge-properties-tip = A mesma propriedade com o mesmo valor, em vários conjuntos, passa a ser gravada uma vez só. Cada conjunto continua com todas as suas propriedades.
clean-storeys = Pavimentos vazios
clean-storeys-tip = Pavimentos sem nada dentro, com os dados deles. Níveis usados só como referência também saem.
clean-choice = À escolha
clean-ids-title = Propriedades fora do IDS
clean-ids = Manter só o que o IDS exige
clean-ids-tip = Cada regra vale para os elementos a que ela se aplica: uma propriedade fica se alguma regra daquele elemento a cita.
clean-ids-none = Carregue um arquivo IDS na aba Verificação
clean-ids-uncovered = Também em elementos sem regra
clean-ids-uncovered-tip = Sem isto, elementos a que nenhuma regra de propriedade se aplica ficam como estão. Com isto, perdem todas as propriedades.
clean-ids-quantities = Incluir quantidades (Qto)
clean-by-name = Remover conjuntos pelo nome
clean-no-sets = O modelo não tem conjuntos de propriedades.
clean-ids-kept = O que os IDS carregados exigem é mantido.
clean-filter-sets = Filtrar conjuntos
clean-software = De software
clean-software-tip = Marcar os conjuntos fora do padrão buildingSMART (nomes sem Pset_ ou Qto_)
clean-software-none = Todos os conjuntos deste modelo são do padrão
clean-none = Nenhum
clean-preview = Prévia
clean-calculating = Calculando…
clean-nothing-options = Nada a limpar com estas opções.
clean-size = Tamanho
clean-entities = Entidades
clean-sets-kept = { $n } conjuntos marcados ficam, só com o que o IDS exige
clean-saved = Salvo: { $file }
clean-verified = Conferido
clean-verified-tip =
    O arquivo limpo foi relido e comparado com o original:
    { $objects } objetos mantidos, { $shapes } geometrias idênticas,
    nenhum erro de integridade nem falha de IDS a mais.
clean-rejected = Reprovado na conferência
clean-verifying = Conferindo com o original…
clean-save = Salvar arquivo limpo…
clean-save-tip = Grava um arquivo novo. Para trocar o original, escolha o nome dele.
clean-save-wait = Disponível quando a conferência terminar sem problemas
clean-nothing = Nada a limpar
clean-replace = Abrir no lugar do atual
clean-replace-tip = Troca o modelo aberto por { $file }
clean-save-title = Salvar arquivo limpo
clean-compressed = IFC compactado
clean-save-open = { $model } está aberto: escolha outro nome para o arquivo limpo.
clean-save-failed = Não foi possível salvar { $file }: { $e }
clean-bad-objects =
    { $n ->
        [1] { $n } objeto
       *[other] { $n } objetos
    } faltando
clean-bad-shapes =
    { $n ->
        [1] { $n } geometria alterada
       *[other] { $n } geometrias alteradas
    }
clean-bad-errors =
    { $n ->
        [1] { $n } erro de integridade novo
       *[other] { $n } erros de integridade novos
    }: { $code }
clean-bad-ids = Regra de IDS com mais falhas: { $name }
clean-line-props =
    { $n ->
        [1] propriedade vazia
       *[other] propriedades vazias
    }
clean-line-sets =
    { $n ->
        [1] conjunto vazio
       *[other] conjuntos vazios
    }
clean-line-by-name =
    { $n ->
        [1] conjunto removido pelo nome
       *[other] conjuntos removidos pelo nome
    }
clean-line-not-ids =
    { $n ->
        [1] propriedade não exigida pelo IDS
       *[other] propriedades não exigidas pelo IDS
    }
clean-line-types =
    { $n ->
        [1] tipo sem uso
       *[other] tipos sem uso
    }
clean-line-materials =
    { $n ->
        [1] material sem uso
       *[other] materiais sem uso
    }
clean-line-styles =
    { $n ->
        [1] item de estilo sem uso
       *[other] itens de estilo sem uso
    }
clean-line-orphans =
    { $n ->
        [1] entidade órfã
       *[other] entidades órfãs
    }
clean-line-dependents =
    { $n ->
        [1] dependente dos itens acima
       *[other] dependentes dos itens acima
    }
clean-line-merged =
    { $n ->
        [1] geometria repetida unificada
       *[other] geometrias repetidas unificadas
    }
clean-line-merged-materials =
    { $n ->
        [1] material ou estilo repetido unificado
       *[other] materiais e estilos repetidos unificados
    }
clean-line-merged-properties =
    { $n ->
        [1] propriedade repetida unificada
       *[other] propriedades repetidas unificadas
    }
clean-line-storeys =
    { $n ->
        [1] pavimento vazio
       *[other] pavimentos vazios
    }
clean-bad-data =
    { $n ->
        [1] { $n } objeto
       *[other] { $n } objetos
    } com outros dados
clean-bad-lost =
    { $n ->
        [1] { $n } objeto perdeu
       *[other] { $n } objetos perderam
    } dados que ninguém pediu para remover
clean-no-set = O modelo não tem o conjunto { $names }.
clean-told = De { $before } para { $after } ({ $change }).
clean-file = { $stem } - limpo.{ $ext }
clean-set-tip = { $elements } elementos, { $props } propriedades distintas
clean-set-standard = Nome do padrão buildingSMART
clean-set-own = Fora do padrão buildingSMART
clean-err-unreadable =
    o arquivo tem { $n ->
        [1] { $n } instância que não pôde ser lida
       *[other] { $n } instâncias que não puderam ser lidas
    }; corrija-o antes de limpar (veja a verificação de integridade)
clean-err-step = erro ao gerar STEP: { $e }
clean-original = { $stem } - original.{ $ext }
clean-copy-failed = Não foi possível guardar uma cópia de { $file }, e nada foi alterado: { $e }
clean-over-title = Trocar o original?
clean-over-about = O arquivo limpo ocupa o lugar de { $file }, e o modelo é aberto de novo. Desfazer (Ctrl+Z) não traz de volta o que foi removido.
clean-over-changed = Outro programa mudou este arquivo depois que ele foi aberto. Sem uma cópia, essa mudança se perde.
clean-over-keep = Guardar uma cópia do original na mesma pasta
clean-over-go = Trocar
clean-over-done = Limpo: { $file }
clean-over-done-copy = Limpo: { $file }. O original está em { $copy }
