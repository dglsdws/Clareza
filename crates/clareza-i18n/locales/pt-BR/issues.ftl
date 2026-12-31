issue-name-elements =
    { $name } ({ $n ->
        [1] { $n } elemento
       *[other] { $n } elementos
    })
issue-code-places =
    { $code } ({ $n ->
        [1] { $n } ocorrência
       *[other] { $n } ocorrências
    }) — { $name }
issue-create-many = Criar { $count } issues
issue-need-author = Informe quem está criando
issue-need-title = Dê um título
issue-bad-due = Prazo no formato { $format }
issue-one-for-all = Uma issue para todos
issue-one-each = Uma para cada ({ $n })
issue-title = Título
issue-title-each = De cada resultado: "{ $title }"…
issue-status = Status
issue-priority = Prioridade
issue-due = Prazo
issue-assignee = Responsável
issue-labels = Etiquetas
issue-labels-hint = Separadas por vírgula
issue-description-each = Os dados de cada resultado (elementos, medidas, motivos).
issue-view = Vista
issue-attach-current = Anexar a vista atual (câmera, corte, ocultos e seleção)
issue-attach-elements = Anexar vista e imagem dos elementos
issue-no-3d = Sem elemento 3D para mostrar
issue-created-by = Criada por
issue-you-hint = Seu nome ou e-mail
issue-no-clash = Nenhum clash encontrado.
issue-no-element = Nenhum elemento encontrado.
issue-created = Issue { $title } criada.
issue-created-many = { $n } issues criadas.
issue-create-step = Criar issue { $title }
issue-stage = Etapa
issue-no-due = Sem prazo
issue-person-hint = Nome ou e-mail
issue-new = Nova
issue-import = Importar
issue-import-tip = Trazer issues e respostas de um arquivo BCF
issue-export = Exportar
issue-export-tip = Gravar um arquivo BCF para enviar
issue-shots = Gerando imagens das vistas: faltam { $n }
issue-empty = Nenhuma issue. Crie uma à mão, a partir de um clash, de uma falha de IDS ou de integridade, ou importe um BCF.
issue-none-shown = Nenhuma issue corresponde aos filtros.
issue-show-open = Abertas ({ $open })
issue-show-closed = Concluídas ({ $closed })
issue-show-closed-tip = Resolvidas e fechadas
issue-show-all = Todas
issue-all-types = Todos os tipos
issue-all-people = Todos os responsáveis
issue-search = Buscar nas issues…
issue-back = Voltar à lista
issue-keep = Manter
issue-delete-tip = Excluir esta issue
issue-server-id = Nº { $id } no servidor
issue-view-n = Vista { $n }
issue-go-view = Ir para a vista
issue-select-tip = Selecionar os elementos no modelo inteiro e enquadrá-los
issue-attach = Anexar vista
issue-attach-tip = Acrescentar a vista atual a esta issue
issue-late = Atrasada
issue-created-info = Criada por { $who } em { $date }
issue-changed-info = Alterada por { $who } em { $date }
issue-attachments = Anexos
issue-document = documento
issue-save-document = Salvar…
issue-comments = Comentários ({ $n })
issue-comment-hint = Escrever um comentário…
issue-comment-view = Com a vista atual
issue-comment = Comentar
issue-comment-need = Escreva o comentário e informe seu nome
issue-you = Você:
issue-step-field = { $field } da issue { $title }
issue-step-delete = Excluir issue { $title }
issue-step-comment = Comentar na issue
issue-step-view = Acrescentar vista à issue
issue-missing-elements =
    Issue: { $n ->
        [1] { $n } elemento da issue não existe
       *[other] { $n } elementos da issue não existem
    } nos modelos abertos
issue-reframed = Issue: a câmera gravada está longe do modelo (outras coordenadas); os elementos foram enquadrados
issue-missing =
    Issue: { $missing ->
        [1] { $missing } elemento não existe
       *[other] { $missing } elementos não existem
    } nos modelos abertos
issue-import-bcf = Importar BCF
issue-step-import = Importar { $files }{ $mark }
issue-import-title = Importação de BCF
issue-import-counts =
    { $added ->
        [1] { $added } nova
       *[other] { $added } novas
    }, { $updated ->
        [1] { $updated } atualizada
       *[other] { $updated } atualizadas
    }, { $same } sem mudança. { $comments ->
        [1] { $comments } comentário novo
       *[other] { $comments } comentários novos
    }.
issue-conflicts = Mudou aqui e no arquivo: confira o que fica
issue-from-here = Daqui: { $value }
issue-from-file = Do arquivo: { $value }
issue-step-flip = Trocar escolha do BCF na issue
issue-warnings = Avisos
issue-export-bcf = Exportar BCF
issue-export-about = Todas as issues vão num arquivo só, com vistas, imagens e comentários.
issue-export-all = Todas ({ $total })
issue-export-filtered = Só as que passam nos filtros do painel ({ $filtered })
issue-version = Versão
issue-version-21 = BCF 2.1 (Recomendado)
issue-more-warnings =
    … e mais { $n ->
        [1] { $n } aviso
       *[other] { $n } avisos
    }
issue-export-n = Exportar { $n }…
issue-exported =
    { $n ->
        [1] { $n } issue
       *[other] { $n } issues
    } e { $views ->
        [1] { $views } vista
       *[other] { $views } vistas
    } em { $file }
issue-from-ids = Origem: IDS { $file } · { $specification }
issue-from-rule = Origem: regra { $group } · { $rule }
issue-from-integrity = Origem: integridade · { $code }
issue-from = Origem:
issue-from-gone = clash que não está mais na lista
issue-see-clash = Ver na aba Clashes
issue-go-view-3d = Ir para esta vista no 3D
issue-unassigned = Sem responsável
bcf-old = BCF 1.0 não é aceito: exporte de novo em BCF 2.1 ou 3.0
bcf-too-big = Parte do conteúdo ficou de fora: é grande demais para um BCF
bcf-empty = o arquivo não tem issues BCF (nenhum markup.bcf)
bcf-no-markup = não foi possível ler o markup.bcf
bcf-no-topic = markup.bcf sem Topic
bcf-no-guid = issue sem GUID
bcf-no-document = "{ $title }": o documento { $file } não está no arquivo
bcf-not-in-file = não está no arquivo
bcf-bad-view = "{ $title }": vista { $file }: { $e }
bcf-no-image = "{ $title }": a imagem { $image } não está no arquivo
bcf-bad-guid = "{ $title }": GUID inválido
bcf-no-author = não informado
bcf-attachment = anexo
bcf-untitled = Sem título
bcf-no-camera = "{ $title }": a vista não tem câmera e o BCF 3.0 exige uma; foi só a imagem
bcf-err-zip = não é um arquivo BCF (zip) válido: { $e }
bcf-many-elements = "{ $title }": a vista cita { $n } elementos; acima de { $max }, outros programas podem demorar para abri-la
issue-status-open = Aberta
issue-status-progress = Em andamento
issue-status-resolved = Resolvida
issue-status-closed = Fechada
issue-status-none = Sem status
issue-status-active = Ativa
issue-status-reopened = Reaberta
issue-priority-low = Baixa
issue-priority-normal = Normal
issue-priority-high = Alta
issue-priority-critical = Crítica
issue-type-missing = Falta de informação
issue-type-question = Dúvida
issue-type-pending = Pendência
issue-due-today = Hoje
issue-due-in = Em { $n } dias
issue-n-duplicates = { $n } duplicados
issue-n-clashes = { $n } clashes
issue-text-storey = Pavimento: { $storey }
issue-too-many = No máximo { $max } por vez: filtre antes
issue-more-results =
    … e mais { $n ->
        [1] { $n } resultado
       *[other] { $n } resultados
    }
