# LBF Chess

[Português](#português) | [English](#english)

## Português

Engine de xadrez de código aberto, escrita do zero em Rust. Serve de laboratório: testamos uma técnica por vez, medimos o efeito em partidas e publicamos o resultado, seja positivo, negativo ou inconclusivo.

**Situação:** versão 1.7. A 1.0 é a engine-base que serve de referência, e cada versão seguinte recebe uma técnica aprovada nos experimentos:

| Versão | Técnica | Ganho sobre a anterior (intervalo de 95%) |
|---|---|---|
| 1.1 | [History](experiments/history/) | +116 Elo (79 a 155) |
| 1.2 | [LMR](experiments/lmr/) | +92 Elo (60 a 126) |
| 1.3 | [NNUE](experiments/nnue/) | +278 Elo (232 a 334) |
| 1.3.1 | [Correção das repetições](experiments/repeticao/) | +20 Elo (2 a 38) |
| 1.3.2 | [Mate em rei sozinho](experiments/rei-sozinho/) | +7 Elo (−6 a 19), sem ganho comprovado |
| 1.4 | [NNUE, segunda rede](experiments/nnue/) | +272 Elo (223 a 331) |
| 1.5 | [NNUE, terceira rede](experiments/nnue/) | +100 Elo (66 a 136) |
| 1.6 | [Lance nulo](experiments/lance-nulo/) | +88 Elo (57 a 121) |
| 1.7 | [PVS](experiments/pvs/) | +33 Elo (14 a 52) |

Os ganhos não podem ser somados. Em 1.000 partidas diretas, a 1.5 ficou +705 Elo acima da 1.0 (650 a 784).

O que a engine tem:

- Busca Alpha-Beta com aprofundamento iterativo e quiescência.
- Capturas promissoras primeiro e tabela de transposição.
- History: entre os lances que não são capturas, tenta antes os que mais funcionaram naquela busca.
- LMR: olha menos longe nos lances que parecem ruins e repete a busca completa se algum surpreender.
- Lance nulo: se a posição continua boa mesmo depois de dar a vez ao adversário, abandona aquele ramo. Com poucas peças, em que ter de jogar pode ser ruim (*zugzwang*), confere antes com lances de verdade; só com rei e peões, não usa.
- PVS (busca de variante principal): depois do primeiro lance, pergunta só se cada um dos outros o supera, e procura a nota exata apenas quando a resposta é sim.
- NNUE: uma rede neural pequena avalia as posições. Os dados são partidas da própria engine contra ela mesma, e o programa de treino também é nosso. Entrou na 1.3, no lugar de valores escolhidos à mão para cada peça e casa. A 1.5 traz a terceira rede, treinada com 1,4 milhão de partidas.
- Controle de tempo e protocolo UCI. Opções: `Hash`, em megabytes; `History`, `LMR`, `NNUE`, `Repetition`, `NullMove`, `PVS` e `LoneKing`, ligadas; e `Killers`, uma técnica testada que não entrou na versão, desligada. `Repetition` corrige um defeito que empatava partidas ganhas por repetição de posições. `LoneKing` usa uma regra própria para dar mate em um rei sozinho. Sem `PVS`, a engine joga como a 1.6; sem `NullMove` também, como a 1.5; sem `LoneKing`, `Repetition` e `NNUE` também, como a 1.2; sem `LMR` também, como a 1.1; e sem as sete, como a 1.0. As versões 1.3 a 1.4 usam as redes anteriores, que só estão no código delas.

Com o [Rust](https://rustup.rs) instalado:

```
cargo build --release
```

O programa fica em `target/release/lbf-chess`. Para jogar, adicione-o como engine UCI em um programa de xadrez. Outros comandos:

```
cargo run --release -- bench
cargo run --release -- perft 5
cargo test
```

`bench` busca posições fixas e informa quantas visitou. `perft 5` conta todas as sequências de 5 lances a partir da posição inicial (4.865.609). É assim que conferimos as regras.

Os experimentos, com o método e os resultados, ficam em [experiments](experiments/).

Licença: [MIT](LICENSE).

## English

An open-source chess engine written from scratch in Rust. It is a lab: we test one technique at a time, measure its effect in games and publish the result, whether positive, negative or inconclusive.

**Status:** version 1.7. Version 1.0 is the baseline, and each later version adds a technique that passed its experiment:

| Version | Technique | Gain over the previous one (95% interval) |
|---|---|---|
| 1.1 | [History](experiments/history/) | +116 Elo (79 to 155) |
| 1.2 | [LMR](experiments/lmr/) | +92 Elo (60 to 126) |
| 1.3 | [NNUE](experiments/nnue/) | +278 Elo (232 to 334) |
| 1.3.1 | [Repetition fix](experiments/repeticao/) | +20 Elo (2 to 38) |
| 1.3.2 | [Mating a lone king](experiments/rei-sozinho/) | +7 Elo (−6 to 19), no proven gain |
| 1.4 | [NNUE, second network](experiments/nnue/) | +272 Elo (223 to 331) |
| 1.5 | [NNUE, third network](experiments/nnue/) | +100 Elo (66 to 136) |
| 1.6 | [Null move](experiments/lance-nulo/) | +88 Elo (57 to 121) |
| 1.7 | [PVS](experiments/pvs/) | +33 Elo (14 to 52) |

The gains cannot be added up. In 1,000 direct games, 1.5 came out +705 Elo above 1.0 (650 to 784).

What the engine has:

- Alpha-beta search with iterative deepening and quiescence.
- Promising captures first and a transposition table.
- History: among moves that are not captures, try first those that worked most often in that search.
- LMR (late move reductions): look less far ahead after moves that seem bad, and repeat the full search if one surprises.
- Null move: if a position is still good after giving the turn away, drop that branch. With few pieces, when having to move can be bad (zugzwang), it first checks with real moves; with only king and pawns, it is not used.
- PVS (principal variation search): after the first move, ask only whether each of the others beats it, and look for the exact score only when the answer is yes.
- NNUE: a small neural network judges positions. Its data are games of the engine against itself, and the training program is ours too. It came in 1.3, replacing hand-picked values for each piece and square. Version 1.5 has the third network, trained on 1.4 million games.
- Time control and the UCI protocol. Options: `Hash`, in megabytes; `History`, `LMR`, `NNUE`, `Repetition`, `NullMove`, `PVS` and `LoneKing`, on; and `Killers`, a tested technique that did not make it into the version, off. `Repetition` fixes a defect that drew won games by repeating positions. `LoneKing` uses a rule of its own to mate a lone king. Without `PVS`, the engine plays like 1.6; without `NullMove` too, like 1.5; without `LoneKing`, `Repetition` and `NNUE` too, like 1.2; without `LMR` too, like 1.1; and without all seven, like 1.0. Versions 1.3 to 1.4 use the earlier networks, which are only in their own code.

With [Rust](https://rustup.rs) installed:

```
cargo build --release
```

The program is `target/release/lbf-chess`. To play, add it as a UCI engine in a chess program. Other commands:

```
cargo run --release -- bench
cargo run --release -- perft 5
cargo test
```

`bench` searches fixed positions and reports how many it visited. `perft 5` counts every sequence of 5 moves from the starting position (4,865,609). This is how we check the rules.

Experiments, with the method and the results, are in [experiments](experiments/) (in Portuguese).

License: [MIT](LICENSE).
