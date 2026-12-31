session-section-count =
    { $count ->
        [1] { $count } corte
       *[other] { $count } cortes
    }
close-count =
    { $count ->
        [1] Fechar { $count } modelo
       *[other] Fechar { $count } modelos
    }
session-already-open =
    { $n ->
        [1] { $file } já está aberto.
       *[other] { $n } arquivos já estão abertos.
    } Para ler de novo do disco, use “Recarregar do disco” no painel Modelos.
session-empty-folder = { $file }: a pasta não tem arquivos .ifc, .ifczip ou .ids
session-problem-not-opened = { $path }: não aberto
session-not-opened = não aberto
session-problem-ids = { $path }: IDS não encontrado
session-ids-not-found = IDS não encontrado
session-opened-without = Sessão aberta sem: { $problems }
session-missing = Modelos não encontrados
session-missing-note = A sessão { $session_name } usa arquivos que não estão mais no lugar gravado.
session-ignore = Ignorar
session-ignore-tip = Abre o resto sem ele. O arquivo continua na sessão, que pergunta de novo na próxima vez.
session-drop = Remover
session-drop-tip = Tira o arquivo da sessão quando você salvar. O arquivo em si não é apagado.
session-locate = Localizar…
session-cancel-open = Cancelar abertura
session-search = Procurando os arquivos da sessão…
session-search-note = Um computador que não responde pode levar quase um minuto.
session-servers = Arquivos em outro computador
session-servers-note = A sessão { $session_name } procura arquivos em outro computador da rede. Ao acessá-lo, o Windows identifica você para ele. Continue só se conhecer esse computador.
session-servers-remember = Não perguntar mais para este computador
session-servers-allow = Acessar
session-servers-skip = Abrir sem eles
session-locate-title = Localizar { $name }
session-file = Sessão do Clareza
session-file-name = sessao
session-current-view = Vista atual
session-saved-with-edits = Sessão salva, mas há edições ainda não gravadas nos arquivos IFC, e elas não fazem parte da sessão. Use "Salvar IFC" para mantê-las.
session-save-failed = Não foi possível salvar a sessão: { $e }
session-view-name = Vista { $number }
session-save-view = Salvar vista { $name }
session-update-view = Atualizar vista { $name }
session-view-missing =
    Vista "{ $view }": { $count ->
        [1] { $count } elemento não existe
       *[other] { $count } elementos não existem
    } nos modelos abertos
session-views-need-model = Abra um modelo para salvar vistas.
session-keep-view-tip = Guardar a vista atual
session-view-name-hint = Nome da vista…
session-views-note = Guarda câmera, corte, ocultos/isolados e seleção.
session-no-views = Nenhuma vista salva.
session-go-to-view = Voltar a esta vista
session-update-tip = Atualizar com a vista atual
session-rename-view = Renomear vista { $name }
session-delete-view = Excluir vista { $name }
session-perspective = Perspectiva
session-section-box = Section Box
session-isolated-count =
    { $count ->
        [1] { $count } isolado
       *[other] { $count } isolados
    }
session-hidden-count =
    { $count ->
        [1] { $count } oculto
       *[other] { $count } ocultos
    }
discard-close-models = Fechar os modelos
discard-close-model = Fechar o modelo
discard-reload = Recarregar o modelo do disco
discard-clean = Abrir o arquivo limpo no lugar do modelo
discard-revision = Colocar a revisão nova no lugar da anterior
discard-close-all = Fechar todos os modelos
discard-open = Abrir outros arquivos
discard-exit = Sair do Clareza
discard-title = Alterações não salvas
discard-what = { $what } descarta o que mudou em:
discard-issues = •  Issues do projeto
discard-rules = •  Regras do projeto
discard-others = •  Clashes, vistas ou conjuntos
discard-files = •  Lista de arquivos da sessão
discard-save-ifc = Salvar grava as edições no próprio arquivo IFC.
discard-save-session = Salvar grava a sessão, que guarda tudo o que não é do IFC.
discard-save-both = Salvar grava as edições no próprio arquivo IFC e o resto na sessão.
discard-discard = Descartar alterações
discard-wait = Aguarde a leitura dos modelos para salvar a sessão
close-title = Fechar modelos
close-all = Todos os modelos
close-unsaved =
    { $path }
    Tem alterações não salvas
close-note = Os arquivos continuam no computador.
file-not-found = arquivo não encontrado
file-elsewhere = está em outro computador ({ $server }), que não foi acessado; para permitir: --allow-server { $server }
session-only-one = só uma sessão pode ficar aberta por vez
session-none-to-save = não há sessão para gravar
session-invalid = sessão inválida: { $e }
session-not-ours = não é um arquivo de sessão do Clareza
session-newer = sessão da versão { $v } (esta versão lê até a { $max })
disk-changed = { $name } foi salvo por outra janela ou programa depois de aberto aqui. Nada foi gravado, para não perder o que está nele. Abra de novo ou salve com outro nome.
disk-title = O arquivo mudou no disco
disk-about = Outra janela ou programa salvou isto depois que você abriu aqui:
disk-hint = Salvar por cima descarta o que foi salvo lá. Com outro nome, você fica com os dois.
disk-over = Salvar por cima
disk-elsewhere = Salvar com outro nome…
