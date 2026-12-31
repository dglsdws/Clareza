# Os dados brutos dos modelos, para scripts e extensões.

data-setup = Configuração do modelo
data-setup-about = Como cada modelo aberto foi configurado: schema (a versão do IFC), length_to_m (quantos metros tem uma unidade de comprimento do arquivo), units (por tipo, como units.PRESSUREUNIT, com symbol, o símbolo, to_si, o fator para a unidade do SI, e plus, o que se soma a uma temperatura), site (latitude, longitude e elevation), true_north (o norte verdadeiro, uma direção [x, y, z]), map (a posição nas coordenadas do mapa) e grid (os eixos, com name, start e end).
data-entities = Entidades do IFC
data-entities-about = Qualquer entidade do arquivo, como foi escrita: id, class, guid, name e attributes, com os nomes do padrão IFC e nas unidades do arquivo. Um atributo que aponta para outra entidade vem como {"{"} id, class {"}"}, e o id dela serve para a próxima consulta; um valor que traz o próprio tipo vem como {"{"} type, value {"}"}. O que não foi preenchido fica de fora.
data-geometry = Geometria
data-geometry-about = A forma dos elementos, como aparece na tela, em metros. Cada item tem meshes, com color, points ([x, y, z]) e triangles (três posições em points, a partir de 1), e lines, para os que são feitos só de linhas. problems diz o que não pôde ser desenhado. Até 250 mil triângulos por vez.
data-axes = Eixos e seções
data-axes-about = A linha que cada elemento segue e a seção dele, para calcular vigas, pilares, tubos e dutos. Tudo em metros. axis é a linha e length, o comprimento dela; axis_from diz se é o eixo que está no arquivo (ifc) ou o caminho do sólido (body), que só vale para vigas, pilares, estacas, barras e trechos de tubo, duto e cabo. sections traz cada seção, com class, name, sizes (as medidas que o arquivo dá por nome), area, shapes (outline, o contorno, e holes, os furos, no plano dela), path (o caminho do centro, antes dos cortes) e start (onde fica o plano dela). from diz se ela vem do corpo (body) ou só do material (material). placement é onde o elemento está e as direções dele. Uma forma feita só de faces não tem seção.
data-connections = Ligações
data-connections-about = A que cada elemento está ligado, como o arquivo declara. Cada uma das connections traz o outro elemento (id, guid, class, name), relation (a classe da relação no IFC), relation_id, side e other_side (o papel de cada um nela) e, entre tubos e equipamentos, port, other_port, at (o ponto, quando o arquivo diz onde a conexão fica) e flow (SOURCE, SINK ou SOURCEANDSINK). Inclui conexões de instalações, estrutura, aberturas e o que as preenche, revestimentos, limites de ambientes, partes e local. ports lista as conexões do elemento, com at, way (a direção), flow e free (não está ligada a nenhuma outra).

data-arg-elements = GlobalIds ou números do arquivo (#123). Qualquer entidade pode ser citada, mesmo sem geometria.
data-arg-class = No lugar de elements: todos os de uma classe do IFC, com os subtipos (IfcBeam, IfcFlowSegment, IfcElement…).
data-arg-model = Só deste modelo, quando há mais de um aberto.
data-arg-offset = Quantos pular, para pedir uma lista longa em partes.
data-arg-limit = Quantos trazer, no máximo; next_offset diz onde começa o resto.
data-arg-used-by = Traz também, em used_by, as entidades que apontam para cada uma, com o atributo que usam para isso.

data-elements-or-class = Diga elements ou class (só um dos dois).
data-no-class = Não existe a classe “{ $class }” no IFC.
data-too-many = São { $n } itens, e cabem até { $max } por vez. Use limit e offset, ou peça menos.
data-too-large = Depois de { $n } itens, a resposta já ficou grande demais. Use limit e offset, ou peça menos.
data-too-many-triangles = São { $n } triângulos, e cabem até { $max } por vez. Peça menos elementos.
