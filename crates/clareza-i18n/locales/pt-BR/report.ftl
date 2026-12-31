report-issues-table = As abertas, em tabela
report-issues-all = Todas, com imagem e comentários
report-include = Incluir
report-leave-out = Não incluir
report-totals-only = Só os totais
report-main-problems = Principais problemas
report-all-problems = Todos os problemas
report-show-open = Em aberto
report-show-approved = Em aberto e aceitos
report-show-new = Só os novos
report-coordination = Coordenação
report-full = Completo
report-summary-about = Só os totais de cada verificação, em poucas páginas
report-coordination-about = Os principais problemas de regras, IDS, clashes e duplicados, e as issues
report-full-about = Todas as seções com todos os problemas. Pode ficar bem longo
report-canceled = O relatório foi cancelado na janela.
report-chosen = { $n } escolhidos
report-identity = Identificação
report-project = Projeto
report-project-hint = Nome da obra ou do empreendimento
report-notes = Observações
report-notes-hint = Aparece no começo do relatório
report-no-company = sem nome nem logo
report-change = Alterar…
report-change-tip = Nome, empresa e logo ficam nas Configurações
report-sections = Seções
report-all-disciplines = Todas as disciplinas
report-all-storeys = Todos os pavimentos
report-listed = Problemas listados
report-up-to = Principais: até
report-up-to-tip = Por verificação, nas seções com “Principais problemas”
report-preset-tip = Botão direito para excluir
report-preset-delete = Excluir predefinição
report-preset-save = Salvar predefinição
report-preset-save-tip = Guarda as seções, o tipo de problema e a quantidade para usar em outros projetos
report-from-check =
    Verificação de { $date }, com { $listed } { $listed ->
        [1] problema listado
       *[other] problemas listados
    }
report-check-first = A verificação será feita antes, porque ainda não há uma atual
report-long =
    Relatório longo: perto de { $n } { $n ->
        [1] página
       *[other] páginas
    } em PDF. Filtre ou reduza o nível das seções.
report-open = Abrir no navegador
report-generate = Gerar relatório…
report-reading = Lendo os arquivos…
report-generate-title = Gerar relatório
report-html = Página HTML
report-file-name = { $base } - relatório { $day }.html
report-models-changed = Os modelos mudaram durante a verificação. Tente de novo.
report-read-failed = Não foi possível ler os arquivos.
report-logo-failed = Não foi possível ler o logo { $path }: { $e }
report-stale = A verificação não é mais a atual.
report-write-failed = Não foi possível gravar { $path }: { $e }
report-title = Relatório de verificação
report-made-by = Gerado pelo Clareza { $version } em { $date }.
report-placeless =
    { $count ->
        [1] { $n } problema
       *[other] { $n } problemas
    } sem pavimento identificado, fora das contas.
report-placeless-check =
    { $count ->
        [1] { $n } problema
       *[other] { $n } problemas
    } sem pavimento, fora do filtro
report-checks-warned =
    { $count ->
        [1] { $n } verificação com avisos
       *[other] { $n } verificações com avisos
    }
report-checks-failed =
    { $count ->
        [1] { $n } verificação reprovada
       *[other] { $n } verificações reprovadas
    }
report-new =
    { $count ->
        [1] { $n } problema novo
       *[other] { $n } problemas novos
    }
report-persist =
    { $count ->
        [1] { $n } persiste
       *[other] { $n } persistem
    }
report-resolved =
    { $count ->
        [1] { $n } resolvido
       *[other] { $n } resolvidos
    }
report-accepted =
    { $count ->
        [1] { $n } aceito
       *[other] { $n } aceitos
    }
report-late =
    { $count ->
        [1] { $n } atrasada
       *[other] { $n } atrasadas
    }
report-issue-count =
    { $count ->
        [1] { $n } issue
       *[other] { $n } issues
    }
report-print = Imprimir ou salvar em PDF
report-checked-on = Verificado em
report-compared-with = Comparado com a rodada de
report-first-run = primeira rodada
report-author = Responsável
report-sources = Origem dos dados
report-only-disciplines = Só as disciplinas: { $names }.
report-only-storeys = Só os pavimentos: { $names }.
report-only-new = As listas trazem só os problemas novos; os totais, todos.
report-only-totals = Só os totais, sem a lista de problemas: { $names }.
report-not-here = Fora deste relatório: { $names }.
report-no-problems = Nenhum problema no que foi verificado
report-tile-failed = Reprovadas
report-tile-passed = Aprovadas
report-tile-not-checked = Não verificadas
report-unknown = { $n } de arquivos que agora não estão abertos
report-since = Desde a rodada de { $date }: { $facts }.
report-section = Seção
report-status = Situação
report-checks = Verificações
report-file = Arquivo
report-schema = Esquema
report-check = Verificação
report-reason = Motivo
report-checked = Verificados
report-resolved-col = Resolvidos
report-element = Elemento
report-problem = Problema
report-no-storey = sem pavimento
report-by-storey = Por pavimento: { $list }
report-tag-accepted = aceito
report-tag-warning = aviso
report-showing = Mostrando { $n } de { $total }.
report-adjusted = {""}, com ajuste manual
report-unsaved = com edições não salvas no arquivo
report-no-issues = Nenhuma issue na sessão.
report-none-open = Nenhuma em aberto.
report-showing-open = Mostrando { $n } de { $total } em aberto.
report-fact-assignee = Responsável: { $who }
report-fact-due = Prazo: { $date }
report-issue-view = Vista da issue
report-overdue = { $date } (atrasada)
report-not-checked = O que não foi verificado
report-all-checked = Todas as verificações foram feitas.
report-modified = Modificado em
report-hash-about = O SHA-256 identifica o conteúdo exato de cada arquivo: outro arquivo, ou o mesmo depois de alterado, tem outro código.
report-changed = mudou no disco depois da verificação: o código abaixo é do arquivo novo
report-unreadable = não foi possível ler o arquivo
report-what = O que foi verificado
report-used = Regras e tolerâncias usadas
report-ignores = Ignora: { $what }
report-issues-n =
    { $n } { $n ->
        [1] issue
       *[other] issues
    }
report-problems-n =
    { $n } { $n ->
        [1] problema
       *[other] problemas
    }
report-with-logo = {""} · com logo
report-hint = O resultado de “Verificar tudo” num arquivo HTML, que o navegador imprime ou salva em PDF
