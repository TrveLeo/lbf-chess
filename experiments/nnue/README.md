# NNUE: uma rede neural pequena avalia melhor que as nossas tabelas?

## Hipótese

Hoje a engine julga uma posição somando valores escolhidos à mão: quanto vale cada peça e quanto vale a casa em que ela está. Essa conta não vê relações entre peças, como um rei sem defesa ou um peão sem ninguém na frente.

Uma rede neural pode aprender essas relações com exemplos. A ideia é ensiná-la a dar, de relance, a nota que a engine só encontra depois de pensar. Com notas melhores no fim de cada linha calculada, a engine joga melhor.

O risco é o custo. Em um protótipo, a rede levou 77 ns por posição, o que deixaria a engine cerca de 13% mais lenta. Estimamos que isso custe uns 21 Elo: a rede precisa ganhar mais do que isso só para empatar.

## O que muda

NNUE quer dizer *efficiently updatable neural network*, rede neural que se atualiza com pouco trabalho: quando uma peça se move, só a parte da conta ligada a ela é refeita. A técnica é conhecida. A rede, os dados e o programa de treino são nossos.

| Parte | Escolha |
|---|---|
| Entrada | 768 sinais: tipo de peça, cor e casa |
| Pontos de vista | Dois: o de quem joga e o do adversário |
| Camada do meio | 128 neurônios por ponto de vista. Cada valor é limitado entre 0 e 1 e elevado ao quadrado |
| Saída | Um número: a nota da posição |
| Tamanho | 98.689 números aprendidos |

Na engine, a rede é a opção `NNUE`. Com ela desligada, o `bench` deve ser 385.200, igual ao da 1.2.0. A busca não muda.

## Dados

Só partidas da LBF Chess contra ela mesma, sem notas de outra engine nem partidas de terceiros.

| Item | Valor |
|---|---|
| Partidas | 140.000, cerca de 10 milhões de posições úteis |
| Quem joga | Versão 1.2.0 dos dois lados |
| Esforço | 20.000 posições visitadas por lance, uns 5,7 meios-lances de distância |
| Começo | 8 meios-lances sorteados. Se um lado já sai com mais de 3 peões de vantagem, sorteia de novo |
| Fim antecipado | Vitória quando a nota passa de 15 peões por 6 meios-lances seguidos ou quando há mate forçado |
| Fora do treino | Posições em xeque, com captura ou promoção como melhor lance, ou com mate forçado. Nelas, calcular importa mais que julgar |
| Guardado | A posição, a nota da busca e o resultado da partida |
| Semente | 101 |

Para repetir, com o código do commit `fd9c6bb` (a mesma semente gera os mesmos dados em qualquer computador):

```
cargo run --release --example selfplay -- matches/nnue-dados-1 140000 101
```

## Treino

O programa de treino é escrito em Rust, sem biblioteca de IA.

- **O que a rede aprende:** uma mistura de 70% da nota da busca e 30% do resultado da partida. As duas viram um número de 0 (derrota) a 1 (vitória). A curva que converte a nota é ajustada aos resultados das partidas de treino, uma vez, antes do treino.
- **Partidas separadas:** 5% delas, as de número múltiplo de 20, nunca entram no treino. A divisão é por partida porque posições da mesma partida são parecidas demais.
- **Método:** Adam, em grupos de 16.384 posições. A taxa de aprendizado e a duração do treino são escolhidas pelo erro nas partidas separadas, nunca por partidas contra outra versão.
- **Conferência da matemática:** os gradientes são comparados com uma medida direta, e um treino pequeno é repetido no PyTorch.

## Antes das partidas

Três verificações, nesta ordem:

1. **Mesma nota:** a engine e o programa de treino dão a mesma nota às mesmas posições.
2. **Prevê melhor:** nas partidas separadas, o erro médio da rede é menor que o da avaliação atual, com a mesma mistura como resposta certa. O intervalo de 95% da diferença, calculado por partida, não pode incluir o 0.
3. **Sem defeito:** cerca de 200 partidas rápidas, sem travamento nem lance ilegal. Elas não dizem nada sobre força.

Se a primeira ou a terceira falhar, há um defeito: corrigimos e repetimos. Se a segunda falhar, a rede conta como reprovada, sem partidas.

### Primeira geração

Escrito depois do treino e antes do teste de força.

**Dados.** As 140.000 partidas levaram 8,2 horas e deram 10.046.478 posições; 501.868 delas são das partidas separadas. As brancas venceram 41% das partidas, as pretas 33%, e 26% empataram.

**Escolha do treino.** Seis combinações, comparadas pelo erro nas partidas separadas. "Volta" é uma passada por todas as posições de treino.

| Taxa de aprendizado | Voltas | Erro |
|---|---|---|
| 0,0005 | 16 | 0,01429 |
| 0,001 | 8 | 0,01425 |
| **0,001** | **16** | **0,01422** |
| 0,001 | 32 | 0,01430 |
| 0,002 | 16 | 0,01424 |
| 0,004 | 16 | 0,01437 |

As diferenças são pequenas: a escolha pesa pouco. A taxa cai ao longo do treino até 1% do valor inicial. Para repetir:

```
cargo run --release --example train -- matches/nnue-dados-1 matches/nnue-geracao-1 16 0.001 1
```

**Verificações:**

1. **Mesma nota: passou, a menos do arredondamento.** A engine usa números inteiros. A nota dela difere da nota do treino em 0,017 peão, em média, e no máximo em 0,065. O erro nas partidas separadas não muda.
2. **Prevê melhor: passou.** O erro da rede é 0,01422, contra 0,01693 da avaliação atual: 16% menor. A diferença é de 0,00271 (intervalo de 95%: 0,00255 a 0,00287). A avaliação atual teve a própria conversão ajustada, para a comparação ser justa.
3. **Sem defeito: passou.** Em 200 partidas rápidas, nenhuma terminou por travamento, lance ilegal ou tempo.

A matemática do treino também foi conferida: os gradientes batem com a medida direta, e o PyTorch chega aos mesmos erros a partir dos mesmos pesos iniciais.

**Custo.** Em 100 posições de meio de jogo, a engine com a rede visita 21% menos posições por segundo, mais que os 13% previstos no protótipo.

### Segunda geração

Escrito antes de gerar os dados. A receita é a mesma da primeira, com estas diferenças:

- **Quem joga:** a versão 1.3.2, que já usa a primeira rede, dos dois lados. A semente é 102.
- **Quantidade e esforço:** 700.000 partidas, com 5.000 posições visitadas por lance. Pelo ritmo medido, uns 57 milhões de posições úteis em cerca de 12 horas, a uns 4 meios-lances de distância.
- **Treino:** começa do zero. São treinadas duas redes: uma só com as partidas novas e outra com as novas e as da primeira geração. Taxa de aprendizado e duração são escolhidas de novo, do mesmo jeito.
- **Qual das duas segue:** a que fizer mais pontos em 1.000 partidas rápidas entre elas (1 segundo por lado mais 0,01 por lance). Em caso de empate, a que usa só as partidas novas. Só a escolhida joga o teste de força.
- **Prevê melhor:** a comparação passa a ser com a primeira rede, a avaliação atual da engine, nas partidas separadas da nova coleta.
- **Teste de força:** contra a versão 1.3.2.

```
git checkout e594856
cargo run --release --example selfplay -- matches/nnue-dados-2 700000 102
```

**Mudança em 28 de dezembro de 2026, antes de qualquer treino.** O plano original usava a versão 1.3.0. A coleta começou e foi interrompida com 3.500 das 140.000 partidas, quando apareceram dois defeitos: a engine empatava partidas ganhas [por repetição](../repeticao/) e [contra um rei sozinho](../rei-sozinho/). Nos dados, essas partidas ensinariam que uma posição ganha é empate. A versão 1.3.2 corrige os dois. As 3.500 partidas foram descartadas, sem treinar com elas, e a coleta recomeça do zero.

**Segunda mudança, no mesmo dia, antes de jogar qualquer partida da nova coleta.** O plano era repetir as 140.000 partidas com 20.000 posições por lance e treinar só com elas. Mudou por dois resultados de outros projetos:

- **Mais partidas, pensando menos.** Com o mesmo custo de máquina, [um teste](https://github.com/LupeHiguera/ChessSI/blob/main/docs/research/label-depth-2026-11-25/README.md) obteve uma rede 70 a 85 Elo mais forte com 5.000 posições por lance do que com 20.000. A rede era seis vezes maior que a nossa, e os dados, de 100 a 400 milhões de posições. Não sabemos se vale no nosso tamanho.
- **Dados antigos junto com os novos.** Em [outra engine](https://github.com/cosmobobak/viridithas/blob/master/notes/networkhistory.txt), treinar só com partidas novas piorou a rede, e somá-las às antigas melhorou. Aqui há um motivo contra: as partidas da primeira geração vêm da versão 1.2.0, que ainda tinha o defeito das repetições. Por isso as duas opções são treinadas e comparadas.

Como a quantidade, o esforço e o professor mudam juntos, um ganho não dirá qual dos três foi a causa.

**Terceira mudança, no mesmo dia, antes de treinar com qualquer partida da nova coleta.** A verificação "prevê melhor" favorecia a rede nova. Comparada com ela mesma, a primeira rede parecia melhor: vantagem de 0,00036 (intervalo de 95%: 0,00031 a 0,00042), quando o certo é zero. Uma segunda rede igual à primeira poderia passar.

A causa era a conversão da nota da avaliação atual em um número de 0 a 1. Ela era ajustada só aos resultados das partidas, mas o erro é medido contra a mistura de 70% da nota e 30% do resultado. Agora é ajustada à mesma mistura. A vantagem da rede sobre ela mesma caiu para 0,000008 (0,000005 a 0,000011). Não chega a zero, então uma diferença desse tamanho não indica melhora.

O treino não muda: o mesmo comando gera a mesma primeira rede. A vantagem dela sobre a avaliação antiga, de 0,00271, foi medida com a conversão anterior e não foi recalculada. Ela é mais de sete vezes maior que o desvio encontrado aqui.

Esperamos um ganho bem menor que o da primeira. As partidas são melhores, mas a rede tem o mesmo tamanho e já aprendeu o mais fácil.

#### Treino e escolha

Escrito depois do treino e antes do teste de força.

**Dados.** As 700.000 partidas levaram 12,9 horas e deram 56.282.227 posições; 2.816.861 delas são das partidas separadas. As brancas venceram 48% das partidas, as pretas 38%, e 14% empataram. Das posições separadas, 4,1% aparecem também no treino (1,4% na primeira geração), o que deixa o erro medido um pouco otimista.

**Escolha do treino.** As seis combinações da primeira geração e uma sétima, a última da tabela, acrescentada porque mais voltas e taxa maior tinham ajudado. O erro é medido nas partidas separadas da nova coleta. As duas colunas não se comparam entre si: a conversão da nota, e com ela a resposta certa, muda um pouco com os dados de treino.

| Taxa de aprendizado | Voltas | Erro, só dados novos | Erro, novos e da primeira geração |
|---|---|---|---|
| 0,0005 | 16 | 0,01472 | 0,01459 |
| 0,001 | 8 | 0,01472 | 0,01457 |
| 0,001 | 16 | 0,01463 | 0,01449 |
| 0,001 | 32 | 0,01455 | 0,01441 |
| 0,002 | 16 | 0,01452 | 0,01438 |
| 0,004 | 16 | 0,01455 | 0,01438 |
| **0,002** | **32** | **0,01449** | **0,01434** |

**Qual das duas segue.** A treinada com os dados das duas gerações: fez 511 pontos, contra 489 da outra, em 1.000 partidas rápidas (404 vitórias, 214 empates e 382 derrotas). A diferença de 8 Elo tem margem de 18 para cada lado: escolhe a rede, mas não prova que ela é melhor. O computador saiu da tomada depois de 248 partidas, o que afeta as duas do mesmo jeito. Para repetir o treino:

```
cargo run --release --example train -- matches/nnue-dados-2 matches/nnue-dados-1 matches/nnue-geracao-2 32 0.002 1
```

**Verificações da rede escolhida:**

1. **Mesma nota: passou, a menos do arredondamento.** A nota da engine difere da nota do treino em 0,007 peão, em média, e no máximo em 0,045.
2. **Prevê melhor: passou.** O erro é 0,01434, contra 0,01604 da primeira rede: 11% menor. A diferença é de 0,00170 (intervalo de 95%: 0,00165 a 0,00175).
3. **Sem defeito: passou.** Nenhuma das 1.000 partidas rápidas terminou por travamento, lance ilegal ou tempo.

### Terceira geração

Escrito antes de gerar os dados. É a última. A receita é a mesma da segunda, com estas diferenças:

- **Quem joga:** a versão 1.4.0, que usa a segunda rede, dos dois lados. A semente é 103.
- **Quantidade e esforço:** os mesmos da segunda, 700.000 partidas com 5.000 posições visitadas por lance. Pelo ritmo medido em 1.000 partidas, uns 55 milhões de posições úteis em cerca de 11 horas.
- **Treino:** começa do zero. São treinadas duas redes: uma só com as partidas novas e outra com as novas e as da segunda geração. As da primeira ficam de fora: vêm da versão 1.2.0, muito mais fraca, e seriam menos de um décimo do total.
- **Taxa de aprendizado e duração:** três combinações, em torno da que venceu na segunda: 0,002 com 16 e com 32 voltas, e 0,004 com 32. Vale o menor erro nas partidas separadas da nova coleta. Não haverá acréscimos.
- **Qual das duas segue:** a que fizer mais pontos em 1.000 partidas rápidas entre elas (1 segundo por lado mais 0,01 por lance). Em caso de empate, a que usa só as partidas novas.
- **Prevê melhor:** a comparação é com a segunda rede, nas partidas separadas da nova coleta. O limite de baixo do intervalo precisa passar de 0,00002, porque uma rede comparada com ela mesma já mostrou vantagem de até 0,00001.
- **Teste de força:** contra a versão 1.4.0.

```
git checkout v1.4.0
cargo run --release --example selfplay -- matches/nnue-dados-3 700000 103
```

Esperamos um ganho menor que o da segunda. Desta vez não mudam a quantidade de partidas nem o esforço, só a engine que joga, e a rede continua do mesmo tamanho. Dissemos o mesmo da segunda e erramos por muito, então a previsão vale pouco.

#### Treino e escolha

Escrito depois do treino e antes do teste de força.

**Dados.** As 700.000 partidas levaram 12,1 horas e deram 55.496.986 posições; 2.781.321 delas são das partidas separadas. As brancas venceram 49% das partidas, as pretas 36%, e 15% empataram. Das posições separadas, 4,7% aparecem também no treino, o que deixa o erro medido um pouco otimista.

**Escolha do treino.** O erro é medido nas partidas separadas da nova coleta. Como antes, as duas colunas não se comparam entre si.

| Taxa de aprendizado | Voltas | Erro, só dados novos | Erro, novos e da segunda geração |
|---|---|---|---|
| 0,002 | 16 | 0,01459 | 0,01419 |
| 0,002 | 32 | **0,01451** | 0,01412 |
| 0,004 | 32 | 0,01457 | **0,01410** |

**Qual das duas segue.** A treinada com os dados das duas gerações: fez 527,5 pontos, contra 472,5 da outra, em 1.000 partidas rápidas (413 vitórias, 229 empates e 358 derrotas). A diferença é de 19 Elo (intervalo de 95%: 1 a 37). Para repetir o treino:

```
cargo run --release --example train -- matches/nnue-dados-3 matches/nnue-dados-2 matches/nnue-geracao-3 32 0.004 1
```

**Verificações da rede escolhida:**

1. **Mesma nota: passou, a menos do arredondamento.** A nota da engine difere da nota do treino em 0,010 peão, em média, e no máximo em 0,064.
2. **Prevê melhor: passou.** O erro é 0,01410, contra 0,01459 da segunda rede: 3,4% menor. A diferença é de 0,00050 (intervalo de 95%: 0,00046 a 0,00053), acima do mínimo de 0,00002.
3. **Sem defeito: passou.** Nenhuma das 1.000 partidas rápidas terminou por travamento, lance ilegal ou tempo.

## Regra de decisão

Teste SPRT contra a versão anterior, com o mesmo tempo para os dois lados: 0 contra +10 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas, 5 segundos por lado mais 0,05 por lance.

- **Funcionou:** o teste aceitou +10 Elo. A rede entra na engine, e a primeira aprovada vira a versão 1.3.
- **Não funcionou:** o teste aceitou 0 Elo, ou seja, não há evidência do ganho mínimo procurado.
- **Inconclusivo:** chegou ao limite sem decidir. A rede não entra.

Se alguma partida terminar por travamento, lance ilegal ou tempo, o resultado não vale: corrigimos o defeito e repetimos.

## Quando parar

São no máximo três gerações. Cada rede aprovada joga as partidas que ensinam a seguinte, com a mesma receita e outra semente.

- **Se a primeira não passar:** uma única revisão, escrita aqui antes de ser testada. Se ela também não passar, o experimento termina, e o resultado negativo é publicado.
- **Se a segunda ou a terceira não passar:** o experimento termina com a última rede aprovada.
- **No fim:** a melhor rede enfrenta a versão 1.0, para medir o caminho todo. Essa medida não muda a decisão.

Os detalhes dessa medida foram escritos depois do teste da terceira rede e antes de jogá-la: 1.000 partidas, sem parar antes, com 5 segundos por lado mais 0,05 por lance, as mesmas aberturas e semente 12. Se a versão 1.0 fizer menos de 1% dos pontos, publicamos só o placar, porque a conta de Elo deixa de ser confiável.

Usar notas do Stockfish seria outro experimento, com registro próprio.

## Resultado

### Primeira geração

**Funcionou.** O teste aceitou +10 Elo depois de 208 partidas, em 10 minutos. Pela regra acima, a rede entra na engine, na versão 1.3.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 158 | 30 | 20 | +278 (232 a 334) |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](elo.png)

![Evidência acumulada no teste SPRT](sprt.png)

Os dados completos estão em [result.json](result.json).

### Segunda geração

**Funcionou.** O teste aceitou +10 Elo depois de 208 partidas, em 11 minutos. Pela regra acima, a rede entra na engine, na versão 1.4.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 159 | 26 | 23 | +272 (223 a 331) |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](geracao-2/elo.png)

![Evidência acumulada no teste SPRT](geracao-2/sprt.png)

Os dados completos estão em [geracao-2/result.json](geracao-2/result.json).

**O ganho foi muito maior que o esperado**, e por isso foi conferido por outro caminho, depois do teste: 200 partidas sem relógio, com as duas versões calculando sempre 6 meios-lances. A segunda rede fez 167 vitórias, 14 empates e 19 derrotas contra a 1.3.2. O ganho, portanto, não vem da velocidade nem do relógio. Essa conferência não faz parte da decisão.

Como na primeira geração, a engine com a rede nova enxerga um pouco menos longe (7,86 meios-lances por jogada, contra 8,07) e joga melhor. Mudaram juntos a quantidade de dados, o esforço por lance, a engine que jogou as partidas e a receita do treino, então não sabemos quanto veio de cada um.

### Terceira geração

**Funcionou.** O teste aceitou +10 Elo depois de 268 partidas, em 15 minutos. Pela regra acima, a rede entra na engine, na versão 1.5.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 142 | 59 | 67 | +100 (66 a 136) |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](geracao-3/elo.png)

![Evidência acumulada no teste SPRT](geracao-3/sprt.png)

Os dados completos estão em [geracao-3/result.json](geracao-3/result.json).

**O ganho foi menor que o da segunda, como esperado.** A engine com a rede nova olhou 7,99 meios-lances à frente por jogada, contra 8,10 da 1.4.0: mais uma vez, enxerga um pouco menos longe e joga melhor. Desta vez, a quantidade de partidas novas e o esforço por lance foram os mesmos. Mudaram a engine que jogou, o total de posições do treino (106 milhões, contra 63 milhões) e a taxa de aprendizado, então não sabemos quanto veio de cada um.

### O caminho todo

**A engine com a terceira rede está cerca de 705 Elo acima da versão 1.0** (intervalo de 95%: 650 a 784), neste ritmo de jogo. Foram 1.000 partidas diretas, em 43 minutos:

| Vitórias | Empates | Derrotas | Pontos |
|---|---|---|---|
| 970 | 26 | 4 | 98,3% |

Nenhuma partida terminou por travamento, lance ilegal ou tempo. A 1.0 fez 1,7% dos pontos, acima do limite de 1% que tínhamos fixado para publicar o Elo.

O número inclui tudo o que entrou desde a 1.0, não só as redes. Ele é menor que a soma dos ganhos de cada versão, 885, o que confirma que eles não podem ser somados. Com um placar tão desigual, poucos pontos a mais ou a menos mudam bastante a conta.

O experimento termina aqui: eram no máximo três gerações, e as três passaram.

## Por quê

**A engine enxerga menos longe e joga muito melhor.** Nas partidas da primeira geração, com o mesmo tempo, a engine com a rede olhou 7,39 meios-lances à frente por jogada, em média, contra 7,99 do adversário. A conta usa os 40 primeiros lances de cada lado, sem os de abertura nem as buscas que acharam mate.

Nos experimentos anteriores, o ganho veio de calcular mais longe. Aqui, veio de julgar melhor o que se calcula, como dizia a hipótese: o ganho cobriu com folga o custo da rede.

## Limites

- O teste para assim que decide, então a estimativa de Elo tende a exagerar um pouco. Com 208 ou 268 partidas, a margem é larga.
- A avaliação anterior era simples, com valores escolhidos à mão. Contra uma avaliação mais elaborada, o ganho seria menor.
- As duas engines vêm da mesma família: a rede aprendeu com partidas da adversária. Contra engines diferentes, o ganho pode ser outro.
- O +278 é contra a versão 1.2, o +272, contra a 1.3.2, e o +100, contra a 1.4.0. Eles não podem ser somados entre si nem aos ganhos anteriores para comparar com a 1.0: para isso serve o teste direto, em "O caminho todo".
- A rede ainda erra. Em uma posição de uma partida contra o autor do projeto (`r4k1r/pppq1ppp/2nb4/1B1p2B1/3P2n1/2P4P/PP3PP1/RN1QR1K1 b - - 0 12`), a primeira rede escolhe 12...Bh2+, como a versão 1.2, quando o certo é 12...Nxf2. A segunda acerta esse lance em 5 segundos.
- O resultado vale para a LBF Chess neste ritmo de jogo.
