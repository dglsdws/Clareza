edit-err-no-entity = instância #{ $id } não existe no modelo
edit-err-class = classe desconhecida no schema: { $class }
edit-err-attribute = atributo { $class }.{ $attr } não existe no schema
edit-err-invalid = valor inválido: { $why }
edit-err-model = modelo inválido ou corrompido: { $why }
edit-err-step = erro ao gerar STEP: { $why }
model-err-read = não foi possível ler o arquivo: { $why }
model-err-ifc = arquivo IFC inválido: { $why }
model-err-schema = schema não suportado: '{ $schema }' (suportados: IFC2X3, IFC4, IFC4X3)
type-automatic = Automático
type-automatic-tip = Mantém o tipo que a propriedade já tem. Uma propriedade nova vira texto curto (IfcLabel).
type-label = Texto curto (IfcLabel)
type-text = Texto longo (IfcText)
type-identifier = Identificador (IfcIdentifier)
type-boolean = Booleano (IfcBoolean)
type-logical = Lógico (IfcLogical)
type-integer = Inteiro (IfcInteger)
type-real = Real (IfcReal)
type-length = Comprimento (IfcLengthMeasure)
type-area = Área (IfcAreaMeasure)
type-volume = Volume (IfcVolumeMeasure)
type-positive = Comp. positivo (IfcPositiveLengthMeasure)
type-ratio = Razão (IfcRatioMeasure)
edit-undo-failed = Erro ao desfazer: { $e }
edit-redo-failed = Erro ao refazer: { $e }
edit-from-set = camada/conjunto
edit-apply-to = Aplicar a { $target }
edit-step-batch-attribute = Editar { $attr } em { $target }
edit-step-batch-attribute-some = Editar { $attr } em { $target } ({ $skipped } sem esse atributo)
edit-type-count =
    { $total ->
        [1] { $total } tipo
       *[other] { $total } tipos
    }
reclass-keep = (manter, se existir)
reclass-count =
    { $n ->
        [1] Reclassificar { $n } elemento
       *[other] Reclassificar { $n } elementos
    }
reclass-already =
    { $n ->
        [1] { $n } já é
       *[other] { $n } já são
    } { $class }
reclass-types-converted =
    { $n ->
        [1] { $n } tipo muda
       *[other] { $n } tipos mudam
    } junto
reclass-types-copied =
    { $n ->
        [1] { $n } tipo é copiado: outros elementos continuam usando o original
       *[other] { $n } tipos são copiados: outros elementos continuam usando os originais
    }
reclass-psets-renamed =
    { $n ->
        [1] { $n } Pset padrão renomeado
       *[other] { $n } Psets padrão renomeados
    }
reclass-lost =
    { $a } não cabe na classe nova e se perde em { $n ->
        [1] { $n } elemento
       *[other] { $n } elementos
    }
reclass-lost-types =
    { $a } do tipo não cabe na classe nova e se perde em { $n ->
        [1] { $n } tipo
       *[other] { $n } tipos
    }
reclass-blocked =
    { $n ->
        [1] { $n } elemento não pode mudar e fica como está
       *[other] { $n } elementos não podem mudar e ficam como estão
    }
edit-reloading = { $name } está sendo recarregado do disco; edite depois que a leitura terminar.
edit-failed = Erro ao editar IFC: { $e }
edit-saved = Salvo: { $name }
edit-saved-files =
    { $count ->
        [1] { $count } arquivo IFC salvo
       *[other] { $count } arquivos IFC salvos
    }
edit-save-failed = Não foi possível salvar { $file }: { $e }
edit-save-as-title = Salvar modelo IFC como
edit-zipped-ifc = IFC compactado
edit-saved-as = Salvo como: { $name }
edit-toggle-tip = Alternar modo de edição de informações do IFC
edit-save-as = Salvar IFC como…
edit-save-tip = Salvar alterações diretamente no arquivo IFC (Ctrl+S)
edit-address = Endereço
edit-apply-address = Aplicar endereço
edit-step-address = Editar endereço
edit-apply-attributes = Aplicar atributos
edit-step-attributes = Editar atributos
edit-type-missing = Tipo (atributo obrigatório ausente)
edit-apply-type = Aplicar ao tipo
edit-apply-type-tip = Altera o IfcTypeObject (afeta elementos que compartilham este tipo)
edit-step-type = Editar tipo do elemento
edit-pick-container = (selecionar contêiner)
edit-containment = Contenção
edit-containment-tip = IfcRelContainedInSpatialStructure (produtos em pavimento/ambiente)
edit-aggregation = Agregação
edit-aggregation-tip = IfcRelAggregates (ex.: IfcSpace em pavimento)
edit-keep-position = Manter posição 3D (ajustar placement)
edit-move = Realocar elemento
edit-step-move = Realocar na estrutura espacial
edit-scope = Escopo:
edit-scope-this = Só este
edit-scope-this-tip = Faz uma cópia: não altera outros elementos que compartilham o Pset ou o Tipo
edit-scope-shared = Compartilhado/Tipo
edit-scope-shared-tip = Edita o Pset compartilhado ou do IfcTypeObject diretamente
edit-property-remove = Remover propriedade
edit-value-apply = Aplicar valor
edit-step-value = Editar { $pset }.{ $prop }
edit-step-remove-property = Remover { $pset }.{ $prop }
edit-pset-remove = Remover Pset
edit-step-remove = Remover { $name }
edit-new-property = Nova propriedade
edit-pset-hint = ex.: Pset_WallCommon
edit-property-hint = ex.: FireRating
edit-property-add = Adicionar propriedade
edit-step-add-property = Adicionar { $pset }.{ $prop }
edit-material-rename = Renomear:
edit-material-this-tip = Troca o material apenas neste elemento (sem afetar os demais)
edit-material-model = No modelo
edit-material-model-tip = Renomeia o IfcMaterial diretamente no modelo inteiro
edit-from-type = do tipo
edit-material-remove-tip = Remover material deste elemento
edit-material-rename-tip = Aplicar novo nome do material
edit-step-material = Editar material: { $new_name }
edit-step-material-remove = Remover material { $name }
edit-material-pick = Material existente…
edit-material-hint = ex.: Aço Inox / Concreto C30
edit-category = Categoria
edit-category-hint = (opcional, ex.: Metal)
edit-material-assign = Atribuir material
edit-material-replace = Substituir
edit-step-material-assign = Atribuir material { $name }
edit-material-add-tip = Mantém os materiais atuais e acrescenta este
edit-step-material-add = Adicionar material { $name }
edit-class-remove = Remover classificação
edit-step-class-remove = Remover classificação { $label }
edit-class-system-hint = ex.: NBR 15965 / Uniclass
edit-class-code = Código
edit-class-title = Título
edit-optional = (opcional)
edit-class-add = Adicionar classificação
edit-step-class-add = Associar classificação { $code }
edit-system-remove = Desvincular do sistema
edit-step-system-remove = Desvincular do sistema { $gname }
edit-system-add = Vincular ao sistema
edit-step-system-add = Vincular ao sistema { $name }
edit-system-hint = Nome do sistema (existente ou novo)…
edit-batch =
    Edição em lote: { $total ->
        [1] { $total } elemento selecionado
       *[other] { $total } elementos selecionados
    }
edit-batch-attribute = Atributo em lote
edit-batch-on-type = Aplicar no Tipo (IfcTypeObject)
edit-batch-on-type-tip = Edita atributos do tipo (ex.: AssemblyPlace em IfcFurnitureType) de todos os elementos selecionados
edit-batch-field = Campo
edit-batch-pset = Property Set em lote
edit-batch-prop = Prop.
edit-batch-set = Definir ({ $total })
edit-step-batch-set =
    Definir { $pset }.{ $prop } em { $total ->
        [1] { $total } elemento
       *[other] { $total } elementos
    }
edit-batch-remove = Remover ({ $total })
edit-step-batch-remove =
    Remover { $pset }.{ $prop } de { $total ->
        [1] { $total } elemento
       *[other] { $total } elementos
    }
edit-batch-move = Realocação espacial em lote
edit-batch-move-apply =
    Mover { $total ->
        [1] { $total } elemento
       *[other] { $total } elementos
    }
edit-step-batch-move =
    Realocar { $total ->
        [1] { $total } elemento
       *[other] { $total } elementos
    }
edit-batch-material = Material em lote
edit-batch-assign = Atribuir ({ $total })
edit-batch-assign-tip = Substitui o material dos elementos selecionados
edit-step-batch-assign =
    Atribuir material { $name } em { $total ->
        [1] { $total } elemento
       *[other] { $total } elementos
    }
edit-batch-add = Adicionar ({ $total })
edit-step-batch-add =
    Adicionar material { $name } em { $total ->
        [1] { $total } elemento
       *[other] { $total } elementos
    }
edit-batch-system = Sistema e Classificação em lote
edit-batch-link = Vincular
edit-step-batch-link =
    Vincular { $total ->
        [1] { $total } elemento
       *[other] { $total } elementos
    } ao sistema { $name }
edit-batch-system-hint = Nome do sistema…
edit-batch-class-hint = ex.: NBR 15965
edit-batch-classify =
    Classificar { $total ->
        [1] { $total } elemento
       *[other] { $total } elementos
    }
edit-step-batch-classify =
    Classificar { $total ->
        [1] { $total } elemento
       *[other] { $total } elementos
    } como { $code }
edit-bad-boolean = Valor booleano inválido: "{ $raw }" (use sim/não ou true/false)
edit-bad-logical = Valor lógico inválido: "{ $raw }" (use sim/não ou true/false/unknown)
edit-bad-integer = Inteiro inválido: "{ $raw }"
edit-bad-number = Número inválido: "{ $raw }"
edit-missing-tip = { $name }: atributo obrigatório ausente ($) no arquivo IFC
edit-missing-pick = (ausente: escolha!)
edit-empty = (vazio)
edit-yes = Sim (T)
edit-no = Não (F)
edit-unknown = Desconhecido (U)
reclass-search = Buscar classe (IfcWall, parede…)
reclass-none = Nenhuma classe encontrada.
reclass-new = Nova classe
reclass-pick = Escolher classe…
reclass-object-type = Descrição do tipo (ObjectType)
reclass-psets = Renomear Psets padrão
reclass-psets-tip = Ex.: Pset_BuildingElementProxyCommon passa a Pset_WallCommon. As propriedades não mudam.
reclass-button = Reclassificar ({ $n })
reclass-nothing = Nenhum elemento a mudar
reclass-user-defined = USERDEFINED pede a descrição do tipo
reclass-step = { $label } como { $class }
edit-err-guid = GlobalId identifica o elemento entre revisões e não pode ser editado
edit-err-derived = atributo derivado { $class }.{ $attr } não pode ser editado
edit-err-attr-count = #{ $entity_id } ({ $class }) tem { $found } atributos, esperados { $expected }
edit-err-required = atributo obrigatório { $attr_name } não pode ser vazio ($)
edit-err-enum = { $attr_name }: esperado valor de enumeração { $name }
edit-err-enum-value = { $attr_name }: "{ $upper }" não pertence a { $name }
edit-err-type = { $attr_name }: tipo { $name } não é editável diretamente como atributo simples
edit-err-reference = { $attr_name }: atributo de referência/agregado não editável diretamente
edit-err-angle = { $attr_name }: "{ $s }" não é um ângulo válido. Escreva como 23° 33' 1,5" S ou -23,5504
edit-err-address = um endereço precisa de pelo menos um destes: local interno, rua, caixa postal, cidade, estado, CEP ou país
edit-err-address-purpose = com a finalidade USERDEFINED, preencha UserDefinedPurpose
edit-err-contact = um endereço deste tipo precisa de pelo menos um destes: telefone, fax, pager, e-mail, página na internet ou mensageiro
edit-err-role = uma função precisa do campo Role
edit-err-role-own = com a função USERDEFINED, preencha UserDefinedRole
edit-err-person = uma pessoa precisa de sobrenome ou nome (a partir do IFC4, a identificação também basta)
edit-err-coordinates = as coordenadas precisam ser números, e a escala, maior que zero
edit-err-latitude = a latitude vai de -90 a 90 graus e a longitude, de -180 a 180
edit-err-crs = o sistema de coordenadas precisa de um nome, como EPSG:31983
edit-err-new-georef = este arquivo não tem georreferência: para criar uma, informe o sistema de coordenadas, o Leste e o Norte
edit-err-other-georef = este arquivo é posicionado no mapa de um jeito que o Clareza não altera
edit-err-rigid = a georreferência deste arquivo (IfcRigidOperation) só desloca: não aceita giro nem escala
edit-err-no-context = o arquivo não tem contexto geométrico
edit-err-no-site = o arquivo não tem IfcSite
edit-err-header = o { $record } do cabeçalho não tem todos os campos
edit-err-integer = { $attr_name }: inteiro inválido "{ $s }"
edit-err-want-integer = { $attr_name }: esperado inteiro
edit-err-nan = { $attr_name }: número inválido (NaN/infinito)
edit-err-ambiguous = { $attr_name }: "{ $s }" é ambíguo: escreva { $thousands } (milhar) ou { $decimal } (decimal)
edit-err-number = { $attr_name }: número inválido "{ $s }"
edit-err-want-number = { $attr_name }: esperado número
edit-err-boolean = { $attr_name }: booleano inválido "{ $s }"
edit-err-want-boolean = { $attr_name }: esperado booleano
edit-err-binary = { $attr_name }: atributo binário não suportado
edit-err-arg-count = #{ $id } ({ $class }) tem { $found } argumento(s), o schema pede { $expected }; corrija o arquivo antes de editar
edit-err-material-name = nome do material não pode ser vazio
edit-err-material-set = o elemento usa um conjunto de camadas, perfis ou constituintes: use "Substituir" ou edite o material dentro do conjunto
edit-err-not-material = #{ $material_id } não é um IfcMaterial
edit-err-material-unlinked = o material #{ $material_id } não está associado a este elemento
edit-err-material-in-set = o material faz parte de um conjunto de camadas, perfis ou constituintes: remova o conjunto inteiro ("Remover todos") ou troque o material
edit-err-material-type = o material vem do tipo do elemento: remova-o no tipo ou atribua outro material à ocorrência
edit-err-names = nome do Property Set e da propriedade não podem ficar vazios
edit-err-last-property = o conjunto #{ $pset_id } ficaria vazio, mas também é usado por #{ $other } ({ $class }); remova o conjunto inteiro em vez da última propriedade
edit-err-does-not-fit = "{ $text }" não serve para { $ty }
edit-err-not-value-type = { $ifc_type } não é um tipo de valor de propriedade em { $schema }
edit-err-value-does-not-fit = "{ $v }" não serve para { $name }
edit-err-value-ambiguous = "{ $t }" é ambíguo: escreva { $thousands } (milhar) ou { $decimal } (decimal)
edit-err-value-number = "{ $t }" não é um número válido para { $ty } (use só o número, sem unidade)
edit-err-value-integer = "{ $t }" não é um número inteiro válido para { $ty }
edit-err-value = "{ $t }" não é um valor válido para { $ty } (use Sim/Não ou true/false)
reclass-err-used = usado em #{ $id } { $by }.{ $attr }, que não aceita { $class }
reclass-err-target = { $class } não pode ser usada como classe de destino
reclass-err-predefined = "{ $p }" não é um PredefinedType de { $class }
reclass-err-source = { $class } não pode ser reclassificado
reclass-err-blocked = #{ $id } não pode virar { $class }: { $why }
edit-err-system-name = nome do sistema não pode ser vazio
edit-err-not-group = #{ $group_id } não é um IfcGroup/IfcSystem
edit-err-code = código de classificação não pode ser vazio
edit-err-into-itself = não é possível mover um elemento para dentro dele mesmo
edit-err-not-spatial = #{ $target_container_id } ({ $class }) não é um elemento da estrutura espacial
edit-err-cannot-contain = #{ $target_container_id } ({ $class }) não pode conter elementos: escolha um terreno, edifício, pavimento ou ambiente
edit-err-dup-class = #{ $id } não é um elemento da construção
edit-err-dup-inside = um é parte do outro
edit-err-dup-part = ele tem partes, como { $name }, e elas não podem passar para outro arquivo
edit-err-dup-parts = os dois têm partes, como { $name }: remova antes as cópias das partes
edit-err-dup-group = ele está em { $name }, e isso não pode passar para outro arquivo
edit-err-dup-hole = ele tem um furo com algo dentro ou está em um, { $name }, e isso não pode passar para outro arquivo
edit-err-dup-link = ele está conectado a { $name }, e isso não pode passar para outro arquivo
edit-err-cycle = realocação criaria um ciclo na estrutura espacial
value-set-point = valor de referência: { $value }
value-thickness = { $name } (espessura { $thickness }{ $unit })
edit-err-without = { $class } sem { $attr }
edit-class-code-hint = ex.: 2C.10
edit-empty-null = (vazio / $)
edit-empty-clears = (vazio = limpar, $)
