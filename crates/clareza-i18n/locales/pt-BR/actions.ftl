act-all-visible = Tudo à mostra: { $n }.
act-view = Vista: { $name }.
act-ortho = Projeção ortográfica.
act-perspective = Projeção em perspectiva.
act-spaces-on = Ambientes à mostra.
act-spaces-off = Ambientes escondidos.
act-colors-original = Cores originais do IFC.
act-colors-by = Cores: { $name }.
act-nothing-selected = Nada está selecionado.
act-not-found = Não encontrado: { $names }.
act-no-element = Nenhum elemento encontrado.
act-also-not-found = ; não encontrado: { $names }
act-none-selected = Nada selecionado
act-no-geometry = Nenhum deles tem geometria para mostrar.
act-all-framed = Tudo o que está à mostra foi enquadrado.
act-frame-empty = Não há geometria para enquadrar.
act-cut-empty = Não há geometria em volta da qual cortar.
act-cut-nothing = Em { $axis } não sobra nada entre o mínimo e o máximo. O modelo vai de { $low } a { $high } m.
act-section-off = Sem corte.
act-section-box = Section Box ligada.
act-section-planes = Planos de corte ligados.
act-measure-two = A distância é entre 2 elementos, e as coordenadas são de 1; foram indicados { $n }.
act-measure-none = Um deles não tem geometria para medir.
act-measure-touch = { $label }: os elementos se tocam ou se cruzam.
act-measure = { $label }: { $value }.
act-measure-place = Centro de { $label }: { $at }.
act-nothing-asked = Faltou dizer o que mudar.
act-name-empty = O nome está vazio.
act-no-option = { $what }: “{ $text }” não existe. Use { $names }.
act-title-empty = O título está vazio.
act-too-many = Há mudanças demais de uma vez (o limite é { $max }).
act-bad-due = O prazo “{ $v }” não é aaaa-mm-dd.
act-missing-count = {""} Não encontrados: { $n }.
act-no-issue = Não há issue { $guid }.
act-comment-empty = O comentário está vazio.
act-issue-comment = Comentar na issue
act-issue-change = Alterar issue
act-issue-done = Issue { $name } atualizada.
act-issue-deleted = Issue { $name } excluída.
act-new-is-auto = “Novo” é dado pela rodada de clashes.
act-which-clashes = Diga quais clashes.
act-no-clash-found = Nenhum clash encontrado.
act-clashes-same = Os clashes já estavam assim.
act-status-one = Status do clash #{ $id }: { $status }
act-status-many = Status de { $n } clashes: { $status }
act-note-one = Nota do clash #{ $id }
act-note-many = Nota de { $n } clashes
act-clashes-done =
    { $n } { $n ->
        [1] clash alterado
       *[other] clashes alterados
    }.
act-no-test = Não há teste { $id }.
act-which-test = Diga o id do teste a excluir.
act-test-delete = Excluir teste { $name }
act-test-empty-side = {""} Atenção: nenhum elemento no lado { $side }.
act-test-run = {""} Falta rodar as verificações.
act-group-twice = Há mais de um grupo “{ $name }”.
act-rule-group = Diga o grupo da regra.
act-no-group = Não há grupo “{ $group }”.
act-no-rule = Não há regra “{ $name }” no grupo “{ $group }”.
act-rule-twice = Há mais de uma regra “{ $name }” no grupo.
act-which-rule = Diga o nome da regra a excluir.
act-rule-delete = Excluir regra { $name }
act-rule-deleted = Regra { $name } excluída.
act-rule-exists = Já há uma regra “{ $name }” no grupo.
act-rule-off = ; o grupo está desligado.
act-group-delete = Excluir grupo { $name }
act-group-exists = Já há um grupo “{ $n }”.
act-group-change = Alterar grupo { $name }
act-group-changed = Grupo { $name } alterado.
act-no-view = Não há vista salva { $id }.
act-which-view = Diga o id da vista a excluir.
act-view-delete = Excluir vista { $name }
act-view-deleted = Vista { $name } excluída.
act-view-name = Vista { $n }
act-no-set = Não há conjunto “{ $name }”.
act-set-delete = Excluir conjunto { $name }
act-set-deleted = Conjunto { $name } excluído.
act-which-elements = Diga quais elementos.
act-set-exists = Já há um conjunto “{ $n }”.
act-set-saved = Conjunto { $name } salvo: { $what }.
act-set-save = Salvar conjunto { $name }
act-test-kind = Falta o tipo do teste (kind).
act-bad-tolerance = A tolerância { $v } mm não vale.
act-test-tolerance = Falta a tolerância ou folga (tolerance_mm).
act-only-hard = Só um teste hard tem tolerância vertical.
act-rule-one = Diga um só: require, files ou space.
act-rule-files = Uma regra de nome de arquivo não tem condições de elementos.
act-bad-path = Caminho { $path }: { $why }.
act-path-full = escreva por inteiro, desde a unidade ou o servidor
act-path-bad = não é válido
act-path-odd = não é um arquivo ou pasta comum
act-path-missing = Não encontrei { $path }.
act-open-limit = paths: de 1 a { $max } por vez.
act-open-kind = { $path } não é um arquivo que o programa abre (ifc, ifczip, ids, bcf, bcfzip, { $rules } ou { $session }).
act-open-session = Abra a sessão sozinha: ela fecha o que está aberto.
act-open-previous = previous_revision_of vale para um só modelo, sem replace.
act-open-replace = replace só vale ao abrir modelos.
act-export-name = O nome do arquivo tem de acabar em .{ $names }.
act-not-file = { $path } não é um arquivo.
act-no-file-name = Falta o nome do arquivo.
act-ask-list = Ver a lista de arquivos
act-ask-close = Fechar o que está aberto agora
act-ask-open = Abrir { $name }
act-align-step = Alinhar por { $mode }
act-discipline-step = Disciplina de { $name }: { $discipline }
act-adjust-step = Ajuste de posição de { $name }
act-models-step = Organizar os modelos
act-models-arranged = Modelos organizados.
act-adjust-one-way = Para ajustar a posição de um modelo, informe o deslocamento e o giro, axes_of ou points: um deles.
act-adjust-twice = Ajuste um modelo por vez: cada encaixe parte de onde os modelos estão agora.
act-adjust-points = Os pontos não servem: informe um par, ou dois que não estejam um em cima do outro.
act-adjust-align-first = Mude o alinhamento primeiro e encaixe os modelos depois.
act-without-georef = {" "}Sem georreferência, nas coordenadas do arquivo: { $names }.
act-no-ids = Não há o IDS { $name } aberto. Abertos: { $names }.
act-which-files = Diga quais modelos ou arquivos IDS.
act-close-changed = Há mudanças não salvas no arquivo de { $names }. Salve ou desfaça antes.
act-close-last = Fechar o último modelo perderia o que não foi salvo ({ $names }). Salve a sessão antes.
act-files-closed =
    { $n ->
        [one] 1 arquivo fechado.
       *[other] { $n } arquivos fechados.
    }
act-files-dropped = Sai da sessão quando ela for salva: { $names }.
act-check-first = Nada foi verificado ainda, ou algo mudou desde então. Chame run_checks antes.
act-models-reloaded = Modelos lidos de novo do disco.
act-session-where = Este projeto ainda não tem arquivo de sessão: diga onde salvar.
act-session-saved = Sessão salva: { $path }.
act-models-written =
    { $n ->
        [one] 1 modelo salvo.
       *[other] { $n } modelos salvos.
    }
act-ask-write = Gravar { $name }
act-file-exists = { $path } já existe, e nada é gravado por cima. Escolha outro nome.
act-no-column = Não há a coluna “{ $n }”. Veja fields.
act-folder-failed = Não foi possível ler { $path }.
act-no-result = { $name } ainda não tem resultado
act-change-error = Mudança { $k }: { $e }
act-nothing-to-change = Nada a alterar.
act-to-change = { $what } a alterar.
act-left-out = {""} Ficaram de fora: { $n } ({ $why }).
act-out-previous = são da revisão anterior, aberta só para comparar
act-out-no-type = não têm tipo
act-out-no-attribute = não têm o atributo { $name }
act-out-no-material = não têm, neles mesmos, o material { $name }
act-no-category = No IFC2x3, material não tem categoria.
act-out-class = não podem mudar de classe
act-out-no-address = não têm endereço postal (só terrenos e edifícios têm)
act-out-not-project = o cabeçalho e as coordenadas são do projeto de cada arquivo
act-out-actor = pessoas, organizações e programas só recebem atributos, funções e endereços
act-out-no-part-list = não têm lista para { $class } (só pessoas e organizações têm)
act-out-no-part = { $part } não é um { $class } deles
act-no-place = não há pavimento ou ambiente “{ $wanted }” (veja structure)
act-no-header = não há o campo “{ $name }” para mudar no cabeçalho; há: { $names }
act-places = há { $n } lugares chamados “{ $wanted }”; diga qual: { $ids }
act-different-values = { $n } valores diferentes
act-nothing-changed = Nada mudou.
act-unchanged = {""} Sem mudança em { $what }: já estavam assim, ou o dado vem do tipo (on_type).
act-script-done = O script terminou.
act-script-cut = O script não terminou: { $text }… [cortado].
act-script-failed = O script não terminou: { $text }.
act-script-nothing = {""} Ele não devolveu nada: use return ou print para ver algo.
act-no-test-named = Não há teste “{ $t }”.
act-properties = { $n } propriedades e quantidades.
act-cut-text = { $start }… [cortado: { $n } caracteres ao todo]
act-busy = { $text } Em andamento: { $what }.
act-no-model = Não há modelo “{ $m }” aberto.
act-which-model = Diga qual modelo. Abertos: { $names }.
act-inside-bad = inside: “{ $s }” não é um id como "#123".
act-inside-missing = Não há { $s } na estrutura espacial.
act-structure = { $n } partes da estrutura espacial.
act-values = { $name }: { $n } em { $what }.
act-skip-one = Pular propriedades só vale para um elemento por inteiro.
act-no-results = Nenhum resultado.
act-checks = { $failed } reprovadas, { $warned } com avisos, { $passed } aprovadas e { $not } não verificadas.
act-not-in = Não há “{ $n }” em { $where }.
act-nothing-in = Não há nada em { $where }.
act-not-checked = { $name } não foi verificado: { $why }.
act-no-previous = Não há rodada anterior com que comparar.
act-no-problem = Não há o problema { $n }; são { $total }.
act-problems =
    { $name }: { $total } { $total ->
        [1] problema
       *[other] problemas
    }
act-problems-skipped =
    ; { $skipped } { $skipped ->
        [1] verificação não foi feita
       *[other] verificações não foram feitas
    }
act-clashes = { $n } clashes
act-clashes-stale = ; algo mudou desde a última rodada
act-no-comparison = Nenhuma comparação de revisões aberta.
act-no-change = Não há a mudança { $i }.
act-change-props =
    { $class } { $name }: { $n } { $n ->
        [1] informação mudou
       *[other] informações mudaram
    }.
act-no-change-kind = Não há mudança “{ $k }”. Há: { $names }.
act-changes = { $what } de { $old } para { $new }.
act-issue-views = A issue tem { $n } vistas.
act-issue-view = Vista { $n } de “{ $title }”: { $what }.
act-issue = Issue “{ $title }”.
act-no-rule-group = Não há regra com esse grupo e nome.
act-still-opening = Outros arquivos ainda estão sendo abertos. Tente de novo depois.
act-would-close = Abrir isto fecharia o projeto, que tem mudanças não salvas ({ $names }). Peça à pessoa para salvar ou descartar antes.
act-session-failed = Não foi possível abrir a sessão.
act-ids-opened =
    { $added } IDS { $added ->
        [1] aberto
       *[other] abertos
    }.
act-rules-read = { $added } de { $total } grupos de regras de { $file } entraram; os outros já estavam aqui.
act-issues-read = Issues: { $added } novas, { $updated } atualizadas e { $same } sem mudança.
act-issues-conflict =
    { $n } { $n ->
        [1] campo mudou
       *[other] campos mudaram
    } aqui e no arquivo: a janela pergunta à pessoa o que fica.
act-no-model-open = Não há o modelo { $name }. Abertos: { $names }.
act-same-file = É o mesmo arquivo.
act-comparing = Comparando com { $name }: veja revision_changes.
act-compared-with = { $new } está sendo comparado com o anterior, { $old }: veja revision_changes.
act-compare-ended = Comparação encerrada.
act-comparison-step = Mudar o que conta na comparação
act-comparison-done = Comparação alterada: veja revision_changes.
act-not-ignored = “{ $name }” não está entre as informações ignoradas.
act-tolerance-range = A tolerância vai de 0,1 a 1000 mm.
act-tests-same = Os testes já são os sugeridos.
act-tests-suggested =
    Matriz com { $n } { $n ->
        [1] teste
       *[other] testes
    }. Os resultados vêm com run_checks.
act-clashes-cleared =
    { $n } { $n ->
        [1] clash retirado
       *[other] clashes retirados
    } dos resultados. run_checks procura de novo.
act-session-lost = A sessão usa arquivos que não estão mais no lugar: a janela pergunta à pessoa onde estão. { $names }.
act-session-canceled = A sessão não abriu: a abertura foi cancelada na janela.
act-session-opened = Sessão aberta.
act-reading-canceled = a leitura foi cancelada
act-models-opened =
    { $n } { $n ->
        [1] modelo aberto
       *[other] modelos abertos
    }.
act-files-failed =
    { $n } { $n ->
        [1] arquivo não abriu
       *[other] arquivos não abriram
    }.
act-cut-short = Arquivo incompleto, termina no meio dos dados e podem faltar elementos: { $names }.
act-maybe-revision = { $names } parece outra revisão de um modelo aberto: a janela pergunta à pessoa o que fazer.
act-all-open = Já estava tudo aberto.
act-report-busy = Outro relatório está sendo gerado.
act-report-started = Gerando o relatório.
act-no-issues = Nenhuma issue para gravar.
act-write-failed = Não foi possível gravar: { $e }
act-wrote-issues =
    { $n } { $n ->
        [1] issue
       *[other] issues
    } e { $views } { $views ->
        [1] vista
       *[other] vistas
    }
act-no-elements = Nenhum elemento para gravar.
act-wrote-changes =
    { $n } { $n ->
        [1] mudança
       *[other] mudanças
    }
act-no-group-named = Não há o grupo { $name }.
act-no-rules = Não há regras para gravar.
act-wrote-rules =
    { $n } { $n ->
        [1] grupo
       *[other] grupos
    } de regras
act-written = Gravado { $path }: { $text }.
act-no-next = Não há vista seguinte.
act-no-previous-view = Não há vista anterior.
act-next = Vista seguinte.
act-previous = Vista anterior.
act-element-gone = O elemento não existe.
act-no-clash = Não há clash { $id }.
act-no-change-listed = Não há mudança { $i } na comparação.
act-view-gone = A vista salva não existe.
act-issue-gone = A issue não existe.
act-issue-no-view = A issue não tem essa vista.
act-restored-but = Vista restaurada. { $e }.
act-restored = Vista restaurada.
act-checking = Verificando.
act-clash-running = Uma rodada de clashes está em andamento. Tente de novo depois.
act-undo-pending = A pessoa ainda não decidiu sobre a última alteração.
act-not-yours = A última mudança do projeto não é sua. Quem pode desfazê-la é a pessoa.
act-undo-gone = Essa mudança não vale mais.
act-window-only = Isso só é possível na janela do programa.
act-undone = Desfeito: { $label }.
act-no-3d = A vista 3D não está disponível.
act-no-image = Não foi possível gerar a imagem.
act-shot = Vista 3D, { $w } × { $h } pixels.
act-comparing-still = A comparação ainda está em andamento. Tente de novo depois.
act-busy-reading = leitura de { $name }
act-busy-comparison = comparação de revisões
act-busy-checks = verificação de tudo
act-busy-script = um script
act-unsaved-ifc = edições do IFC
act-unsaved-others = clashes, testes, vistas ou conjuntos
act-unsaved-files = lista de arquivos da sessão
act-hidden =
    { $n } { $n ->
        [1] elemento oculto
       *[other] elementos ocultos
    }
act-shown =
    { $n } { $n ->
        [1] elemento à mostra
       *[other] elementos à mostra
    }
act-isolated =
    { $n } { $n ->
        [1] elemento isolado
       *[other] elementos isolados
    }
act-selected =
    { $n } { $n ->
        [1] elemento selecionado
       *[other] elementos selecionados
    }
act-framed =
    { $n } { $n ->
        [1] elemento enquadrado
       *[other] elementos enquadrados
    }.
act-xray-on = X-Ray ligado.
act-xray-off = X-Ray desligado.
act-test-deleted =
    Teste { $name } excluído, com { $n } { $n ->
        [1] clash
       *[other] clashes
    }.
act-group-deleted =
    Grupo { $name } excluído, com { $n } { $n ->
        [1] regra
       *[other] regras
    }.
act-test-created = Teste { $name } criado.
act-test-changed = Teste { $name } alterado.
act-rule-created = Regra { $name } criada
act-rule-changed = Regra { $name } alterada
act-test-create = Criar teste { $name }
act-test-change = Alterar teste { $name }
act-rule-create = Criar regra { $name }
act-rule-change = Editar regra { $name }
act-rule-result = : vale para { $n } e reprova { $bad }.
act-rule-result-none = : vale para { $n } e reprova nenhum.
act-view-save = Salvar vista { $name }
act-view-update = Atualizar vista { $name }
act-view-rename = Renomear vista { $name }
act-view-saved = Vista { $name } salva.
act-view-changed = Vista { $name } alterada.
act-folder =
    { $files } { $files ->
        [1] arquivo que o programa abre
       *[other] arquivos que o programa abre
    } e { $folders } { $folders ->
        [1] subpasta
       *[other] subpastas
    } em { $path }.
act-removed = removido
act-changed =
    { $n } { $n ->
        [1] elemento alterado
       *[other] elementos alterados
    }.
act-found = { $n } encontrados.
act-saved =
    { $views } { $views ->
        [1] vista
       *[other] vistas
    } e { $sets } { $sets ->
        [1] conjunto de seleção
       *[other] conjuntos de seleção
    }.
act-models =
    { $n } { $n ->
        [1] modelo aberto
       *[other] modelos abertos
    }, { $visible } à mostra.
act-value-count =
    { $n } { $n ->
        [1] valor
       *[other] valores diferentes
    }
act-change-count =
    { $n } { $n ->
        [1] mudança
       *[other] mudanças
    }
act-issue-count =
    { $n } { $n ->
        [1] issue
       *[other] issues
    }.
act-rule-count =
    { $n } { $n ->
        [1] regra
       *[other] regras
    }.
act-side-all = todos
act-busy-alignment = alinhamento
act-busy-integrity = integridade
act-busy-clashes = clashes e duplicados
act-unsaved-issues = issues
act-unsaved-rules = regras
act-test-count =
    { $n } { $n ->
        [1] teste de clash
       *[other] testes de clash
    }.
act-fixes =
    { $total ->
        [1] { $total } tipo de achado
       *[other] { $total } tipos de achado
    } de integridade, { $fixable } com correção.
