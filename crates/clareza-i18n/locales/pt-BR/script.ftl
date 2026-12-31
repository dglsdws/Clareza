script-no-program = falta o programa clareza ao lado deste, onde os scripts rodam
script-only-reads = um painel ou uma seção só consulta enquanto a pessoa não aperta um botão dele. Faça isto quando clareza.args.action disser qual foi
script-crashed = o script caiu
script-bad-screen = na tela que o script devolveu, { $e }
script-window-gone = a janela não está mais atendendo este script
script-running = Rodando…
script-result-here = O resultado aparece aqui.
script-open = Abrir script
script-open-failed = Não foi possível abrir o script: { $e }
script-save = Salvar script
script-save-failed = Não foi possível salvar o script: { $e }
script-export = Exportar resultado
script-export-name = resultado.{ $ext }
script-export-failed = Não foi possível exportar o resultado: { $e }
script-stop = Parar
script-run = Rodar
script-run-tip = Ctrl+Enter. O que ele mudar no projeto volta com um só Ctrl+Z. O que mudar nos modelos, você confere antes de aplicar.
script-examples = Exemplos
script-example-tip = Substitui o que está escrito
script-save-dialog = Salvar…
ext-save-as = Salvar como extensão…
ext-save-as-tip = Um botão na aba Extensões ou no menu do botão direito
script-functions = Funções
script-functions-tip = O que um script pode chamar
script-ai-since = Um script da IA roda há { $secs } s
script-ext-since = Uma extensão roda há { $secs } s
script-since = Rodando há { $secs } s
script-hint = Escreva ou cole um script em Lua, ou comece por um dos exemplos.
script-unfinished = Não terminou
script-finished = Terminou
script-took = em { $time } ms
script-took-long = em { $time }
script-copy-tip = Tudo o que está abaixo, em texto
script-omitted =
    Mais { $n } { $n ->
        [1] linha
       *[other] linhas
    } de print { $n ->
        [1] ficou
       *[other] ficaram
    } de fora: { $n ->
        [1] passou
       *[other] passaram
    } do limite.
script-read = Ler
script-view = Mudar a vista
script-project = Mudar o projeto
script-models = Mudar os modelos
script-n-changes = { $all } mudanças de um script
script-models-failed = as mudanças nos modelos não puderam ser feitas: { $e }
script-model-closed = um modelo que o script alterou foi fechado ou recarregado
script-all-closed = os modelos foram fechados enquanto o script rodava
script-one-change = 1 mudança no projeto. Volta com Ctrl+Z.
script-split-changes = { $n } mudanças no projeto. Voltam com Ctrl+Z.
script-many-changes = { $n } mudanças no projeto. Voltam juntas, com um Ctrl+Z.
script-nothing-new = Nos modelos nada mudou: os dados já estavam assim.
script-models-untouched = Nada foi alterado nos modelos.
script-undone = O que ele já tinha mudado foi desfeito.
script-partly-kept = Você mudou o projeto enquanto ele rodava: parte do que ele fez continua, e volta com Ctrl+Z.
script-data-big = os dados são grandes demais
script-table-deep = a tabela tem níveis demais, ou contém a si mesma
script-type-out = um valor do tipo { $kind } não pode sair do script
script-number-out = um número infinito ou inválido não pode sair do script
script-key-out = uma tabela com chave do tipo { $kind } não pode sair do script
script-bad-date = “{ $text }” não é uma data: use 2026-12-31 ou 31/12/2026
script-too-long = o script passou do limite de { $n } s e foi interrompido
script-too-slow = o script levou mais de { $n } s, contando o que pediu ao Clareza, e foi interrompido
script-too-many = o script chegou ao limite de mudanças em uma vez ({ $max }, ou menos quando são muito grandes)
script-message-cut = mensagem cortada ou grande demais
script-no-function = a função { $name } não existe
script-process-died = o script derrubou o processo em que rodava e foi encerrado
script-stopped-by-user = parado pelo usuário
script-answer-of = resposta de { $name }: { $e }
script-start-failed = não foi possível iniciar o script: { $e }
script-memory = o script passou do limite de { $n } MB de memória
script-program-closed = o programa foi fechado
script-mark = {""} (script)
script-example-count = Elementos por pavimento e classe
script-example-doors = Portas sem resistência ao fogo
script-example-names = Ambientes com nome repetido
script-example-issues = Issue para cada ambiente sem nome (muda o projeto)
script-example-number = Numerar as portas por pavimento (muda os modelos)
script-example-window = Perguntar antes, numa janela
script-example-panel = Resumo com números e botões, para um painel
script-example-chart = Janela com um gráfico, que fica aberta
script-example-axes = Eixos de vigas e pilares, desenhados no 3D
script-example-sheet = Portas para uma planilha e de volta (muda os modelos)
script-fn-print = print(...)
script-fn-print-about = Mostra um texto ou valor no resultado.
script-fn-dates = clareza.today() e clareza.now()
script-fn-dates-about = Data de hoje; data e hora.
script-fn-days = clareza.days(de, até)
script-fn-days-about = Dias entre duas datas: 2026-12-31 ou 31/12/2026.
script-fn-return = return valor
script-fn-return-about = Mostra o valor no resultado. Uma lista vira tabela; para escolher as colunas, use return {"{"} columns = {"{"}...{"}"}, rows = {"{"}...{"}"} {"}"}.
script-fn-content = return {"{"} content = {"{"}...{"}"} {"}"}
script-fn-content-about = Mostra uma tela feita de blocos, em ordem: um texto, ou {"{"} title = {"}"}, {"{"} text = , tone = {"}"}, {"{"} fields = {"{"} {"{"}nome, valor{"}"}, ... {"}"} {"}"}, {"{"} table = {"}"}, {"{"} number = , label = {"}"}, {"{"} progress = 0.5, label = {"}"}, {"{"} button = , action = , value = , confirm = {"}"}, {"{"} input = , label = , value = , options = {"{"}...{"}"}, lines = , action = {"}"}, {"{"} row = {"{"}...{"}"} {"}"}, {"{"} group = , content = {"{"}...{"}"} {"}"} e {"{"} line = true {"}"}. tone: ok, warn, error, dim ou accent.
script-fn-check = return {"{"} problems = {"{"}...{"}"} {"}"}
script-fn-check-about = O que a verificação de uma extensão encontrou, para Verificar tudo e o relatório. Cada problema tem text = e, se for sobre elementos, element = ou elements = (como as funções dão, ou o GlobalId). Opcionais: warning = true, para não reprovar; id =, o que o identifica na rodada seguinte; model =, o arquivo. Ao lado de problems: checked =, quantos ela olhou, e note =. Se não deu para verificar: return {"{"} not_checked = "motivo" {"}"}.
script-fn-args = clareza.args
script-fn-args-about = Quando a pessoa aperta um botão da tela, o script roda de novo com clareza.args.action (qual botão), clareza.args.value e clareza.args.values (os campos). Numa seção das propriedades, clareza.args.element é o elemento (guid, model, class, name).
script-fn-window = clareza.window{"{"} title = , content = {"{"}...{"}"}, ok = , cancel = {"}"}
script-fn-window-about = Abre uma janela com os mesmos blocos e espera. Devolve {"{"} action = , value = , values = {"}"}, ou nil se a pessoa fechar. action é "ok" no botão principal; ok = false o esconde.
script-fn-open = local w = clareza.open{"{"} title = , width = , height = , content = {"{"}...{"}"} {"}"}
script-fn-open-about = Abre uma janela que fica, e o script continua enquanto ela estiver aberta. Sem content, ela é toda para desenhar; no meio dos blocos, o desenho vai em {"{"} canvas = true, height = {"}"}. O que acontece nela chama as funções que você definir: w.draw(), w.update(segundos), w.action(nome, valor, valores), w.mousepressed(x, y, botão), w.mousereleased, w.mousemoved(x, y, dx, dy), w.wheelmoved(dx, dy), w.keypressed(tecla), w.keyreleased, w.textinput(texto), w.resize(largura, altura), w.focus(ligado), w.changed() (o projeto ou a seleção mudou) e w.quit(). Há também w:show{"{"}...{"}"} (outros blocos), w:set_title(texto), w:redraw(), w:close(), w.width, w.height e w.values. draw, update, resize e changed só podem consultar.
script-fn-graphics = clareza.graphics
script-fn-graphics-about = Desenha, dentro de w.draw: setColor(r, g, b, a) de 0 a 1, setLineWidth, line, polygon, rectangle, circle, ellipse, arc, points, print(texto, x, y), printf(texto, x, y, largura, "center"), clear, setScissor, push, pop, translate, scale e rotate. As formas começam com "fill" (cheia) ou "line" (contorno). newImage("arquivo.png") lê uma imagem da pasta da extensão, e draw(imagem, x, y, ângulo, escala) a mostra. newFont(tamanho) e setFont trocam as letras; getFont():getWidth(texto) as mede. getTheme() dá as cores do programa: background, text, dim, line, accent, ok, warn, error e dark.
script-fn-draw3d = w:draw_3d{"{"} {"{"} line = {"{"}...{"}"} {"}"}, ... {"}"}
script-fn-draw3d-about = Desenha sobre o modelo, no lugar do que esta janela tinha desenhado ali. Os pontos são {"{"} x, y, z {"}"}, em metros. Cada item é um destes: {"{"} line = pontos, width = , closed = {"}"}, {"{"} point = , size = {"}"}, {"{"} face = pontos, holes = {"}"}, {"{"} points = , triangles = , colors = {"}"} (como clareza.geometry dá), {"{"} text = , at = , size = , background = {"}"} ou {"{"} elements = , model = {"}"}, que muda a cor de elementos. Todos aceitam color ("#ff8000" ou {"{"} r, g, b {"}"} de 0 a 1) e alpha (opacidade). on_top = true desenha à frente do modelo; light = false mantém a cor exata de uma face; id é o nome para o w:pick. Devolve os elementos que não foram encontrados. Tudo some com a janela.
script-fn-pick = w:pick{"{"} what = , text = , keep = {"}"}
script-fn-pick-about = O próximo clique no 3D vai para w.picked(achado), que você define. what é "element" (elemento), "point" (ponto, que gruda nos cantos) ou "item" (o que foi desenhado com um id). achado tem point e, do elemento, guid, id, class, name e model, ou item. Com Esc, achado é nil. keep = true continua até o Esc. text diz o que clicar. w:stop_picking() desiste. Só funciona em resposta à pessoa.
script-fn-hands = clareza.mouse, clareza.keyboard e clareza.timer
script-fn-hands-about = Para uma janela que fica: mouse.getPosition(), mouse.isDown(1), keyboard.isDown("shift"), timer.getTime() e timer.getDelta().
script-fn-read = clareza.read_file{"{"} types = {"{"} "csv", "xlsx" {"}"} {"}"}
script-fn-read-about = Pede um arquivo e dá o que há nele. Quem escolhe é a pessoa: o script só sabe o nome. Uma planilha (.csv, .xlsx) dá {"{"} name = , sheets = {"{"} {"{"} name = , rows = {"}"} {"}"} {"}"}, com as células vazias como ""; qualquer outro dá {"{"} name = , text = {"}"}. As células de um .csv são sempre textos, e as datas de um .xlsx vêm como 2026-12-30. as_text = true dá um .csv como texto. nil se a pessoa desistir. Só funciona em resposta à pessoa. Na linha de comando, --read diz qual é.
script-fn-write = clareza.write_file{"{"} name = "portas.xlsx", rows = {"}"}
script-fn-write-about = Pergunta onde salvar um arquivo e dá o nome dele, ou nil se a pessoa desistir. O que vai nele é text = , rows = (uma lista de linhas, cada uma uma lista de células) ou sheets = {"{"} {"{"} name = , rows = {"}"}, ... {"}"}. Num .xlsx, columns, header, freeze, filter e merge dão a aparência, e uma célula pode ser {"{"} value = , bold = true {"}"}. Não grava programas nem o que está aberto no Clareza. Só funciona em resposta à pessoa. Na linha de comando, --write diz onde.
script-fn-settings = clareza.load_settings() e clareza.save_settings(tabela)
script-fn-settings-about = O que a extensão guarda de uma vez para outra, neste computador: até 1 MB. load_settings dá uma tabela vazia enquanto nada foi salvo. save_settings troca tudo, e só funciona em resposta à pessoa.
script-fn-json = clareza.json.decode(texto) e clareza.json.encode(valor, true)
script-fn-json-about = De JSON para uma tabela e de volta. true escreve um campo por linha. Um null dentro de uma lista vira clareza.null.
script-fn-require = require("comum.textos")
script-fn-require-about = Roda comum/textos.lua (ou comum/textos/init.lua), da mesma pasta, uma vez, e dá o que ele devolveu. É assim que se usa uma biblioteca escrita em Lua: ponha os arquivos dela na pasta. Só nas extensões e na linha de comando.
script-done = terminou.
script-rows =
    { $n } { $n ->
        [1] linha
       *[other] linhas
    }
script-use-copy = (use Copiar)
script-line = linha { $line }
script-line-of = { $file }, linha { $line }
script-require-name = require precisa do nome de um arquivo, como em require("comum.textos")
script-load-big = o código dado a load é grande demais: até { $n } MB
script-load = load recebe um texto com código em Lua, ou uma função que o dá em partes
script-circle = estes arquivos se chamam em círculo: { $files }
script-no-file = não há { $file } na pasta do script
script-no-files = require só funciona numa extensão já salva ou na linha de comando, em que o script tem uma pasta
script-missing = clareza.{ $name } não existe

# Erros da tela montada por um script. $at: onde foi ("bloco 2 (button)"); as palavras em inglês são da linguagem.
content-beside = ao lado de content não pode haver { $key }
content-text = { $at }: { $key } tem de ser um texto
content-long = { $at }: { $key } é grande demais; use uma tabela
content-flag = { $at }: { $key } tem de ser true ou false
content-tone = { $at }: tone serve { $names }
content-deep = { $at }: há grupos demais, um dentro do outro
content-block = bloco { $n }
content-many = há blocos demais (o limite é { $max }); para muitos itens, use uma tabela
content-heavy = há texto demais (o limite é { $max } letras); para muitos itens, use uma tabela
content-table-big = a tabela é grande demais (o limite é { $columns } colunas e { $cells } células)
content-table-heavy = as tabelas têm texto demais (o limite é { $max } MB)
content-two = { $at }: { $a } e { $b } são blocos separados
content-which = { $at }: falta dizer o que ele é. Serve { $names }
content-no-key = { $at }: não tem { $key }
content-has-keys = { $at }: não tem { $key }. Tem { $names }
content-progress = { $at }: progress vai de 0 a 1
content-table = { $at }: table é uma lista, ou columns e rows
content-field-name = { $at }: falta o nome do campo
content-field-twice = { $at }: já há um campo "{ $name }"
content-options = { $at }: options é uma lista de textos
content-lines = { $at }: lines vai de 1 a 40
content-canvas = { $at }: só cabe um desenho, e só em uma janela aberta com clareza.open
content-height = { $at }: a largura e a altura são números de 1 a 10000
content-value = { $at }: value é um texto, um número, ou true e false
content-field = { $at }: cada campo é {"{"} nome, valor {"}"}, com um tone opcional
ask-table = clareza.window recebe uma tabela: clareza.window{"{"} title = , content = {"}"}
ask-from-ai = um script escrito pela IA não abre janelas: devolva com return o que interessa

## Um script com janelas abertas
live-open-table = clareza.open recebe uma tabela: clareza.open{"{"} title = , width = , height = {"}"}
live-only-draws = só dá para desenhar dentro da função draw de uma janela
live-number = { $name } tem de ser um número
live-color = uma cor são três ou quatro números de 0 a 1: vermelho, verde, azul e opacidade
live-mode = o primeiro argumento é "fill" (cheio) ou "line" (só o contorno)
live-points = aqui são pelo menos { $n } pontos, como x, y, x, y…
live-push = há graphics.push demais sem um graphics.pop
live-pop = há um graphics.pop sem um graphics.push
live-corners = uma forma cheia pode ter até { $n } pontos
live-too-much = há coisa demais para desenhar de uma vez
live-yield = coroutine.yield só funciona dentro de uma corrotina do próprio script
live-many-windows = um script pode ter até { $n } janelas abertas
live-closing = uma janela não pode abrir outra enquanto se fecha
live-only-asks = { $name } só funciona em resposta à pessoa, como um clique, uma tecla ou um botão
live-withdrawn = A autorização desta extensão foi retirada, e o que ela estava fazendo terminou.
live-ended = O script parou de funcionar. As janelas dele não respondem mais.
live-again = Abrir de novo
live-clear = Limpar

## O que um script desenha sobre o modelo
draw3d-list = draw_3d recebe uma lista do que desenhar: w:draw_3d{"{"} {"{"} line = {"{"}...{"}"} {"}"}, ... {"}"}
draw3d-item = draw_3d, item { $n }: { $error }
draw3d-kind = cada item é uma tabela com um destes: { $kinds }
draw3d-key = “{ $key }” não vale para { $kind }, só: { $names }
draw3d-points = aqui vai uma lista de pelo menos { $n } pontos, cada um {"{"} x, y, z {"}"} em metros
draw3d-point = um ponto é {"{"} x, y, z {"}"}, em metros
draw3d-color = uma cor são três ou quatro números de 0 a 1, ou um texto como "#ff8000"
draw3d-number = { $key } tem de ser um número maior que 0, até { $most }
draw3d-yes = { $key } tem de ser true ou false
draw3d-flat = este contorno não tem área
draw3d-triangles = triangles é uma lista de três posições em points, a partir de 1
draw3d-colors = colors precisa de uma cor para cada um dos { $n } pontos
draw3d-elements = elements é uma lista de GlobalIds ou ids do arquivo (#123), e model é o nome do arquivo
draw3d-text = um texto precisa das palavras em text e do ponto em at
draw3d-id = id tem de ser um texto ou um número
draw3d-too-much = há coisa demais para desenhar sobre o modelo
live-image = newImage recebe o nome de um PNG da pasta da extensão, e draw recebe o que newImage devolveu
live-picked = defina a função picked da janela antes de chamar pick
live-in-3d = Desenho no 3D
live-in-3d-tip = Mostra ou esconde o que esta janela desenhou sobre o modelo
pick-table = pick recebe uma tabela: w:pick{"{"} what = "element", text = "Escolha um pilar" {"}"}
pick-what = what tem de ser "element", "point" ou "item"
pick-script = Script
pick-element = clique em um elemento
pick-point = clique em um ponto
pick-item = clique em algo do desenho

# Arquivos que um script lê e grava, escolhidos pela pessoa.
sheet-bad = não é uma planilha do Excel, ou está danificada
sheet-big = grande demais: até { $n } células, contando as vazias no meio
sheet-options-long = { $at }: as opções, juntas, podem ter até { $n } letras
sheet-options-comma = { $at }: uma opção não pode ter vírgula
sheet-name = Planilha
file-table = { $at } recebe uma tabela
file-types = { $at }: types é uma lista como {"{"} "csv", "xlsx" {"}"}
file-not-read = não foi possível ler { $name }: { $e }
file-not-written = não foi possível salvar { $name }: { $e }
file-big = tem mais de { $n } MB
file-not-text = não é um texto nem uma planilha
file-inside = { $at } recebe text, rows ou sheets: um deles
file-rows = { $at }: rows é uma lista de linhas, e cada linha, uma lista de textos, números ou true e false
file-runs = { $name } é um tipo de arquivo que o computador pode executar, e um script não pode gravá-lo
file-text-in-sheet = { $name } é uma planilha: use rows ou sheets no lugar de text
file-formula = este texto tem uma célula com fórmula. Em { $name }, use rows no lugar de text: cada célula é gravada como está
file-csv-one = em { $name } só cabe uma planilha: use .xlsx
file-sheet-kinds = { $name }: uma planilha é salva como .xlsx ou .csv
file-many-canceled = a pessoa cancelou a escolha do arquivo várias vezes
file-is-open = { $name } está aberto no Clareza: escolha outro nome
file-ai = um script de IA não pode escolher arquivos
file-read-title = Abrir arquivo
file-write-title = Salvar arquivo
file-kinds = Arquivos
json-bad = não é um JSON: { $e }
settings-only-extension = só uma extensão já salva guarda configurações
settings-table = clareza.save_settings recebe uma tabela
settings-big = as configurações passam de { $n } MB
settings-failed = não foi possível salvar as configurações: { $e }
picture-only-extension = imagens só funcionam em uma extensão já salva
picture-many = imagens demais: elas somam mais de { $n } milhões de pixels
