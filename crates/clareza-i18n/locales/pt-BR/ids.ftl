ids-load-title = Carregar regras IDS 1.0
ids-folder-title = Carregar pasta de regras IDS
ids-invalid-files =
    { $n ->
        [1] { $n } arquivo IDS inválido
       *[other] { $n } arquivos IDS inválidos
    } (ex.: { $first })
ids-passed = Aprovado (IDS)
ids-failed = Reprovado (IDS)
ids-load-tip = Carregar um ou mais arquivos .ids
ids-folder-tip = Carregar todos os .ids de uma pasta
ids-remove-all = Remover todas as regras IDS
ids-empty =
    Nenhuma regra IDS carregada.
    Clique em IDS… / Pasta… ou arraste arquivos .ids para a janela.
ids-ready =
    { $n ->
        [1] { $n } arquivo IDS pronto
       *[other] { $n } arquivos IDS prontos
    }. Abra um ou mais modelos IFC para verificar.
ids-color-button = Colorir
ids-color = Colorir status
ids-color-tip = Colorir elementos no 3D por Aprovado / Reprovado / Não aplicável
ids-isolate-tip = Isolar todos os elementos reprovados no 3D
ids-focus = Foco: { $spec_name }
ids-focus-clear = Voltar a considerar todas as especificações
ids-remove-file = Remover este arquivo IDS
ids-color-one = Colorir esta especificação
ids-element-tip = Clique para ir até o elemento no 3D (botão direito: criar issue)
ids-element-passed = IDS: Aprovado ({ $n })
ids-element-failed =
    IDS: { $failed ->
        [1] { $failed } falha
       *[other] { $failed } falhas
    } · { $passed ->
        [1] { $passed } aprovada
       *[other] { $passed } aprovadas
    }
ids-element-ok = Atende a todas as especificações aplicáveis.
ids-err-read = não foi possível ler { $file }: { $e }
ids-audit-version = ifcVersion desconhecido: { $versions }
ids-audit-prohibited = especificação proibida (maxOccurs=0) não pode ter requisitos
ids-audit-entity-clash = a entidade exigida { $entity } nunca coincide com a aplicabilidade ({ $schema })
ids-audit-datatype = dataType desconhecido em { $schema }: { $dt }
ids-audit-property = propriedade ({ $dt })
ids-audit-case = nome de entidade deve estar em maiúsculas: "{ $n }"
ids-audit-entity = entidade inexistente em { $schema }: "{ $n }"
ids-audit-no-entity = nenhuma entidade de { $schema } corresponde a { $wanted }
ids-audit-predefined = tipo predefinido "{ $v }" não existe para { $n }
ids-audit-attribute = atributo { $n }
ids-audit-inverse = atributo inverso não pode ser verificado: { $n }
ids-audit-derived = atributo derivado não pode ser verificado: { $n }
ids-audit-no-attribute = atributo inexistente em { $schema }: { $n }
ids-audit-complex = { $what } não é um valor simples (objeto, lista ou select)
ids-audit-pattern = { $what }: padrão (pattern) só vale para textos
ids-audit-bounds = { $what }: limites numéricos num valor que não é número
ids-audit-value = { $what }: "{ $s }" não é um valor válido para o tipo
ids-facet-attribute = atributo { $name } = { $v }
ids-facet-attribute-filled = atributo { $name } preenchido
ids-facet-classification = classificação
ids-facet-property = propriedade { $pset }.{ $prop }
ids-facet-material = material { $v }
ids-facet-any-material = algum material
ids-any-relation = qualquer relação
ids-facet-part = parte de { $entity } ({ $rel })
ids-facet-typed = { $name } do tipo { $kind }
ids-err-root = não é um arquivo IDS (elemento raiz <{ $name }>)
ids-err-no-info = IDS sem <info>
ids-err-no-title = IDS sem <title>
ids-err-no-specs = IDS sem <specifications>
ids-err-spec = especificação { $n }: { $e }
ids-err-empty = IDS sem especificações
ids-err-no-name = sem nome
ids-err-no-version = sem ifcVersion
ids-err-no-applicability = sem <applicability>
ids-err-min = minOccurs inválido: { $v }
ids-err-max = maxOccurs inválido: { $v }
ids-err-no-facets = aplicabilidade sem facetas
ids-err-cardinality = cardinalidade inválida: { $c }
ids-err-child = <{ $tag }> sem <{ $name }>
ids-err-part-entity = <partOf> sem <entity>
ids-err-facet = faceta desconhecida <{ $other }>
ids-err-entity-name = <entity> sem <name>
ids-err-no-value = <{ $tag }> sem valor
ids-err-limit = limite inválido em <{ $tag }>: { $v }
ids-err-length = comprimento inválido em <{ $tag }>: { $v }
ids-value-one-of = um de [{ $list }]
ids-value-pattern = padrão /{ $p }/
ids-value-length =
    { $l ->
        [1] { $l } caractere
       *[other] { $l } caracteres
    }
ids-value-min-length =
    ao menos { $l ->
        [1] { $l } caractere
       *[other] { $l } caracteres
    }
ids-value-max-length =
    até { $l ->
        [1] { $l } caractere
       *[other] { $l } caracteres
    }
ids-value-total-digits =
    no máximo { $n ->
        [1] { $n } algarismo
       *[other] { $n } algarismos
    }
ids-value-fraction-digits =
    no máximo { $n ->
        [1] { $n } algarismo
       *[other] { $n } algarismos
    } depois da vírgula
ids-value-bad-pattern = padrão inválido /{ $pattern }/: { $e }
ids-value-too-many-patterns = os padrões deste arquivo ocupam memória demais
ids-skipped = não vale para { $schema } (ifcVersion: { $versions })
ids-prohibited-count =
    { $n ->
        [1] { $n } elemento aplicável
       *[other] { $n } elementos aplicáveis
    } numa especificação proibida
ids-should-not-exist = não deveria existir
ids-none-applicable = nenhum elemento aplicável (a especificação é obrigatória)
ids-prohibited = proibido: { $facet }
ids-why-class = é { $class }, esperado { $want }
ids-why-no-predefined = sem tipo predefinido (esperado { $want })
ids-why-predefined = tipo predefinido "{ $found }", esperado { $want }
ids-why-no-attribute = não tem o atributo { $name }
ids-why-attribute-missing = { $name } não preenchido
ids-why-attribute = { $name } = { $c }, esperado { $want }
ids-why-not-simple = { $name } não é um valor simples para comparar
ids-why-attribute-empty = atributo { $name } vazio
ids-why-no-pset = sem o conjunto { $pset }
ids-why-no-property = { $pset } sem a propriedade { $prop }
ids-why-kind = { $label }: propriedade { $kind } não é verificável
ids-why-property-empty = { $label } vazia
ids-untyped = sem tipo
ids-why-datatype = { $label } é { $got }, esperado { $dt }
ids-why-value = { $label } = { $found }, esperado { $want }
ids-kind-reference = de referência
ids-kind-complex = complexa
ids-kind-composite = composta
ids-why-no-classification = sem classificação
ids-no-system = (sem sistema)
ids-want-system = sistema { $system }
ids-want-code = código { $code }
ids-why-classification = classificação { $found }; esperado { $want }
ids-why-no-material = sem material
ids-why-material = materiais [{ $found }], esperado { $want }
ids-why-not-part = não faz parte de nada ({ $rel })
ids-why-part = faz parte de [{ $found }], esperado { $want }
ids-attribute-blank = vazio
ids-attribute-unknown = desconhecido (UNKNOWN)
ids-attribute-empty-list = é uma lista vazia
ids-facet-of-system = do sistema { $system }
ids-facet-filled = preenchida
ids-no-relation = nenhuma relação
