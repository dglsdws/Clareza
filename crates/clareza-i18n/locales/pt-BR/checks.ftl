checks-files = Arquivos
checks-between = Entre modelos
checks-duplicates = Duplicados
checks-warnings = Com avisos
checks-info = Informação
checks-not-checked = Não verificado
checks-files-open = Arquivos da sessão abertos
checks-geometry-read = Geometria lida por inteiro
checks-models = Verificações entre modelos
checks-one-model = só há um modelo aberto
checks-not-done = a verificação não foi feita
checks-where-off = desligadas nas opções de integridade
checks-orphans-off = entidades órfãs não verificadas (desligado nas opções)
checks-ids = Requisitos de informação
checks-no-ids = nenhum arquivo IDS carregado
checks-ids-all = Todas as especificações
checks-ids-schema = não vale para o schema dos modelos abertos
checks-rules = Regras próprias
checks-no-rules = nenhuma regra criada
checks-rule-incomplete = regra incompleta: { $p }
checks-group-off = grupo desligado
checks-duplicate-elements = Elementos duplicados
checks-test-off = teste desligado
checks-no-tests = nenhum teste criado
checks-set-itself = { $set } entre si
checks-revisions = Comparação de revisões
checks-no-revisions = nenhuma comparação aberta
checks-revision-totals =
    { $added ->
        [1] { $added } adicionado
       *[other] { $added } adicionados
    }, { $removed ->
        [1] { $removed } removido
       *[other] { $removed } removidos
    }, { $changed ->
        [1] { $changed } alterado
       *[other] { $changed } alterados
    }
checks-revision-about = Diferenças de posição ou forma acima de { $tolerance } mm, e de informação
checks-wait-files = abertura dos arquivos
checks-wait-integrity = integridade
checks-wait-clashes = clashes e duplicados
checks-wait-revisions = comparação de revisões
checks-wait-results = lista de problemas
checks-report = Relatório…
checks-last = Última rodada: { $date }
checks-stale = Algo mudou depois desta verificação. Verifique de novo.
checks-none-new = Nenhum problema novo.
checks-none = Nenhum problema encontrado no que foi verificado.
checks-compared = { $date } · comparada com { $other }
checks-first = { $date } · primeira rodada
checks-tip-failed = Verificações reprovadas
checks-tip-warning = Verificações com avisos ou elementos sem dado
checks-tip-passed = Verificações aprovadas
checks-tip-not-checked = Não verificadas: o motivo está em cada linha
checks-new =
    { $n ->
        [1] { $n } novo
       *[other] { $n } novos
    }
checks-persists =
    { $n ->
        [1] { $n } persiste
       *[other] { $n } persistem
    }
checks-resolved =
    { $n ->
        [1] { $n } resolvido
       *[other] { $n } resolvidos
    }
checks-in-new = { $n } em verificações novas
checks-in-new-tip = Não estavam na rodada anterior: não há com o que comparar
checks-in-closed = { $n } de arquivos fechados
checks-in-closed-tip = Eram de arquivos que não estão abertos: não contam como resolvidos
checks-show-all = Tudo
checks-show-problems = Problemas
checks-show-new = Novos
checks-open-pane = Abrir o painel { $pane }
checks-new-tip = Novos desde a rodada anterior
checks-resolved-tip = Resolvidos desde a rodada anterior
checks-isolate-tip = Mostrar no 3D só os elementos com problema
checks-isolate-new = Só os novos
checks-isolate-new-tip = Mostrar no 3D só os problemas novos
checks-new-mark = novo
failures-title = Falhas de geometria
failures-note = O que não pôde ser desenhado, ou saiu só aproximado.
failures-select = Selecionar o elemento
failures-far = Modelos muito longe um do outro
failures-far-note = Há { $gap } entre eles: com todos na vista, cada um fica pequeno demais para aparecer. Costuma ser diferença de origem ou de georreferência; o alinhamento se troca no painel Modelos, e em “Ajuste de posição” dá para encaixar um no outro.
failures-see = Ver { $name }
failures-only-spaces = Só há ambientes ou zonas neste modelo
failures-only-spaces-why = Ligue Ambientes, na aba Exibir, para vê-los.
failures-nothing = Nada para mostrar em 3D
failures-all-failed = As formas deste arquivo não puderam ser desenhadas: veja as falhas na barra de baixo.
failures-no-shapes = O arquivo não tem sólidos, superfícies nem linhas: pode ter só dados ou eixos.
checks-geometry-unseen = clashes e folgas não a enxergam
checks-nothing-found = nenhum elemento encontrado
checks-and-others = { $first } e mais { $n }
added-shape = o script precisa devolver os problemas que encontrou: return {"{"} problems = {"{"} ... {"}"} {"}"}. Se não houver nenhum, a lista fica vazia
added-only-reads = uma verificação só consulta. O que muda alguma coisa vai num botão
added-wrong = { $at } precisa ser { $wants }
added-unknown = { $at } não existe. Pode ter { $names }
added-no-text = { $at } está sem text, que diz qual é o problema
added-a-text = um texto
added-a-number = um número inteiro
added-a-table = uma tabela
added-a-list = uma lista
added-an-element = um elemento ou o GlobalId dele
checks-no-data = sem dado para verificar
checks-hint = Integridade, IDS, regras, clashes, duplicados e revisões de uma vez, com o que é novo, persiste ou foi resolvido desde a rodada anterior
checks-empty = Roda todas as verificações desta sessão e junta o resultado aqui.
checks-accepted =
    { $n ->
        [1] { $n } aceito
       *[other] { $n } aceitos
    }
checks-of =
    de { $n ->
        [1] { $n } verificado
       *[other] { $n } verificados
    }
