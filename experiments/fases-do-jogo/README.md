# Em que fase do jogo a LBF Chess mais perde para o Stockfish?

## Pergunta

Em 10 partidas contra o Stockfish 19 completo, com aberturas sorteadas, a versão 1.3.0 fez meio ponto. Aqui, as partidas começam em pontos escolhidos, para ver onde a diferença aparece: na partida inteira, em finais iguais ou em finais em que um lado tem vantagem.

É um experimento pequeno e exploratório. Ele descreve o que acontece; não mede Elo nem decide nada sobre a engine.

## Condições

Três confrontos de 10 partidas. Em cada um, 5 posições, cada uma jogada duas vezes, com as cores trocadas.

| Item | Valor |
|---|---|
| Engines | LBF Chess 1.3.0 e Stockfish 19, sem limite de força |
| Tempo | 60 segundos por lado, mais 0,6 por lance |
| Recursos | 1 thread e 16 MB para cada uma, sem tabelas de finais |

As notas abaixo são do Stockfish, em peões, com 6 segundos por posição. Acima de 0, as brancas estão melhores.

**1. [Aberturas conhecidas](aberturas.pgn)**

| Abertura | Estilo | Nota |
|---|---|---|
| Italiana | Manobras lentas | +0,3 |
| Siciliana Najdorf | Tática, ataques dos dois lados | +0,3 |
| Francesa Winawer | Estruturas assimétricas | +0,5 |
| Gambito da Dama | Posicional | +0,1 |
| Índia do Rei | Centro fechado, ataques em alas opostas | +0,5 |

**2. [Finais equilibrados](finais-equilibrados.pgn)**

| Final | Nota |
|---|---|
| Torres | 0,0 |
| Cavalos | −0,1 |
| Bispos de cores opostas | −0,1 |
| Bispo contra cavalo | −0,1 |
| Damas | 0,0 |

**3. [Finais com vantagem das brancas](finais-com-vantagem.pgn)**

| Final | Nota | Previsão do Stockfish |
|---|---|---|
| Bispos de cores opostas, dois peões a mais | +0,6 | Deve empatar |
| Torre e bispo contra torre e cavalo, um peão a mais | +1,1 | Vitória provável |
| Cavalo contra bispo mau | +2,0 | Vitória |
| Damas, um peão a mais | +2,7 | Vitória |
| Torres, um peão a mais | +3,6 | Vitória |

## Hipótese

- **Aberturas:** o Stockfish vence quase todas.
- **Finais equilibrados:** a LBF empata várias. Há menos peças, e menos chances de errar.
- **Finais com vantagem:** de brancas, a LBF ganha parte dos finais que deveria ganhar; de pretas, perde quase todos.

## Regra de parada

São 30 partidas, sem repetir nenhuma, e todas contam. Se alguma terminar por travamento, lance ilegal ou tempo, isso é informado.

Para repetir cada confronto, trocando o arquivo de posições:

```
tools/run_match.py --new LBF --base STOCKFISH --games 10 --tc 60+0.6 --seed 1 --cpus 0,2,4,6 --openings experiments/fases-do-jogo/aberturas.pgn --out matches/fases-aberturas
```

## Resultado

| Confronto | Vitórias | Empates | Derrotas | Pontos da LBF |
|---|---|---|---|---|
| Aberturas conhecidas | 0 | 0 | 10 | 0 de 10 |
| Finais equilibrados | 0 | 4 | 6 | 2 de 10 |
| Finais com vantagem das brancas | 0 | 4 | 6 | 2 de 10 |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

**Aberturas.** Dez derrotas por mate. Entre os lances 14 e 26, o Stockfish já se via 3 peões à frente, em todos os estilos.

**Finais equilibrados.**

| Final | LBF de brancas | LBF de pretas |
|---|---|---|
| Torres | Empate | Empate |
| Damas | Empate | Empate |
| Cavalos | Derrota | Derrota |
| Bispos de cores opostas | Derrota | Derrota |
| Bispo contra cavalo | Derrota | Derrota |

**Finais com vantagem das brancas.**

| Final | LBF de brancas | LBF de pretas |
|---|---|---|
| Bispos de cores opostas, dois peões a mais | Empate | Derrota |
| Torre e bispo contra torre e cavalo | Derrota | Derrota |
| Cavalo contra bispo mau | Empate | Derrota |
| Damas, um peão a mais | Empate | Derrota |
| Torres, um peão a mais | Empate | Derrota |

## O que se vê

- **A hipótese acertou em parte.** O Stockfish venceu todas as aberturas, e a LBF empatou 4 dos 10 finais equilibrados. Mas ela não ganhou nenhum final com vantagem, e esperávamos que ganhasse alguns.
- **Com torres e damas, ela segura; com peças menores, não.** Foram 4 empates em 4 no primeiro caso e 6 derrotas em 6 no segundo.
- **Ela deixa a vantagem escapar cedo.** Nos finais de damas e de cavalo contra bispo mau, o Stockfish já via empate poucos lances depois do começo, enquanto a LBF ainda se achava 1 peão melhor.

### Um defeito encontrado: a repetição escondida

No final de torres com um peão a mais, a LBF estava ganhando (+5 na conta do Stockfish) e deixou a posição se repetir três vezes. No lance 48, ela jogou 48.Kc6 e se dava +4,2, mas a resposta do adversário completava a terceira repetição, e a partida acabou empatada.

A causa é a tabela de transposição, a memória de posições já analisadas. Ela guarda a nota da posição, mas não quantas vezes a posição já apareceu na partida. A engine leu a nota antiga e não viu o empate. Na mesma situação com a memória vazia, ela escolhe 48.Kc7 e continua ganhando.

O defeito custou meio ponto aqui e pode ter custado em outras partidas. Corrigir muda a engine, então será um passo à parte, com teste próprio.

## Repetição com a versão 1.4.0

Em 29 de dezembro de 2026, as mesmas 30 partidas foram jogadas pela versão 1.4.0, nas mesmas condições. Entre as duas versões entraram a correção das [repetições](../repeticao/), a regra de [mate em rei sozinho](../rei-sozinho/) e a [segunda rede](../nnue/).

| Confronto | Vitórias | Empates | Derrotas | Pontos da 1.4.0 | Pontos da 1.3.0 |
|---|---|---|---|---|---|
| Aberturas conhecidas | 0 | 0 | 10 | 0 de 10 | 0 de 10 |
| Finais equilibrados | 0 | 3 | 7 | 1,5 de 10 | 2 de 10 |
| Finais com vantagem das brancas | 1 | 2 | 7 | 2 de 10 | 2 de 10 |

Nenhuma partida terminou por travamento, lance ilegal ou tempo. O que mudou em cada final, da 1.3.0 para a 1.4.0:

| Final | LBF de brancas | LBF de pretas |
|---|---|---|
| Torres | Empate, igual | De empate para derrota |
| Damas | De empate para derrota | De empate para derrota |
| Cavalos | Derrota, igual | De derrota para empate |
| Bispos de cores opostas | Derrota, igual | De derrota para empate |
| Bispo contra cavalo | Derrota, igual | Derrota, igual |
| Bispos de cores opostas, dois peões a mais | Empate, igual | Derrota, igual |
| Torre e bispo contra torre e cavalo | Derrota, igual | Derrota, igual |
| Cavalo contra bispo mau | De empate para derrota | Derrota, igual |
| Damas, um peão a mais | Empate, igual | Derrota, igual |
| Torres, um peão a mais | De empate para vitória | Derrota, igual |

- **O placar não mudou:** 3,5 pontos contra 4, em 30 partidas, é uma diferença que o acaso explica. A 1.4.0 é bem mais forte que a versão anterior a ela, mas o Stockfish está tão acima que este confronto quase não mostra isso.
- **A vitória veio no final de torres com um peão a mais**, o mesmo que a 1.3.0 deixou empatar pela repetição escondida.
- **A ideia de que ela segura finais de torres e damas não se confirmou:** dos quatro empates de antes, sobrou um.

## Limites

- São 10 partidas por confronto e só duas por posição. O quadro por tipo de final é uma pista, não uma conclusão.
- As posições foram escolhidas à mão. Outras do mesmo tipo podem dar outro resultado.
- As notas são do próprio Stockfish, com poucos segundos por posição.
- O resultado não mede a diferença de Elo entre as duas.
