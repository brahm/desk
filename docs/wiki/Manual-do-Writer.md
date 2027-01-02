Processador de texto e diagramação no mesmo aplicativo

Para o Desk Writer 0.8, o beta

## Conteúdo

- [Bem-vindo ao Desk Writer](#bem-vindo-ao-desk-writer)
- [Ferramentas e técnicas](#ferramentas-e-técnicas)
- [Criar, abrir e salvar](#criar-abrir-e-salvar)
- [Páginas e partes do documento](#páginas-e-partes-do-documento)
- [Revisar e corrigir](#revisar-e-corrigir)
- [Trabalhar com texto](#trabalhar-com-texto)
- [Trabalhar com estilos](#trabalhar-com-estilos)
- [Parágrafos, listas e colunas](#parágrafos-listas-e-colunas)
- [Imagens, formas e outros objetos](#imagens-formas-e-outros-objetos)
- [Tabelas](#tabelas)
- [Gráficos](#gráficos)
- [Mala direta](#mala-direta)
- [Imprimir e exportar](#imprimir-e-exportar)
- [Modelos seus](#modelos-seus)
- [Idiomas e acessibilidade](#idiomas-e-acessibilidade)
- [Atalhos de teclado](#atalhos-de-teclado)

## Bem-vindo ao Desk Writer

O que é o Desk Writer, e como este manual está organizado.

O Desk Writer é o processador de texto do Desk, a suíte de escritório para o GNOME. O que quer que você escreva, do trabalho da escola ou de uma carta ao folheto de uma padaria ou a um livro, você começa de um modelo ou de uma página em branco, digita e dá ao texto e às páginas a aparência que quiser com os estilos e o Inspetor. Imagens, formas, tabelas e gráficos ficam no texto ou soltos na página, e o texto corre em volta deles.

O Desk Writer faz dois tipos de documento:

- **Documentos de processamento de texto**, para texto que corre de página em página: cartas, relatórios, trabalhos, livros. As páginas aparecem conforme você digita.
- **Documentos de layout de página**, para composições em que você coloca cada bloco: folhetos, cartazes, boletins, cartões. O texto fica em caixas de texto que você pode encadear, para que ele passe de uma para a outra.

O Desk Writer salva em OpenDocument (`.odt`), o formato padrão que o LibreOffice e outros programas também leem. Ele abre documentos do Word (`.docx`) e do Pages, do Pages '09 ao atual, e exporta PDF, Word e EPUB. Funciona sem conta e sem internet, e nada nele exige assinatura.

Este manual segue a ordem do guia do usuário do Pages '09, com o qual muita gente aprendeu: o primeiro capítulo apresenta a janela, os seguintes acompanham o trabalho num documento, da primeira página à impressão e à exportação, e cada capítulo passa pelos seus recursos um a um. Os clipes foram gravados do próprio Desk Writer, rodando no GNOME. Clique numa imagem para ver o seu clipe.

> O Desk Writer tem um guia mais curto embutido: pressione <kbd>F1</kbd> ou escolha *Menu principal › Ajuda*. Para ver todos os atalhos de teclado, pressione <kbd>Ctrl</kbd>+<kbd>?</kbd>.

## Ferramentas e técnicas

A janela e as ferramentas que você usa em todo documento.

### A janela

Cada documento abre numa aba de uma janela. A janela tem quatro partes:

- **A barra de cabeçalho**, no alto. À esquerda ficam o botão *Barra lateral*, o menu *Inserir* e os botões que adicionam objetos: *Tabela*, *Gráfico*, *Caixa de texto*, *Forma*, *Mídia* e *Comentário*. No meio ficam o nome do documento e a sua pasta. À direita ficam *Documentos abertos*, *Buscar*, o botão *Inspetor* e o *Menu principal*.
- **A barra lateral**, à esquerda, que mostra as miniaturas das páginas, o sumário, os estilos, os comentários ou os resultados da busca.
- **O Inspetor**, à direita, que reúne toda a formatação. A sua página *Formato* muda com o que está selecionado (texto, uma imagem, uma forma, uma tabela, um gráfico) e a página *Documento* tem os ajustes do documento inteiro.
- **A página**, com a contagem de palavras e o zoom sobre a sua borda de baixo.

O Desk é feito para telas de 1280 × 720 pixels ou maiores. Numa tela menor a janela abre mesmo assim, com um aviso de que partes dela podem não caber.

### O Inspetor

Onde o Pages '09 tinha uma barra de formatação, uma janela de Fontes, uma de Cores e uma janela do Inspetor, o Desk Writer reúne tudo num Inspetor ao lado da página, como o Pages atual. Pressione *Inspetor* na barra de cabeçalho, ou <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>I</kbd>, para mostrá-lo ou ocultá-lo.

- Com texto selecionado, *Formato* tem a aba *Estilo* (estilo de parágrafo, fonte, alinhamento, espaçamento, listas), a aba *Layout* (recuos, tabulações, bordas, colunas) e a aba *Mais* (paginação, links, hifenização e o estilo do próximo parágrafo).
- Com um objeto selecionado, ele tem as abas desse objeto: *Imagem*, *Texto* e *Organizar* para uma imagem; *Tabela*, *Célula*, *Texto* e *Organizar* para uma tabela; *Gráfico*, *Eixo*, *Séries* e *Organizar* para um gráfico.
- *Documento* tem as abas *Documento*, *Seção*, *Marcadores* e *Info*.

### Ver o documento

O zoom fica embaixo, à direita da página: *Diminuir zoom*, a porcentagem, que abre um menu de tamanhos, e *Aumentar zoom*. O menu *Visualização*, no Menu principal, tem o resto:

- **Uma ou duas páginas** lado a lado.
- **Miniaturas das páginas** e o **Sumário** na barra lateral (<kbd>F9</kbd> mostra a barra lateral). Arraste uma miniatura para mover a sua seção; clique num título do sumário para ir até ele. O sumário acompanha os títulos enquanto você os digita.
- **Visualização de Tela** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd>), que mostra o texto num fluxo só, da largura da janela, para ler e escrever sem as páginas; *Tamanho do Texto* aumenta ou diminui a letra, e um aviso diz o que ela esconde.
- **Estrutura de tópicos**, que mostra o documento pelos seus títulos, para mover partes inteiras para cima e para baixo.
- **Invisíveis** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd>), as marcas de espaços, tabulações, quebras e parágrafos; o **Layout** (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>L</kbd>), as linhas das margens, colunas e caixas; e a **Régua** (<kbd>Ctrl</kbd>+<kbd>R</kbd>).
- **Tela cheia** com <kbd>F11</kbd>.

[<img src="clips/pt-BR/writer/views.webp" width="640" alt="As miniaturas das páginas na barra lateral, o zoom e a Visualização de Tela." />](clips/pt-BR/writer/views.mp4)  
*As miniaturas das páginas na barra lateral, o zoom e a Visualização de Tela.*

Para ir a algum lugar de um documento longo, use *Ir para a página*, no menu Visualização, ou *Navegar por*, que anda por página, seção, título, comentário, alteração, marcador ou resultado da busca.

### Buscar os comandos

Todo comando do Desk Writer pode ser encontrado pelo nome. Pressione <kbd>Ctrl</kbd>+<kbd>/</kbd>, digite algumas letras do que quer fazer e pressione <kbd>Enter</kbd> para executar o comando escolhido. É o jeito mais rápido de chegar a um comando cujo lugar você não lembra.

[<img src="clips/pt-BR/writer/command-search.webp" width="640" alt="Um título passado para maiúsculas pela busca de comandos." />](clips/pt-BR/writer/command-search.mp4)  
*Um título passado para maiúsculas pela busca de comandos.*

### Avisos e preferências

Quando um documento abre com algo que o Desk Writer não conseguiu manter, como uma fonte que você não tem, uma faixa avisa. *Ver avisos* lista cada problema e deixa você escolher uma fonte para pôr no lugar da que falta.

*Menu principal › Preferências* (<kbd>Ctrl</kbd>+<kbd>,</kbd>) tem os ajustes que valem para os seus documentos: o modelo dos documentos novos, o seu nome de autor, as unidades das réguas, a fonte padrão e as correções feitas enquanto você digita (aspas e travessões inteligentes, frações, a lista de substituições).

O Desk Writer segue o estilo claro ou escuro do GNOME. Os seus documentos continuam em papel branco nos dois.

## Criar, abrir e salvar

Os modelos, os arquivos que o Desk Writer abre e como ele guarda o seu trabalho.

### Criar um documento

Quando o Desk Writer abre sem documento, ele mostra o seletor de modelos. *Básico* tem *Em branco*, para um documento de processamento de texto, e *Layout em branco*, para um de layout de página; *Papelaria* tem envelopes do tamanho usado na sua região; *Meus Modelos* tem os modelos que você salvou.

#### Para começar um documento novo

1.  Pressione <kbd>Ctrl</kbd>+<kbd>N</kbd>, ou escolha *Menu principal › Novo documento*.
2.  Clique duas vezes num modelo. O documento abre numa aba nova, pronto para digitar.

[<img src="clips/pt-BR/writer/new-document.webp" width="640" alt="O seletor de modelos, Em branco, e as primeiras palavras." />](clips/pt-BR/writer/new-document.mp4)  
*O seletor de modelos, Em branco, e as primeiras palavras.*

> Para pular o seletor, escolha um modelo em *Para Novos Documentos*, nas Preferências. <kbd>Ctrl</kbd>+<kbd>N</kbd> passa a começar direto dele.

### Abrir um documento

Pressione <kbd>Ctrl</kbd>+<kbd>O</kbd>, ou escolha *Menu principal › Abrir recente* para um documento que você usou há pouco. Você também pode abrir um documento pelo Arquivos, ou soltá-lo na janela. O Desk Writer abre:

- texto OpenDocument (`.odt`), do Desk, do LibreOffice e de outros, e modelos OpenDocument (`.ott`);
- documentos do Word (`.docx`);
- documentos do Pages, tanto os do Pages '09 quanto os do Pages atual.

Um documento do Pages ou do Word abre como um documento novo, sem título, para que o arquivo dele fique como estava. O que não pôde ser mantido aparece nos avisos.

### Vários documentos

Cada documento tem uma aba. <kbd>Ctrl</kbd>+<kbd>Page Up</kbd> e <kbd>Ctrl</kbd>+<kbd>Page Down</kbd> vão para o anterior e o próximo, <kbd>Alt</kbd>+<kbd>1</kbd> a <kbd>Alt</kbd>+<kbd>9</kbd> para os nove primeiros, e *Documentos abertos*, na barra de cabeçalho, mostra todos lado a lado. Arraste uma aba para fora da janela para dar a ela uma janela própria.

### Salvar, e as versões de um documento

Pressione <kbd>Ctrl</kbd>+<kbd>S</kbd> para salvar. Na primeira vez, o Desk Writer pede um nome e uma pasta. A partir daí ele salva sozinho enquanto você trabalha, e por isso fechar um documento nunca pergunta se é para salvar.

O Desk Writer guarda versões: o documento como estava quando você o abriu, e como estava a cada vez que você pressionou <kbd>Ctrl</kbd>+<kbd>S</kbd>.

#### Para voltar a uma versão anterior

1.  Escolha *Menu principal › Navegar pelas versões*.
2.  Escolha uma versão. *Restaurar* faz dela o documento de novo; abri-la como cópia deixa você aproveitar partes dela.

Para renomear um documento, clique no nome dele na barra de cabeçalho. *Salvar como* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>S</kbd>) salva em outro lugar, e *Duplicar* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>D</kbd>) abre uma cópia. Um documento novo que você ainda não salvou guarda um rascunho de recuperação, para não se perder se o aplicativo fechar.

### Proteger um documento

- *Menu principal › Definir Senha* pede a senha toda vez que o documento abre, com uma dica para ajudar a lembrá-la. Sem a senha, o documento não pode ser aberto, nem pelo Desk Writer nem pelo LibreOffice. *Alterar Senha* troca ou remove a senha.
- *Menu principal › Bloquear Documento* impede mudanças no documento até que você o libere pela faixa no alto da janela.

### Informações do documento

A aba *Info* da página Documento do Inspetor (<kbd>Alt</kbd>+<kbd>Enter</kbd>) tem o título, o autor, as palavras-chave e os comentários do documento, e conta as suas palavras, caracteres, parágrafos e páginas. A contagem de palavras também fica sempre embaixo da página: clique nela para escolher o que ela conta, ou selecione um trecho para contar só a seleção.

## Páginas e partes do documento

Papel e margens, seções, cabeçalhos e rodapés, notas e sumário.

### Papel, orientação e margens

A aba *Documento* da página Documento do Inspetor define o papel, paisagem ou retrato, as quatro margens e *Páginas espelhadas*, que dá às páginas da esquerda e da direita margens e cabeçalhos espelhados, como num livro. Ela também liga e desliga cabeçalhos e rodapés, define a hifenização e as ligaduras do documento inteiro e transforma um documento de processamento de texto num de layout de página (*Corpo do documento*).

[<img src="clips/pt-BR/writer/document.webp" width="640" alt="A aba Documento: a página virada em paisagem e de volta, e depois as páginas espelhadas." />](clips/pt-BR/writer/document.mp4)  
*A aba Documento: a página virada em paisagem e de volta, e depois as páginas espelhadas.*

### Quebras

*Inserir › Quebra* tem quebra de página (também <kbd>Ctrl</kbd>+<kbd>Enter</kbd>), de coluna, de linha (também <kbd>Shift</kbd>+<kbd>Enter</kbd>), de seção e de layout. Para não deixar um parágrafo se dividir, ou para mantê-lo com o seguinte, use as opções de paginação da aba *Mais*; elas também controlam as viúvas e órfãs, as linhas sozinhas no alto ou no pé da página.

### Seções

Uma seção é uma parte do documento com ajustes de página próprios: as suas colunas, cabeçalhos e rodapés, números de página e fundo de página. Um capítulo costuma ser uma seção.

#### Para começar uma seção nova

1.  Ponha o cursor onde a seção deve começar.
2.  Escolha *Inserir › Quebra › Quebra de seção*.
3.  Na aba *Seção* da página Documento, defina as colunas, se ela começa numa página da direita, os números de página (continuando ou recomeçando) e se a primeira página esconde o cabeçalho e o rodapé.

Nas miniaturas das páginas, as páginas de uma seção ficam agrupadas: arraste-as para mover a seção inteira, ou use o menu de uma miniatura para duplicá-la ou apagá-la.

### Cabeçalhos, rodapés e números de página

Ligue *Cabeçalhos* ou *Rodapés* na aba Documento e clique no cabeçalho ou no rodapé, na página, para digitar nele. Um cabeçalho tem três campos, à esquerda, no meio e à direita. *Inserir › Campo › Número da página*, *Total de páginas* e *Data e hora* põem campos que se atualizam sozinhos. *Inserir › Números de página automáticos* coloca os números para você.

### Notas de rodapé e notas finais

*Inserir › Nota de rodapé* põe uma marca no cursor e uma nota no pé da página. Na aba Documento, em *Notas*, escolha notas de rodapé, notas finais no fim do documento ou no fim de cada seção, o formato das marcas (números, algarismos romanos, letras ou símbolos), se recomeçam em cada página ou seção, e o espaço entre elas. Clique numa marca para ir à nota, e no número da nota para voltar.

### Modelos de página e objetos mestres

Num documento de layout de página, um modelo de página é uma página que você reutiliza: os seus marcadores de posição de texto e de mídia, o seu fundo e os seus objetos. *Adicionar página*, na barra de cabeçalho, adiciona uma página a partir de um modelo, e a aba *Seção* troca o modelo de uma página ou o aplica de novo. *Editar modelos de página* abre os modelos para mudanças.

Em qualquer documento, um objeto levado para o layout da seção, como um logotipo ou uma marca-d'água, aparece em todas as páginas da seção, atrás do texto. A aba *Seção* também define o fundo das páginas: uma cor, um degradê ou uma imagem.

### Sumário

*Inserir › Sumário* lista os títulos do documento, da sua seção, ou até o próximo sumário. Na página Documento, *Estilos a incluir* escolhe quais estilos de parágrafo ele lista, e *Números de página como links* transforma as suas entradas em links. Ele se atualiza enquanto você escreve; *Atualizar agora* o atualiza na hora.

### Marcadores e links

Um marcador dá nome a um lugar do documento. Adicione um com *Inserir › Marcador*; a aba *Marcadores* lista todos. *Inserir › Link* transforma o texto ou o objeto selecionado num link para uma página da web, um e-mail, um telefone, outro documento, um marcador ou, num documento de layout de página, uma página. Um objeto com link mostra uma seta redonda no canto inferior direito. Clique nela para ver ou mudar o link, ou para abri-lo.

## Revisar e corrigir

Comentários, realces e alterações controladas, para trabalhar num documento com outras pessoas.

### Comentários

#### Para adicionar um comentário

1.  Selecione um trecho, um objeto ou uma célula de tabela.
2.  Pressione *Comentário* na barra de cabeçalho, ou <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>K</kbd>.
3.  Digite o comentário.

[<img src="clips/pt-BR/writer/comments.webp" width="640" alt="Um comentário sobre uma palavra selecionada." />](clips/pt-BR/writer/comments.mp4)  
*Um comentário sobre uma palavra selecionada.*

Os comentários aparecem na margem e na página *Comentários* da barra lateral, onde podem ser respondidos, e assim um comentário vira uma conversa. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>K</kbd> vai ao próximo comentário. Um realce (*Inserir › Realce*, <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>H</kbd>) marca o texto sem comentário; digite nele para transformá-lo num.

### Controlar alterações

Com o controle de alterações ligado, o que você digita e apaga fica guardado como alteração, na cor do seu autor, até alguém aceitá-la ou rejeitá-la. Funciona no texto do corpo, nas notas, nos cabeçalhos, nos rodapés, nas caixas de texto e nas formas.

#### Para controlar as alterações

1.  Abra a barra de comentários e alterações pelo menu Visualização e ligue *Registrar alterações*.
2.  Edite o documento. As inserções ficam sublinhadas e as exclusões riscadas, com uma barra na margem.
3.  Para decidir sobre as alterações, selecione uma e use o menu *Ações do controle de alterações* para aceitá-la ou rejeitá-la, ou todas. *Anterior* e *Próximo* percorrem os comentários e as alterações na ordem das páginas.

[<img src="clips/pt-BR/writer/track-changes.webp" width="640" alt="Uma inserção e uma exclusão registradas como alterações." />](clips/pt-BR/writer/track-changes.mp4)  
*Uma inserção e uma exclusão registradas como alterações.*

### O seu nome e a sua cor

Os seus comentários e alterações levam o nome definido em *Autor*, em *Preferências › Geral*. *Visualização › Cor do Autor* escolhe a cor em que eles aparecem, uma por documento, para que as alterações de cada pessoa se distingam.

## Trabalhar com texto

As fontes e a sua aparência, as ajudas de digitação, buscar e substituir, e a ortografia.

### Selecionar texto

Arraste sobre o texto, ou clique duas vezes numa palavra e três vezes num parágrafo. Segure <kbd>Shift</kbd> com as setas para selecionar pelo teclado, e <kbd>Ctrl</kbd> enquanto arrasta para juntar outro trecho à seleção, e assim formatar palavras em lugares diferentes de uma vez.

### Fonte, tamanho e estilo

Selecione o texto e use o grupo *Fonte* da aba *Estilo*: *Família* abre o seletor de fontes, com as suas coleções e uma prévia; *Tipo* escolhe o peso e a largura; *Tamanho* define o tamanho em pontos; e os quatro botões deixam o texto em **negrito** (<kbd>Ctrl</kbd>+<kbd>B</kbd>), *itálico* (<kbd>Ctrl</kbd>+<kbd>I</kbd>), sublinhado (<kbd>Ctrl</kbd>+<kbd>U</kbd>) ou tachado.

[<img src="clips/pt-BR/writer/format-text.webp" width="640" alt="Palavras em negrito e itálico, e um título centralizado, pelo Inspetor." />](clips/pt-BR/writer/format-text.mp4)  
*Palavras em negrito e itálico, e um título centralizado, pelo Inspetor.*

### Cor e preenchimentos

*Preenchimento* dá ao texto uma cor, um degradê que atravessa toda a seleção, um degradê avançado de várias cores, ou uma imagem. *Preenchimentos Salvos* guarda os preenchimentos que você usa sempre. Em *Opções avançadas* ficam a cor de fundo dos caracteres, a linha de base, o espaçamento entre caracteres, as ligaduras e as maiúsculas. *Contorno*, mais abaixo, desenha uma linha em volta das letras, com o seu estilo, a sua cor e a sua largura; um texto com contorno tem também *Sem preenchimento*, que deixa só a linha.

Em maiúsculas há *Todas maiúsculas*, *Versalete*, *Iniciais nas palavras principais* (que deixa as palavras curtas de ligação em minúsculas) e *Iniciais em todas as palavras*. Ao contrário de digitar o texto de novo, pode ser desligado e deixa as letras como você as digitou.

### Capitulares

Ligue *Capitular* na aba Estilo para que as primeiras letras de um parágrafo fiquem da altura de várias linhas. *Estilos de capitular* tem aparências prontas, e você pode definir o número de linhas e de letras, erguê-la acima da primeira linha, dar a ela uma forma de fundo e uma borda, e fazer o texto seguir o seu contorno.

### Ajudas de digitação

- Aspas inteligentes. As aspas retas viram aspas curvas enquanto você digita. Nas Preferências, *Aspas duplas* e *Aspas simples* têm oito estilos cada.
- Travessões inteligentes. Dois hifens viram um travessão. A chave é separada da chave das aspas.
- Links. Um endereço da web ou de email vira link quando você digita um espaço depois dele. Ligue *Criar links de números de telefone* para os telefones. Com *Aplicar o estilo de link* ligado, o texto de um link novo recebe o estilo de caractere Link, azul e sublinhado.
- Frações automáticas. Com *Formatar frações automaticamente* ligado, 1/2 vira ½.
- Substituição de texto. Uma lista nas Preferências troca o que você digita, como (c) por ©.
- Caracteres especiais. <kbd>Ctrl</kbd>+<kbd>.</kbd> abre o seletor de emojis e símbolos do GNOME.
- Campos. *Inserir › Campo* adiciona a data e a hora, o número e o total de páginas, o nome do arquivo e campos de mala direta.
- Equações. *Inserir › Equação* (<kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd>) aceita LaTeX ou MathML com prévia ao vivo; a equação fica na linha, no tamanho e na cor do texto. Selecione-a para mudar o tamanho e a cor na aba *Estilo*, e use *Editar equação* nessa aba ou no menu de contexto para escrevê-la de novo.

### Buscar e substituir

Pressione <kbd>Ctrl</kbd>+<kbd>F</kbd> para buscar texto: os resultados se destacam enquanto você digita, e <kbd>Ctrl</kbd>+<kbd>G</kbd> vai ao próximo. <kbd>Ctrl</kbd>+<kbd>H</kbd> mostra o campo de substituição. *Avançado* diferencia palavras inteiras e maiúsculas, e também busca e troca estilos de parágrafo e de caractere. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>F</kbd> lista todos os resultados na barra lateral.

[<img src="clips/pt-BR/writer/find-replace.webp" width="640" alt="Todas as ocorrências de uma palavra trocadas de uma vez." />](clips/pt-BR/writer/find-replace.mp4)  
*Todas as ocorrências de uma palavra trocadas de uma vez.*

### Ortografia e gramática

As palavras com erro ficam sublinhadas enquanto você digita, no idioma do texto. Clique com o botão direito numa delas para escolher uma correção, aprender a palavra ou ignorá-la, ou pressione <kbd>Ctrl</kbd>+<kbd>;</kbd> para ir à próxima. *Ortografia e gramática* (<kbd>Ctrl</kbd>+<kbd>:</kbd>) é uma página da barra lateral. Ela mostra cada erro com sugestões, e *Sugerir* procura outras para a palavra do campo. *Idioma* escolhe o dicionário de todos os textos, e *Verificar gramática* marca também a gramática. O menu de uma palavra também a procura no dicionário.

Clique com o botão direito numa palavra que o Desk corrigiu para voltar ao que você digitou, ou para nunca mais corrigi-la.

### Hifenização

A hifenização é definida para o documento inteiro na aba Documento, e desligada para parágrafos isolados na aba Mais. Uma palavra que você nunca quer ver partida pode ser marcada pelo seu menu.

## Trabalhar com estilos

Uma mudança num estilo muda todos os parágrafos que o têm.

Um estilo é um conjunto de formatação com nome. Os estilos de parágrafo dão a sua aparência a parágrafos inteiros (um título, o corpo do texto, uma legenda), os de caractere a palavras dentro de um parágrafo (uma ênfase, um nome), e os de lista aos marcadores e recuos das listas. Usar estilos mantém o documento coerente, monta o sumário e deixa você mudar toda a aparência de uma vez.

### Aplicar um estilo

Abra *Estilo de parágrafo*, no alto do painel Formato, ou *Estilo de caractere*, no grupo Fonte, e escolha um estilo: cada nome aparece com a aparência do seu estilo. Você também pode mostrar os estilos na barra lateral com <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> e clicar num deles. As teclas <kbd>Ctrl</kbd>+<kbd>1</kbd> a <kbd>Ctrl</kbd>+<kbd>8</kbd> aplicam os estilos que você atribuir a elas.

[<img src="clips/pt-BR/writer/styles.webp" width="640" alt="Um título novo e o seu texto, com os estilos da barra lateral." />](clips/pt-BR/writer/styles.mp4)  
*Um título novo e o seu texto, com os estilos da barra lateral.*

### O tamanho, o espaço e a altura das letras

*Fonte*, *Espaçamento entre Caracteres*, *Linha de Base* e *Transformações*, no menu de contexto do texto selecionado, mudam as letras um passo de cada vez. *Maior* e *Menor* andam um ponto a partir do tamanho que cada parte tem. *Apertar* e *Afrouxar* aproximam ou afastam as letras. *Sobrescrito* e *Subscrito* as deixam pequenas e altas ou baixas, e o mesmo comando desfaz isso; *Levantar* e *Abaixar* as movem um ponto. *Transformações* muda o próprio texto: maiúsculas e minúsculas, ou as formas de largura inteira e de meia largura do texto em chinês, japonês e coreano.

### Mudar um estilo

Quando você muda a aparência de um parágrafo que tem um estilo, o nome do estilo aparece com um asterisco. *Atualizar*, ao lado do nome, leva a mudança para o estilo, e todos os seus parágrafos a acompanham. A seta de um estilo na lista abre os seus comandos: *Limpar alterações* desfaz a mudança, e os outros renomeiam o estilo, o apagam ou dão a ele um atalho. O *+* acima da lista cria um estilo a partir da seleção. Os estilos da barra lateral têm os mesmos comandos no menu. Os botões no pé da barra lateral mostram ou escondem os estilos de caractere e de lista. O menu do *+* que fica ali tem *Mostrar só os estilos em uso*. Ele deixa só os estilos que algum texto do documento tem.

### Copiar uma aparência

*Copiar estilo* e *Colar estilo* dão a aparência de uma coisa a outra. Selecione um trecho e pressione <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>C</kbd>, depois selecione o outro trecho e pressione <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>V</kbd>. Com só algumas letras selecionadas, as letras mudam e o parágrafo fica como está; com parágrafos inteiros, o estilo de parágrafo vai junto. Os mesmos dois comandos, que também estão no menu de contexto, valem para uma forma, uma imagem, uma linha, um gráfico e as células de uma tabela, e você pode colar em vários de uma vez. *Importar estilos*, no menu dos estilos, traz os estilos de outro documento para este.

### Estilos de objeto, de tabela e de gráfico

Formas, caixas de texto, imagens, filmes, tabelas e gráficos também têm estilos, mostrados no alto das suas abas no Inspetor. Clique num para aplicá-lo, e *Novo estilo a partir da seleção*, o botão depois do último, cria um a partir do objeto selecionado. O estilo de uma forma ou de uma caixa de texto também define o texto: clique com Alt, ou escolha *Aplicar somente o estilo da forma* no menu do estilo, para deixar o texto como está. Arraste uma amostra para mudar o seu lugar, ou tecle Alt e uma seta com o foco nela. *Criar estilo a partir de imagem*, no mesmo menu, cria um estilo com as cores de uma imagem, e uma imagem solta sobre uma amostra faz o mesmo. Para caixas de texto, *Definir como aparência padrão da caixa de texto* dá às caixas de texto novas do documento a aparência da selecionada.

## Parágrafos, listas e colunas

Alinhamento, espaçamento, tabulações e bordas, listas de todo tipo, e colunas.

### Alinhamento, espaçamento e recuos

O grupo *Alinhamento* da aba Estilo alinha os parágrafos à esquerda, ao centro ou à direita, ou os justifica; o botão ao lado define a direção do parágrafo, da direita para a esquerda ou da esquerda para a direita. Os botões de *Recuo* movem o parágrafo, ou o item de uma lista, um passo para dentro ou para fora. *Espaçamento* define o espaço entre linhas, em linhas ou em pontos com *No mínimo*, *Exatamente* e *Entre*, e o espaço antes e depois. A aba *Layout* tem os recuos, as tabulações, com o alinhamento, o preenchimento e o caractere decimal, e as colunas. Em *Fundo e bordas*, *Borda* escolhe a linha, e os botões de *Lados* a põem acima, abaixo, à esquerda, à direita ou em volta; *Cantos Arredondados* vale com a borda em volta. Você também pode arrastar os recuos e as tabulações na régua.

### Listas

Comece uma linha com um número e um ponto, uma letra ou um hífen e digite um espaço: o Desk Writer a transforma numa lista. <kbd>Tab</kbd> e <kbd>Shift</kbd>+<kbd>Tab</kbd> no começo de um item o movem um nível para dentro ou para fora, e <kbd>Enter</kbd> num item vazio termina a lista.

[<img src="clips/pt-BR/writer/lists.webp" width="640" alt="Uma lista numerada digitada como texto, com um segundo nível." />](clips/pt-BR/writer/lists.mp4)  
*Uma lista numerada digitada como texto, com um segundo nível.*

*Marcadores e numeração*, na aba Estilo, tem a aparência da lista. *Estilo de lista* abre os estilos prontos, como *Bullet*, *Lettered* e *Harvard*: clique num deles para usá-lo, ou aperte *+* para criar um a partir da seleção. A seta de cada estilo tem os seus comandos. *Redefinir pela seleção* dá ao estilo a aparência da lista que você mudou, e *Limpar alterações* desfaz as suas mudanças. Um asterisco depois do nome diz que a lista tem mudanças próprias.

*Tipo* escolhe entre marcadores de texto, marcadores de imagem e números, e *Sem marcadores* tira os marcadores e deixa o texto no lugar. *Marcadores prontos* e *Imagens prontas* têm marcadores para escolher. *Formato do número* tem letras, números romanos e os números do chinês, do japonês e do coreano. *Números em níveis* escreve 1.1 e 1.2, para documentos jurídicos. As linhas abaixo definem a cor, o tamanho e o lugar dos marcadores, o nível e os recuos. Na Estrutura de tópicos, ou arrastando o marcador de um item no texto, você move um item com os seus subitens.

### Colunas

A aba *Layout* define o número de colunas, a sua largura e o espaço entre elas, para a seção ou só para os parágrafos selecionados. As colunas de parágrafos selecionados ficam equilibradas quando há texto depois delas. *Inserir › Quebra › Quebra de coluna* leva o texto depois do cursor para a próxima coluna. Para ler as colunas da direita para a esquerda, tecle <kbd>Ctrl</kbd>+<kbd>/</kbd> e escolha *Inverter a Ordem das Colunas*. Enquanto você edita o texto de uma forma ou de uma caixa de texto, a aba define as colunas e a *Margem interna* dessa caixa.

### Caixas de texto e texto encadeado

*Caixa de texto*, na barra de cabeçalho, adiciona uma caixa de texto que você coloca onde quiser. Para fazer o texto passar de uma caixa a outra, selecione uma caixa e clique no círculo da sua borda, depois clique na próxima caixa: as caixas de um encadeamento mostram a sua ordem, e o texto corre por elas conforme cresce.

## Imagens, formas e outros objetos

Imagens, formas, desenhos, som, filmes e objetos 3D, e como o texto corre em volta deles.

Os objetos ou ficam soltos na página, onde você os arrasta e o texto corre em volta, ou ficam na linha do texto e andam com ele. Na aba *Organizar*, *Na linha do texto*, em *Ajuste do texto*, escolhe a segunda forma.

Você chega neles sem o ponteiro. <kbd>Shift</kbd>+<kbd>F4</kbd> seleciona o próximo objeto, também a partir do texto. Depois <kbd>Tab</kbd> vai para o seguinte, as setas o movem, e <kbd>Enter</kbd> entra em um grupo ou no texto de uma caixa. Um leitor de tela encontra cada objeto na sua página, com a sua descrição.

### Formas

*Forma*, na barra de cabeçalho, abre a biblioteca de formas, por categoria e com busca. As formas que você salva com *Salvar em Minhas Formas*, uma ou várias de cada vez, vão para *Minhas Formas*. No mesmo lugar, *Caneta* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>P</kbd>) desenha uma forma sua ponto a ponto, *Desenho* desenha à mão livre e *Linha de conexão* liga dois objetos com uma linha que os acompanha.

[<img src="clips/pt-BR/writer/shape.webp" width="640" alt="Uma estrela da biblioteca, arrastada para o texto, que a contorna, e com outro estilo." />](clips/pt-BR/writer/shape.mp4)  
*Uma estrela da biblioteca, arrastada para o texto, que a contorna, e com outro estilo.*

Com a caneta, cada clique adiciona um canto, e arrastar faz uma curva. Um clique no primeiro ponto fecha a forma, <kbd>Esc</kbd> a deixa aberta e <kbd>Delete</kbd> desfaz o último ponto. Para continuar uma forma aberta, selecione-a, escolha *Caneta* e clique numa das pontas. *Curvas Bézier por padrão*, em *Preferências*, dá às curvas alças para arrastar.

Clique duas vezes numa forma para digitar texto nela. Clique duas vezes na borda, ou escolha *Tornar editável*, para editar os pontos: arraste um ponto para movê-lo, clique duas vezes nele para trocar entre canto e curva, e arraste o ponto pequeno do meio de uma linha para adicionar outro. O menu de contexto de um ponto divide, junta e fecha o caminho. Os pontos verdes de uma forma mudam os cantos, o número de pontas ou de lados e o rabicho de um balão, que você pode arrastar para qualquer lado. Várias formas podem ser combinadas com *Unir*, *Interseção*, *Subtrair* e *Excluir*. A aba *Estilo* define o preenchimento (cor, degradê ou imagem), o traço, com as linhas artísticas do Pages, a sombra, o reflexo e a opacidade.

### Imagens

*Mídia*, na barra de cabeçalho, ou <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>P</kbd>, adiciona uma imagem, um filme ou um som. Você também pode soltar um arquivo na página. O Desk Writer aceita PNG, JPEG, GIF, TIFF, HEIC, SVG (mantido como vetor) e PDF.

- Ajustar. A aba *Imagem* tem *Exposição*, *Saturação* e *Realçar*; *Ajustar imagem* abre uma janela com os outros ajustes: os níveis sob o histograma da imagem, o brilho, o contraste, os realces, as sombras, a nitidez, o ruído, a temperatura e a matiz. *Redefinir imagem* tira todos.
- Máscara. *Editar máscara* (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>M</kbd>), ou um clique duplo na imagem, mostra na página qual parte dela aparece. Arraste as alças para mudar a máscara, ou aperte *Mover a imagem* na barra abaixo para mover a imagem sob ela, e ajuste o tamanho com o controle deslizante. *Concluir* termina, e *Redefinir máscara* mostra de novo a imagem inteira.
- Máscara com uma forma. *Máscara com forma* recorta a imagem numa estrela, num oval ou em outra forma, e os pontos verdes dela continuam funcionando. Com uma imagem e uma forma selecionadas, *Máscara com a seleção* usa essa forma.
- Alfa instantâneo. Arraste sobre uma cor da imagem para deixá-la transparente, como o céu atrás de um prédio. *Redefinir*, na barra abaixo da imagem, traz as cores de volta.
- Descrição. Digite o que a imagem mostra, para quem usa um leitor de tela. Ela é mantida quando você salva e exporta.
- Galeria de imagens. *Inserir › Galeria de imagens* reúne várias imagens num lugar só, com uma legenda para cada uma. Solte imagens nela ou clique no botão *+* dela. Com a galeria selecionada, as setas e os pontos passam pelas imagens. Clique duas vezes nela para dar o tamanho da imagem no quadro com o controle e arrastá-la para o lugar, depois clique em *Concluir*. A aba *Galeria* lista as imagens: clique em uma para mostrá-la, arraste-a para outro lugar e use *+* e *−* para adicionar imagens ou tirar a que está à mostra.

### Som, filmes e objetos 3D

Filmes e sons tocam no documento. Selecione um filme e clique no botão redondo no meio dele para tocá-lo onde está, e clique de novo para pausar. Um som é, ele próprio, um botão redondo: depois de selecionado, um clique o toca e o seguinte o pausa. A aba *Filme*, ou a aba *Som*, tem os mesmos controles, com *Retroceder* e *Avançar*, ajusta o volume, os repete e abre *Editar filme*, que corta com duas alças ou com tempos digitados e escolhe o quadro de pôster; *Gravar Áudio* grava pelo seu microfone. Na janela dele, arraste as duas alças para escolher uma parte da gravação e use *Aparar* para ficar só com ela, *Excluir* para tirá-la ou *Gravar de Novo* para regravá-la. *Editar gravação*, na aba *Som*, abre a mesma janela depois. Um objeto 3D (USDZ, glTF ou OBJ) pode ser girado com o ponteiro e toca a sua animação.

### Ajuste do texto

Na aba *Organizar*, *Ajuste do texto* escolhe como o texto corre em volta de um objeto solto: *Automático* põe o texto dos dois lados de um objeto estreito e acima e abaixo de um largo; você também pode escolher um lado, os dois lados, acima e abaixo, ou nenhum, definir o espaço em volta do objeto e fazer o texto seguir o seu contorno ou a sua caixa.

### Organizar objetos

- Arraste um objeto para movê-lo, e as suas alças para mudar o tamanho; segure <kbd>Shift</kbd> para manter as proporções. As setas o deslocam aos poucos.
- Guias aparecem enquanto você arrasta, para alinhar os objetos com a página e entre si. Arraste a partir da régua para criar uma guia sua.
- A aba *Organizar* define o tamanho e a posição exatos, a rotação e o espelhamento; ela alinha e distribui vários objetos.
- Com vários objetos selecionados, ou com um texto de partes diferentes, um controle cujo valor eles não têm em comum mostra *Valores diferentes* ou “…”. O que você escolhe ou digita ali vale para todos, e cada um mantém o resto da sua aparência.
- Traga um objeto para a frente ou mande-o para trás com <kbd>Ctrl</kbd>+<kbd>\]</kbd> e <kbd>Ctrl</kbd>+<kbd>\[</kbd>; agrupe objetos com <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>G</kbd> e trave um com <kbd>Ctrl</kbd>+<kbd>L</kbd> para que não seja movido sem querer.
- Qualquer objeto pode ter um título e uma legenda, definidos na sua aba Estilo e editados na página.

## Tabelas

Tabelas de texto e números, com fórmulas, ordenação e realce condicional.

### Adicionar uma tabela

#### Para adicionar uma tabela

1.  Pressione *Tabela* na barra de cabeçalho.
2.  Clique num tipo de tabela: com cabeçalhos, básica, simples ou com somas. Os pontos embaixo mostram os tipos noutros estilos. A tabela é adicionada com a primeira célula pronta para digitar.
3.  Digite, e pressione <kbd>Tab</kbd> para ir à próxima célula. No fim da última linha, <kbd>Tab</kbd> adiciona uma linha. <kbd>Enter</kbd> começa uma linha nova na célula, e <kbd>Ctrl</kbd>+<kbd>Enter</kbd> sai do texto dela.

[<img src="clips/pt-BR/writer/table.webp" width="640" alt="Uma tabela com cabeçalhos e uma fórmula que multiplica duas células." />](clips/pt-BR/writer/table.mp4)  
*Uma tabela com cabeçalhos e uma fórmula que multiplica duas células.*

Para fazer uma tabela nova com parte de outra, selecione as células e arraste-as para fora, na página; segure <kbd>Alt</kbd> enquanto as arrasta dentro de uma tabela para copiá-las.

### Linhas, colunas e células

A aba *Tabela* define o número de linhas de cabeçalho, de colunas de cabeçalho e de linhas de rodapé, repete o cabeçalho em cada página, alterna a cor das linhas, mostra o título da tabela e a vira da direita para a esquerda. *Altura da linha* e *Largura da coluna* dão o tamanho das linhas e colunas selecionadas, e *Ajustar* ao lado de cada campo ajusta-as ao que as células têm. As linhas crescem com o texto. Desligue *Ajustar a altura das linhas ao conteúdo* para manter a altura delas: o texto que não cabe é cortado, com um pequeno + no canto da célula. <kbd>Alt</kbd> com uma seta adiciona uma linha ou coluna daquele lado. Mescle as células selecionadas, ou divida-as, pelo menu das células. *Travar* impede mudanças numa tabela.

Selecione uma célula, e a tabela mostra letras sobre as colunas e números ao lado das linhas. Clique em uma letra ou em um número para selecionar a coluna ou a linha inteira, e arraste um deles já selecionado para mudá-la de lugar. Arraste a borda entre duas letras ou dois números para mudar o tamanho, ou clique duas vezes nela para ajustar ao que as células têm. Os botões redondos dos cantos adicionam uma linha, uma coluna ou as duas com um clique, ou quantas você percorrer ao arrastar. O primeiro seleciona a tabela e a move. Os pontos brancos das células selecionadas estendem a seleção, e o amarelo preenche as células ao lado. Um clique com o botão direito em uma letra, em um número ou em um botão redondo abre o menu dele.

Com células selecionadas, <kbd>Alt</kbd>+<kbd>Delete</kbd> apaga as linhas delas e <kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>Delete</kbd>, as colunas. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Enter</kbd> seleciona as linhas inteiras, e <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>Enter</kbd>, as colunas inteiras. <kbd>Ctrl</kbd> com uma seta vai até a primeira ou a última célula com conteúdo daquele lado, e <kbd>Shift</kbd> leva a seleção junto. <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>M</kbd> mescla as células. O menu das células as preenche a partir da primeira linha ou coluna, ou das que ficam ao lado. A busca de comandos também encontra *Ajustar a Largura ao Conteúdo*, *Ajustar a Altura ao Conteúdo* e os dois que igualam linhas e colunas.

### Formatos das células

A aba *Célula* define o formato dos números: número, moeda, porcentagem, fração, científico, data e hora, duração, ou um formato personalizado seu, além das bordas e do preenchimento das células. *Realce condicional* colore as células pelo valor, como os números negativos em vermelho.

A aba *Texto*, e as teclas de negrito, itálico, sublinhado e alinhamento, mudam o texto de todas as células selecionadas. O texto começa à esquerda e os números terminam à direita até você escolher um alinhamento; <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>U</kbd> volta a isso. A aba tem os estilos de parágrafo e de caractere, a fonte e os seus efeitos, o espaçamento, os recuos, as paradas de tabulação e a borda e o fundo do texto, além do lugar do texto na altura da célula e da *Margem interna*, o espaço em volta dele. Com a tabela inteira selecionada, ela muda todas as células. Para mudar só uma parte do texto de uma célula, dê um clique duplo nela e selecione essa parte: ela recebe as mesmas aparências, um link, um número de página e caracteres especiais, e <kbd>Ctrl</kbd>+<kbd>Tab</kbd> põe uma tabulação ali. O texto de uma célula também recebe listas, por *Marcadores e numeração* ou digitando `1.` e um espaço. As palavras com erro ficam sublinhadas nas células como no resto do documento. <kbd>Esc</kbd> deixa o texto como estava.

### Fórmulas

Uma célula que começa com <kbd>=</kbd> tem uma fórmula. Clique em outras células para incluí-las, ou digite os seus nomes, como `B2`. Enquanto você edita uma fórmula, *Funções* fica no lugar do Inspetor: tem as funções por categoria, uma busca e a ajuda de cada uma, com um exemplo. *Inserir função* põe a função na fórmula com os argumentos a preencher: digite sobre o que está selecionado ou clique em uma célula, e o ponto e vírgula passa ao próximo. Os nomes das funções também são sugeridos enquanto você digita; <kbd>Tab</kbd> aceita o marcado. Os nomes estão no idioma da interface, como `SOMA`, e os nomes em inglês também funcionam. Em um documento com vírgula decimal, o ponto e vírgula separa os argumentos. <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>F3</kbd> leva à busca das funções. Uma fórmula que dá vários valores, como `=ORDENAR(A2:A9)`, preenche as células vazias ao lado, e mostra `#SPILL!` quando uma delas tem algo. Arraste a alça de uma célula para preencher as células ao lado, e use *Ordenar* para pôr as linhas em ordem por uma coluna.

## Gráficos

Gráficos a partir dos seus dados, em duas e três dimensões.

#### Para adicionar um gráfico

1.  Pressione *Gráfico* na barra de cabeçalho, escolha *2D*, *3D* ou *Interativo* e clique em um tipo de gráfico. Os pontos no pé mostram outras cores. Segure Alt ao clicar para desenhar o gráfico na página, arrastando.
2.  Para mudar o tipo depois, pressione *Tipo de gráfico*, na aba Gráfico.
3.  Pressione *Editar dados* embaixo do gráfico, ou clique duas vezes no gráfico, para digitar os dados em uma tabela embaixo do documento. O gráfico muda enquanto você digita.

[<img src="clips/pt-BR/writer/chart.webp" width="640" alt="Um gráfico adicionado pela barra de cabeçalho, depois com outros estilos de gráfico." />](clips/pt-BR/writer/chart.mp4)  
*Um gráfico adicionado pela barra de cabeçalho, depois com outros estilos de gráfico.*

O Desk Writer desenha gráficos de colunas, barras, linhas, áreas, pizza, rosca, dispersão, bolhas e radar, empilhados ou não, em 2D e 3D, e gráficos interativos que passam pelos seus dados com um controle deslizante. As abas do Inspetor definem o resto. Clique em uma série ou em uma fatia do gráfico selecionado para mudar só essa. Segure *Ctrl* e clique para pegar outras, use *Ctrl+A* para todas e *Esc* para voltar ao gráfico inteiro. Arraste uma fatia escolhida da pizza para puxá-la para fora. Clique no título ou na legenda para escolher um deles: ele ganha abas próprias, com a fonte, o fundo e a sombra. Arraste a legenda escolhida para movê-la, ou arraste uma das suas alças para mudar a largura. Clique nos rótulos de um eixo, no nome dele, nos valores de uma série ou no texto de uma linha de referência, e a guia *Rótulos* muda só esses. Clique nas barras de erro, em uma linha de tendência ou em uma linha de referência para mudar o traço e a sombra. *Delete* tira a parte escolhida.

A tabela dos dados tem os nomes na primeira linha e na primeira coluna, e uma amostra da cor de cada série ao lado do número. *Linhas como séries* e *Colunas como séries* dizem quais delas são as séries. Digite depois dos dados para adicionar uma série ou uma categoria, ou cole células de uma planilha. A seta ao lado de um número ou de uma letra tem os comandos que adicionam e apagam linhas e colunas, e um arrasto as leva para outro lugar. *Esc* fecha a tabela.

- *Gráfico*: o estilo, o título, a legenda, o fundo, a borda e a sombra. As barras têm espaços e cantos arredondados, o radar tem a forma da grade, e um gráfico 3D tem a luz, a profundidade e o ângulo. *Fonte do gráfico* muda o texto do gráfico inteiro, ou da parte que *Texto de* escolhe, com a fonte, o tamanho, o estilo e a cor. *Cores do gráfico* tem conjuntos de cores, degradês e texturas para todas as séries, e o gráfico mostra cada um enquanto o ponteiro está em cima. Uma cor arrastada dali para uma série, ou para uma fatia, vai só para ela.
- *Eixo*: os botões do topo escolhem o eixo. Cada um tem o nome, a linha, a escala com o mínimo e o máximo, o formato e o ângulo dos rótulos, as linhas de grade e as marcas. *Adicionar linha de referência* marca a média, a mediana, o mínimo, o máximo ou um valor seu.
- *Séries*: a lista do topo escolhe uma série, ou todas. Elas têm rótulos dos valores com o formato e o lugar, as somas de uma pilha, símbolos, linhas que unem os pontos, linhas de tendência e barras de erro. Uma linha diz *Valores diferentes* enquanto as séries diferem, e um valor novo vale para todas.
- *Fatias* da pizza e *Segmentos* da rosca, no lugar das duas últimas: os nomes e os valores das fatias, a distância dos rótulos, as linhas que levam até eles, a distância da fatia ao centro e o ângulo. A rosca tem também o tamanho do furo.
- *Estilo*: aparece enquanto há séries ou fatias escolhidas, pela lista ou por um clique, e muda só essas. Tem o preenchimento, com uma cor, um degradê ou uma imagem, o contorno, os símbolos, a linha que une os pontos e a sombra.

Dê um clique duplo no título do gráfico, ou no nome de um eixo, de uma linha de tendência ou de uma linha de referência, para digitar por cima. Enter guarda o texto, e Esc deixa como estava.

## Mala direta

Uma carta, um envelope ou uma etiqueta para cada pessoa de uma lista.

#### Para mesclar um documento com uma lista

1.  Ponha um campo para cada dado onde ele deve ficar, com *Inserir › Campo › Campo de mala direta*: o nome, o endereço ou qualquer coluna da sua lista. Os campos do remetente trazem os seus próprios dados.
2.  Na aba Documento, em *Mala direta*, escolha a fonte: uma planilha, ou um grupo dos seus contatos do GNOME.
3.  Ligue *Pré-visualização* para ver os dados de cada registro no documento, com setas para passar de um a outro.
4.  Pressione *Mesclar*. Um documento novo traz uma cópia para cada registro, pronta para imprimir ou exportar.

Os envelopes de *Papelaria*, no seletor de modelos, já vêm com os campos do remetente e do destinatário no lugar.

## Imprimir e exportar

Papel, PDF, Word e EPUB.

### Imprimir

Escolha *Menu principal › Imprimir* (<kbd>Ctrl</kbd>+<kbd>P</kbd>). O diálogo de impressão do GNOME abre no papel do documento, com uma aba própria que escolhe se os comentários e os fundos de página são impressos. Para imprimir só algumas páginas, selecione-as na barra lateral e escolha *Seleção*.

### Exportar

Abra *Menu principal › Exportar para* e escolha o formato. A janela tem uma aba para cada um, então ainda dá para trocar ali:

- **PDF**, para um documento que aparece igual em qualquer lugar. Escolha a qualidade das imagens, se inclui os comentários e uma senha para abri-lo. Os links, os marcadores e o sumário viram links do PDF, e os títulos o seu índice. O PDF é marcado para os leitores de tela, que leem os títulos, as listas, as tabelas e as descrições das imagens. *Opções avançadas › Acessibilidade* muda isso.
- **Word**, para quem usa o Microsoft Word, com senha se você quiser. Formas e caixas de texto continuam editáveis onde o Word as tem, e os gráficos também.
- **EPUB**, para um livro que os leitores digitais ajustam às suas telas, ou com layout fixo, que mantém as páginas. Defina o título, o autor, a capa, a categoria e o idioma.

[<img src="clips/pt-BR/writer/export.webp" width="640" alt="Exportar para › PDF pelo Menu principal, com as suas opções." />](clips/pt-BR/writer/export.mp4)  
*Exportar para › PDF pelo Menu principal, com as suas opções.*

### Reduzir o tamanho de um documento

Um documento com muitas imagens e filmes pode ficar grande. *Menu principal › Reduzir tamanho do arquivo* diminui as imagens grandes, tira as partes de filmes e sons cortados que não tocam e codifica os filmes de novo no tamanho que você escolher. Ele mostra o tamanho que o arquivo vai ter, e pode reduzir uma cópia em vez do original. Na próxima vez, ele abre com as escolhas que você fez.

### Mudar o tipo de documento

*Menu principal › Converter em layout de página* transforma um documento de processamento de texto num de layout de página, com o texto em caixas de texto; *Corpo do documento*, na aba Documento, faz o caminho de volta.

## Modelos seus

Comece os seus documentos pelos seus próprios desenhos.

#### Para criar um modelo

1.  Faça um documento com os estilos, as páginas e os objetos que todo documento novo deve ter.
2.  Para marcar onde as pessoas digitam ou soltam as suas imagens, selecione uma caixa de texto, uma forma ou uma imagem e ligue *Marcador de posição* na sua aba. Um clique num marcador de posição de texto seleciona todo o seu texto, e digitar o substitui.
3.  Escolha *Menu principal › Salvar como Modelo*. Adicione-o a *Meus Modelos*, onde o seletor de modelos o mostra, ou salve-o como arquivo `.ott` para compartilhar.

No seletor de modelos, o menu de um modelo seu o renomeia ou o apaga. Nas Preferências, *Para Novos Documentos* pode começar todo documento novo por ele.

## Idiomas e acessibilidade

Escrever em qualquer idioma, e usar o Desk Writer com um leitor de tela ou só com o teclado.

### Idioma e região

*Menu principal › Idioma e Região* define o idioma e a região do documento, que decidem como se escrevem datas, horas, números e valores. Um exemplo mostra o resultado antes de *Concluir*. Escolha primeiro o idioma: as regiões dele aparecem logo abaixo, e *Outras regiões* tem o resto do mundo por continente. Com *Sistema*, o documento segue o sistema de quem o abre. O *Idioma* do texto, na aba Estilo, define o dicionário que o verifica. A interface do Desk Writer está traduzida para 40 idiomas e segue o idioma do seu desktop.

### Da direita para a esquerda

Para árabe, hebraico, persa e outros idiomas escritos da direita para a esquerda, selecione os parágrafos e pressione *Da direita para a esquerda*, ao lado dos alinhamentos. As listas passam a ter os marcadores à direita, e as setas andam no sentido da leitura. Uma tabela cuja primeira coluna fica à direita se define com *Da direita para a esquerda* na sua aba Tabela. Nesses idiomas a própria janela fica espelhada.

### Texto vertical, guias fonéticos e marcas de ênfase

Para chinês, japonês e coreano escritos em colunas, ligue *Texto vertical* na aba Documento: as linhas correm de cima para baixo e da direita da página para a esquerda. Para mostrar acima de uma palavra como ela se lê, selecione-a e escolha *Guia fonético* no menu de contexto. O Desk põe sobre a palavra a primeira leitura que sugere, em hiragana, katakana, letras latinas ou zhuyin. Clique em outra ou digite a sua. *Remover guia fonético* a tira. Para uma só caixa de texto ou forma, selecione-a e ligue *Texto vertical* na aba Texto. *Marcas de ênfase*, na aba Estilo, põe um ponto, um gergelim ou um círculo junto a cada caractere.

### Leitor de tela e teclado

O Desk Writer funciona com o Orca, o leitor de tela do GNOME. O Orca lê o texto, as células das tabelas e os objetos selecionados com as suas descrições, e anuncia os comentários e as alterações controladas com os seus autores quando o cursor entra neles. Todo controle da janela tem nome.

Todo comando pode ser alcançado pelo teclado: <kbd>F10</kbd> abre o Menu principal, <kbd>Ctrl</kbd>+<kbd>/</kbd> busca os comandos, <kbd>Shift</kbd>+<kbd>F10</kbd> abre o menu do texto ou do objeto, e <kbd>Ctrl</kbd>+<kbd>?</kbd> lista os atalhos.

## Atalhos de teclado

As teclas das tarefas mais comuns. O Desk Writer segue os atalhos do GNOME onde eles diferem dos do iWork.

| Teclas | Ação |
|---|---|
| <kbd>Ctrl</kbd>+<kbd>N</kbd>                                                             | Novo documento                            |
| <kbd>Ctrl</kbd>+<kbd>O</kbd>                                                             | Abrir um documento                        |
| <kbd>Ctrl</kbd>+<kbd>S</kbd>                                                             | Salvar, e guardar uma versão              |
| <kbd>Ctrl</kbd>+<kbd>P</kbd>                                                             | Imprimir                                  |
| <kbd>Ctrl</kbd>+<kbd>W</kbd>                                                             | Fechar o documento                        |
| <kbd>Ctrl</kbd>+<kbd>Z</kbd> / <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Z</kbd> | Desfazer e refazer, com o nome da mudança |
| <kbd>Ctrl</kbd>+<kbd>B</kbd> <kbd>I</kbd> <kbd>U</kbd>                           | Negrito, itálico, sublinhado              |
| <kbd>Ctrl</kbd>+<kbd>1</kbd> … <kbd>8</kbd>                                          | Aplicar o estilo da tecla                 |
| <kbd>Ctrl</kbd>+<kbd>&gt;</kbd> / <kbd>Ctrl</kbd>+<kbd>&lt;</kbd> | Aumentar ou diminuir o texto |
| <kbd>Ctrl</kbd>+<kbd>[</kbd> / <kbd>Ctrl</kbd>+<kbd>]</kbd> | Diminuir ou aumentar o recuo |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>+</kbd> / <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>-</kbd> | Sobrescrito e subscrito |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>[</kbd> / <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>]</kbd> | Apertar ou afrouxar o espaço entre as letras |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>&#124;</kbd> | Justificar o parágrafo |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Espaço</kbd> | Espaço que não separa a linha |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>C</kbd> / <kbd>V</kbd>                       | Copiar e colar um estilo                  |
| <kbd>Ctrl</kbd>+<kbd>F</kbd> / <kbd>Ctrl</kbd>+<kbd>H</kbd>                      | Buscar, e substituir                      |
| <kbd>Ctrl</kbd>+<kbd>G</kbd>                                                             | Buscar o próximo                          |
| <kbd>Ctrl</kbd>+<kbd>;</kbd>                                                             | Próxima palavra com erro                  |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>K</kbd>                                        | Adicionar um comentário                   |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>H</kbd>                                        | Realce                                    |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>P</kbd>                                          | Escolher uma imagem, um filme ou um som   |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>Alt</kbd>+<kbd>P</kbd>                         | Desenhar com a caneta                     |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>E</kbd>                                          | Inserir uma equação                       |
| <kbd>Ctrl</kbd>+<kbd>.</kbd>                                                             | Emojis e caracteres especiais             |
| <kbd>Shift</kbd>+<kbd>Enter</kbd>                                                        | Quebra de linha                           |
| <kbd>Ctrl</kbd>+<kbd>Enter</kbd>                                                         | Quebra de página                          |
| <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>I</kbd>                                          | Mostrar ou ocultar o Inspetor             |
| <kbd>F9</kbd>                                                                                | Mostrar ou ocultar a barra lateral        |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd>                                        | Mostrar os estilos na barra lateral       |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>R</kbd>                                        | Visualização de Tela                      |
| <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>I</kbd>                                        | Mostrar os invisíveis                     |
| <kbd>F11</kbd>                                                                               | Tela cheia                                |
| <kbd>Ctrl</kbd>+<kbd>/</kbd>                                                             | Buscar os comandos                        |
| <kbd>Ctrl</kbd>+<kbd>?</kbd>                                                             | Todos os atalhos de teclado               |
| <kbd>F1</kbd>                                                                                | Ajuda                                     |

[Voltar ao início da wiki](Inicio.md)
