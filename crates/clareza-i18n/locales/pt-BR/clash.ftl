clash-all = Todos
clash-duplicate = Duplicado
clash-clash = Clash
clash-clear-all-step = Limpar todos os clashes
clash-active-a = Clash ativo — Elemento A
clash-active-duplicate = Duplicado ativo — A e B
clash-active-b = Clash ativo — Elemento B
clash-status-new = Novo
clash-status-active = Ativo
clash-status-approved = Aprovado
clash-status-resolved = Resolvido
clash-of-element =
    Clashes: { $n } ({ $open ->
        [1] { $open } aberto
       *[other] { $open } abertos
    })
clash-focus-tip = Focar clash em X-Ray
clash-hidden = + { $hidden_by_filter } em outros testes (fora do filtro da aba Clashes)
clash-no-model = Abra um ou mais modelos IFC para configurar a matriz e detectar clashes.
clash-run = Executar
clash-run-n = Rodada { $n }
clash-run-tip = Executar todos os testes habilitados da matriz e atualizar status
clash-run-none-tip = Adicione ou habilite ao menos um teste na matriz para executar
clash-detecting-short = Detectando…
clash-matrix = Matriz ({ $n })
clash-matrix-tip = Mostrar ou ocultar a matriz de testes e exclusões
clash-colors-back = Voltar às cores originais
clash-colors-tip = Colorir 3D por status de clash
clash-clear-all = Limpar todos os clashes e reiniciar rodadas (mantém a matriz)
clash-focus-clear = Limpar foco e mostrar tudo
clash-outdated = Cena alterada — execute uma nova rodada para atualizar os status.
clash-detecting = Detectando clashes…
clash-start = Configure a matriz acima e clique em Executar para rodar a 1ª verificação.
clash-round = Rodada { $n } · { $ms } ms
clash-isolate-open = Isolar abertos
clash-isolate-open-tip = Isolar todos os elementos com clashes Novos ou Ativos
clash-filter-enabled = Habilitados na matriz ({ $enabled_cnt })
clash-filter-tests = Todos os testes ({ $total_cnt })
clash-filter-all = Todos os resultados ({ $total_cnt })
clash-filter-test = Teste:
clash-group = Agrupar:
clash-group-element = Elemento
clash-group-near = Proximidade
clash-group-none = Sem grupo
clash-radius-tip = Raio de agrupamento por proximidade
clash-search = Filtrar por nome, classe, pavimento ou nota…
clash-search-clear = Limpar filtro
clash-no-duplicates = Nenhum elemento duplicado encontrado.
clash-none-shown = Nenhum clash corresponde aos filtros atuais.
clash-mark-tip = Marcar para criar issue
clash-row-tip = Clique para focar o clash no 3D (com X-Ray)
clash-open-issue = Abrir a issue deste clash
clash-note = Nota: { $note }
clash-more-in-group =
    … e mais { $n ->
        [1] { $n } clash
       *[other] { $n } clashes
    } neste grupo (use o filtro acima).
clash-mark-all-tip = Marcar ou desmarcar todos os que passam nos filtros
clash-create-issue-tip = Uma issue para todos os marcados ou uma para cada
clash-create-issue-none = Marque um ou mais clashes na lista
clash-remove = Remover este clash da lista
clash-center = Centralizar novamente
clash-approve = Aprovar
clash-approve-tip = Marcar como aprovado/aceito (mantido nas próximas rodadas)
clash-reopen = Reabrir
clash-reopen-tip = Voltar o status para Ativo
clash-resolve = Resolver
clash-resolve-tip = Marcar manualmente como resolvido
clash-see-issue = Ver issue
clash-issue-tip = Registrar com vista, responsável e prazo
clash-select-a = Selecionar A
clash-select-b = Selecionar B
clash-select-tip =
    Ver só este elemento nas Propriedades
    { $guid }
    { $model }
clash-note-hint = Nota / justificativa de coordenação…
clash-step-status = Status do { $name }: { $status }
clash-step-note = Nota do { $name }
clash-step-delete = Excluir { $name } #{ $id }
clash-test-matrix = Matriz de testes
clash-test-new = Novo
clash-suggest = Sugerir
clash-suggest-tip = Regerar matriz automática pelas disciplinas abertas
clash-suggest-step = Sugerir matriz de testes
clash-matrix-empty = Matriz vazia — clique em Novo para criar um teste ou em Sugerir.
clash-test-remove = Remover teste da matriz (e descartar seus clashes)
clash-test-clear = Limpar apenas os clashes deste teste
clash-tol-vertical-mm = Tolerância vertical (mm): altura da sobreposição
clash-tol-horizontal-mm = Tolerância horizontal (mm): menor largura da sobreposição em planta
clash-clearance-mm = Folga mínima (mm)
clash-deviation-mm = Maior desvio (mm) entre as superfícies dos dois elementos
clash-test-tip = Clique para filtrar apenas os clashes deste teste
clash-step-test-edit = Alterar teste { $name }
clash-step-test-clear = Limpar clashes do teste
clash-step-test-delete = Excluir teste { $name }
clash-choose = (escolher)
clash-hard = Hard
clash-soft = Soft (folga)
clash-duplicates = Duplicados
clash-duplicates-tip = Mesma forma no mesmo lugar, até o desvio informado
clash-tol-horizontal = Tolerância horizontal: menor largura da sobreposição em planta
clash-tol-vertical = Tolerância vertical: altura da sobreposição
clash-skip-discipline = Ignorar mesma disciplina
clash-skip-model = Mesmo modelo
clash-skip-system = Mesmo sistema
clash-skip-host = Mesmo hospedeiro
clash-test-name = Nome do teste (opcional)
clash-test-add = Adicionar teste
clash-step-test-new = Criar teste { $name }
clash-set-systems = Sist: { $names }
clash-excl-model = pares do mesmo arquivo
clash-excl-discipline = pares da mesma disciplina
clash-excl-system = pares do mesmo sistema
clash-excl-host = elemento e o que o hospeda
clash-excl-parts = conjunto e as próprias partes
clash-identical = idêntico
clash-test-between = Entre modelos
clash-test-internal = Modelo interno
clash-test-duplicates = Elementos duplicados
clash-group-all = Todos ({ $n })
clash-zone =
    Zona #{ $k } ({ $n ->
        [1] { $n } clash
       *[other] { $n } clashes
    })
clash-zone-storey =
    Zona #{ $k } — { $storey } ({ $n ->
        [1] { $n } clash
       *[other] { $n } clashes
    })
clash-kind-hard = Hard (tol. { $tol })
clash-kind-hard-hv = Hard (tol. H { $h } / V { $v })
clash-kind-soft = Soft (folga { $tol })
clash-kind-duplicate = Duplicados (tol. { $tol })
clash-overlap = sobrep. { $size }
clash-penetration = pen { $v }
clash-distance = dist { $v }
clash-deviation = desvio { $v }

## Remover duplicados

dup-none = não há duplicados com sugestão de qual fica
dup-none-stays = todas as cópias sairiam, e não ficaria nenhuma
dup-which = { $name } está em dois arquivos: diga de qual deles a cópia sai
dup-not-a-copy = { $name } não é duplicado de outro elemento
dup-goes = { $gone } sai e { $keep } fica
dup-passes-place = o lugar em { $names } passa para o que fica
dup-passes-part = as partes passam para o que fica: { $names }
dup-passes-opening = os furos passam para o que fica: { $names }
dup-passes-filling = o que fica passa a ocupar o furo { $names }
dup-passes-connection = as conexões passam para o que fica: { $names }
dup-passes-group = o que fica passa a estar em { $names }
dup-along = { $name } ficaria vazio e sai junto
dup-lost = { $name }: { $old }
dup-lost-other = { $name }: { $old } (o que fica tem { $new })
dup-comes-back = As cópias voltam na próxima exportação se o autor não as remover do modelo original.
dup-removed =
    { $n ->
        [one] { $n } duplicado removido
       *[other] { $n } duplicados removidos
    }
dup-button = Remover duplicados…
dup-button-tip = Mostra qual sai, qual fica e o que se perde, antes de remover
dup-button-none = Marque duplicados do mesmo arquivo. Entre arquivos, abra um de cada vez
dup-one-button = Remover um dos dois…
dup-title = Remover duplicados
dup-about = De cada par, sai o que tem menos dados e vínculos. Você pode trocar.
dup-about-between = Os dois estão em arquivos diferentes, onde a cópia costuma ser proposital. Diga qual sai.
dup-left-out =
    { $n ->
        [one] { $n } dos marcados não está aqui: não é duplicado, foi aprovado ou está entre dois arquivos.
       *[other] { $n } dos marcados não estão aqui: não são duplicados, foram aprovados ou estão entre dois arquivos.
    }
dup-from-file = Sai de { $file }: { $name }
dup-swap = Trocar: sai o outro
dup-goes-short = Sai:
dup-stays-short = Fica:
dup-cannot = Não pode sair: { $why }
dup-only-there = Informações que saem com ele: { $n }
dup-with-issue = Criar uma issue para o autor
dup-go = Remover ({ $n })
dup-step = Remover duplicado { $name }
dup-part-of = parte de { $name }
dup-issue-one = Remover duplicado: { $name }
dup-issue-many = Remover { $n } duplicados
dup-issue-item =
    Remover: { $gone }
    Manter: { $keep }
