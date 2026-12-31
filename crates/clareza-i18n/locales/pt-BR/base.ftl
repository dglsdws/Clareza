### Palavras usadas no programa todo.

# "," ou ".": como os decimais são escritos quando a pessoa não escolheu.
decimal-mark = ,
# Como as datas são escritas: %d dia, %m mês, %Y ano. O prazo de uma issue é digitado na mesma ordem.
date-format = %d/%m/%Y
# As letras de dia, mês e ano para quem digita uma data: dd/mm/aaaa.
date-day = dd
date-month = mm
date-year = aaaa
close = Fechar
remove = Remover
copy = Copiar
open-dialog = Abrir…
save-ifc = Salvar IFC
save-session = Salvar sessão
fit = Enquadrar
selection = Seleção
orthographic = Ortográfica
hide = Ocultar
isolate = Isolar
show-all = Mostrar tudo
save = Salvar
clear = Limpar
section = Corte
planes = Planos
measurement = Medição
point-to-point = Ponto a ponto
between-elements = Entre elementos
elevation = Elevação
colors = Cores
model = Modelo
discipline = Disciplina
class = Classe
storey = Pavimento
system = Sistema
check-all = Verificar tudo
rules = Regras
integrity = Integridade
check = Verificar
revisions = Revisões
table = Tabela
edit = Editar
tools = Ferramentas
open-models = Abrir modelos
selected-count =
    { $count ->
        [1] { $count } selecionado
       *[other] { $count } selecionados
    }
expand-all = Expandir tudo
collapse-all = Recolher tudo
name = Nome
description = Descrição
type = Tipo
ifc-models = Modelos IFC
rename = Renomear
delete = Excluir
open = Abrir
collapse = Recolher
close-panel = Fechar painel
cancel = Cancelar
refresh = Atualizar
align-file = Coordenadas do arquivo
align-georef = Georreferência do arquivo
colors-original = Originais
no-class = (Sem classe)
no-storey = (Sem pavimento)
no-system = (Sem sistema)
no-value = (Sem valor)
unknown = Indefinido
and-word = e
or-word = ou
edition-earlier = uma edição anterior do padrão
edition-draft = um rascunho do padrão
edition-note = O arquivo usa { $declared }, { $what }, e foi lido como { $schema }. As diferenças entre as duas podem aparecer como erro.
edition-classes =
    Classes que não existem na edição final: { $names } ({ $total ->
        [1] { $total } entidade
       *[other] { $total } entidades
    }).
and-more = e mais { $n }
no-model-open = Nenhum modelo aberto.
select = Selecionar
model-not-found = modelo não encontrado
value = Valor
material = Material
add = Adicionar
reclassify = Reclassificar
element-count =
    { $total ->
        [1] { $total } elemento
       *[other] { $total } elementos
    }
nothing-found = Nada encontrado.
and-button = E
and-tip = O elemento precisa passar em todos os filtros
or-button = OU
or-tip = Basta passar em um dos filtros
yes = Sim
no = Não
geometry = Geometria
no-type = (Sem tipo)
not-applicable = Não aplicável
passed = Aprovado
no-data = Sem dado
failed-warning = Reprovado (aviso)
failed-error = Reprovado (erro)
isolate-failures = Isolar falhas ({ $n })
focus-on = Foco: { $name }
only-failures = Só falhas
filter-rules = Filtrar regras…
edit-dialog = Editar…
isolate-count = Isolar ({ $n })
issue-button = Issue
issue-failed-tip = Criar issue dos elementos reprovados
issue-element = Criar issue deste elemento…
more-elements =
    … e mais { $n ->
        [1] { $n } elemento
       *[other] { $n } elementos
    }
error = Erro
warning = Aviso
failed = Reprovado
checking = Verificando…
file-count =
    { $total ->
        [1] { $total } arquivo
       *[other] { $total } arquivos
    }
error-count =
    { $n ->
        [1] { $n } erro
       *[other] { $n } erros
    }
warning-count =
    { $n ->
        [1] { $n } aviso
       *[other] { $n } avisos
    }
more = … e mais { $n }
n-of = { $n } de { $total }
create-issue = Criar issue
none-of = — de { $total }
write-failed = Não foi possível gravar: { $e }
empty-value = (vazio)
unnamed = sem nome
no-globalid = sem GlobalId
no-name = (sem nome)
# Idioma do relatório e dos scripts de exemplo.
language-code = pt-BR

# Grandezas, nas configurações de unidades.
kind-length = Comprimento
kind-area = Área
kind-volume = Volume
kind-angle = Ângulo
kind-mass = Massa
kind-temperature = Temperatura
kind-flow = Vazão
kind-pressure = Pressão
kind-power = Potência
kind-transmittance = Transmitância térmica

# Unidade de um valor.
unit = Unidade
unit-default = Como nas Configurações
unit-model = Do modelo
unit-decimals = Casas decimais
unit-decimals-auto = Automático
unit-fraction = Menor fração
unit-in-file = No arquivo: { $value }
unit-with-file = { $shown } ({ $file } no arquivo)
unit-step = unidade de { $name }
unit-wrong = "{ $typed }" não pode ser convertido para a unidade do arquivo ({ $unit })
color = Cor
colors-no-system = Nenhum elemento está num sistema do IFC. Alguns programas gravam o sistema como propriedade: use-a para colorir.
material-of-whole = De { $whole }, do qual este elemento faz parte
