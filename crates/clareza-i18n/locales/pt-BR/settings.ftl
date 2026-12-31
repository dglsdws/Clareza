### Janela Configurações.

settings = Configurações
settings-reset = Restaurar padrões
settings-reset-tip = Só as opções desta página

## Identificação

settings-identity = Identificação
settings-identity-note = O nome assina as issues e os comentários. Empresa e logo são para o cabeçalho dos relatórios.
settings-your-name = Seu nome
settings-your-name-hint = Seu nome ou e-mail
settings-company = Empresa
settings-company-hint = Empresa, órgão ou escritório
settings-logo = Logo
settings-logo-pick = Escolher imagem…
settings-logo-formats = PNG ou JPEG
settings-logo-title = Logo da empresa
settings-logo-filter = Imagem
settings-logo-unreadable = Não foi possível ler a imagem

## Verificações

settings-checks = Verificações
settings-checks-note = Valores iniciais dos testes novos. Os testes que já estão na sessão não mudam.
settings-hard = Clash: em planta
settings-hard-tip = Menor largura da sobreposição para contar como clash
settings-hard-vertical = Clash: na altura
settings-hard-vertical-tip = Altura da sobreposição para contar como clash
settings-soft = Folga mínima (soft)
settings-soft-tip = Distância menor que esta acusa clash
settings-duplicates = Duplicados
settings-duplicates-tip = Maior afastamento entre duas formas iguais
settings-compare = Comparação de revisões
settings-compare-tip = Diferença de posição ou forma que não conta como mudança
settings-ids-folder = Pasta de IDS
settings-ids-folder-pick = Escolher pasta…
settings-ids-folder-tip = Onde a janela de abrir regras IDS começa
settings-ids-folder-title = Pasta de regras IDS
settings-servers = Computadores da rede
settings-servers-note = Onde uma sessão pode procurar arquivos sem perguntar.

## Aparência

settings-view = Aparência
settings-view-note = Interface e vista 3D.
settings-colors = Cores da interface
settings-colors-base = Fundo
settings-colors-base-tip = Fundo dos painéis. O texto se ajusta para continuar legível
settings-colors-accent = Destaque
settings-colors-accent-tip = Botões ativos, seleção e realces
settings-scale = Tamanho da interface
settings-scale-tip = Também com Ctrl + e Ctrl −; Ctrl 0 volta a 100%
settings-background = Fundo da vista 3D
settings-background-other = Outra cor
settings-ghost = Opacidade no X-Ray
settings-graphics = Vídeo
settings-gpu = Usar GPU (Recomendado)
settings-gpu-tip = Ligada: usa a placa de vídeo mais forte, e o 3D fica mais fluido. Desligada: usa a integrada, se houver, e gasta menos bateria
settings-gpu-restart = Vale na próxima vez que o Clareza abrir.
settings-gpu-in-use = Em uso: { $name }
settings-gpu-only = A única deste computador: { $name }
settings-menu = Mostrar no menu de aplicativos

# Temas de cores.
theme-dark = Escuro
theme-graphite = Grafite
theme-night-blue = Azul-noite
theme-light = Claro
theme-sand = Areia
theme-high-contrast = Alto contraste

# Fundos da vista 3D.
background-blue-gray = Azul-acinzentado
background-white = Branco
background-gray = Cinza
background-dark = Escuro

## Navegação

settings-navigation = Navegação
settings-navigation-note = Mouse na vista 3D, Voar e Andar.
settings-orbit-speed = Velocidade ao girar
settings-zoom-speed = Velocidade do zoom
settings-wheel = Scroll do mouse
settings-wheel-invert = Inverter o sentido do zoom
settings-eye-height = Altura dos olhos
settings-eye-height-tip = Em Andar
settings-field-of-view = Campo de visão
settings-field-of-view-tip = Em Voar e Andar
settings-mouse-orbit = Girar
settings-mouse-orbit-how = Botão direito, ou Shift + botão do meio
settings-mouse-pan = Mover
settings-mouse-pan-how = Botão do meio, ou Shift + botão direito
settings-mouse-zoom = Aproximar
settings-mouse-zoom-how = Scroll do mouse, na direção do cursor
settings-mouse-fit = Enquadrar tudo
settings-mouse-fit-how = Dois cliques no botão do meio
settings-mouse-area = Selecionar por área
settings-mouse-area-how = Arrastar com o botão esquerdo

## Idioma

settings-language = Idioma
settings-language-note = Textos da interface e escrita dos números e das datas. Os modelos não mudam.
settings-language-label = Idioma
settings-language-auto = Automático (sistema)
settings-decimals = Decimais
settings-decimals-auto = Automático (pelo idioma)
settings-decimals-comma = Vírgula: { $example }
settings-decimals-point = Ponto: { $example }
settings-decimals-tip = Vale também nos relatórios e no CSV. Ao digitar, os dois são aceitos
settings-dates = Datas
settings-dates-tip = Vale nas telas e nos relatórios. O prazo de uma issue é digitado neste formato
settings-translate = Para quem traduz
settings-translate-note = Usa os arquivos .ftl de uma pasta, para ver uma tradução antes de ela fazer parte do Clareza. O nome da pasta deve ser o código do idioma, como "es" ou "fr".
settings-translate-pick = Escolher pasta…
settings-translate-title = Pasta com a tradução
settings-translate-reload = Recarregar
settings-translate-failed = Não foi possível ler a pasta, ou ela não tem arquivos .ftl
settings-translate-problems =
    { $count ->
        [one] 1 problema nos arquivos:
       *[other] { $count } problemas nos arquivos:
    }

## Unidades

settings-units = Unidades
settings-units-note = Como as medidas aparecem e são digitadas. Os modelos e os resultados das verificações não mudam.
settings-units-model = Do modelo
settings-units-model-tip = Cada valor na unidade do seu arquivo
settings-units-imperial = Imperial
settings-units-preset-tip = Preenche a lista abaixo. Depois dá para trocar cada unidade
settings-units-property = Para uma propriedade só, como a inclinação de um telhado, clique com o botão direito no valor e escolha Unidade. Essa escolha fica salva na sessão.

## Atualizações

settings-updates = Atualizações
settings-updates-note = O Clareza avisa quando há uma versão nova. Ele não se atualiza sozinho.
settings-updates-when = Procurar versão nova
settings-updates-open = Sempre que o Clareza abrir
settings-updates-daily = Uma vez por dia, ao abrir
settings-updates-never = Nunca
settings-updates-installed = Versão instalada
settings-updates-now = Verificar agora
settings-updates-how = O Clareza só lê no site dele o número da última versão. Nada sobre você ou seus modelos é enviado. Para atualizar, instale a versão nova por cima desta: suas configurações, scripts e extensões continuam.
update-available = O Clareza { $version } está disponível
update-installed = Você tem a versão { $version }.
update-download = Abrir página de download
update-later = Agora não
update-current = Esta é a versão mais nova.
update-failed = Não foi possível verificar agora.

## MCP

settings-mcp-note = Converse com o seu programa de IA sobre os modelos abertos aqui.
settings-mcp-enabled = Ativar servidor MCP
settings-mcp-about = Servidor local (stdio). Livre: consultar os modelos e os resultados e mudar a vista. Scripts seguem as mesmas permissões. Com autorização: mudar o projeto (verificações, issues, clashes, regras e vistas salvas), usar arquivos (pasta por pasta), alterar os modelos (revisão de cada alteração) e salvar os IFC.
settings-mcp-retry = Tentar de novo
settings-mcp-connect = Como conectar
settings-mcp-paste = Cole isto na configuração de MCP do seu programa de IA e abra-o de novo.
settings-mcp-less = Sem confirmação
settings-mcp-less-note = Vale para qualquer programa de IA conectado, também depois de fechar o Clareza. Só você muda isto aqui.
settings-mcp-project = Mudar o projeto
settings-mcp-project-note = Não pergunta na primeira vez. O que ela mudar volta com Ctrl+Z, menos fechar ou recarregar arquivos.
settings-mcp-files = Usar arquivos de qualquer pasta
settings-mcp-files-note = Lista, abre e grava arquivos novos sem perguntar da pasta. Os que já existem não são trocados, a não ser a sessão aberta. Outro computador da rede ainda pergunta.
settings-mcp-model = Alterar os modelos
settings-mcp-model-note = Aplica direto, sem revisão. Fica na memória e volta com Ctrl+Z.
settings-mcp-save = Salvar os IFC
settings-mcp-save-note = Grava direto no destino abaixo. Só pergunta se ali já houver outro arquivo.
settings-mcp-save-copy = Numa cópia com o mesmo nome, nesta pasta ao lado do arquivo:
settings-mcp-save-own = No próprio arquivo
settings-mcp-save-risk = O que estava no arquivo é substituído: depois de fechar o programa, não há como voltar.
settings-mcp-allowed-project = Podem mudar o projeto, até o programa fechar
settings-mcp-allowed-folders = Podem usar estas pastas, até o programa fechar
settings-mcp-subfolders = E as subpastas
settings-mcp-log = Pedidos da IA
settings-mcp-log-empty = Nenhum desde que o programa abriu.
settings-mcp-view-script = Ver script
settings-mcp-failed = Não foi possível ligar: { $error }
settings-mcp-missing = Falta o programa clareza ao lado deste
settings-mcp-move = O Clareza foi aberto de um lugar temporário. Mova-o para a pasta Aplicativos e abra-o de lá para conectar uma IA.
# Nome de pasta: sem \ / : * ? " < > |
settings-mcp-copies = Editados
