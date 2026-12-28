# LBF Chess

[Português](#português) | [English](#english)

## Português

Engine de xadrez de código aberto, escrita do zero em Rust. Serve de laboratório: testamos uma técnica por vez, medimos o efeito em partidas e publicamos o resultado, seja positivo, negativo ou inconclusivo.

**Situação:** versão 1.3.2. A 1.0 é a engine-base que serve de referência, e cada versão seguinte recebe uma técnica aprovada nos experimentos:

| Versão | Técnica | Ganho sobre a anterior (intervalo de 95%) |
|---|---|---|
| 1.1 | [History](experiments/history/) | +116 Elo (79 a 155) |
| 1.2 | [LMR](experiments/lmr/) | +92 Elo (60 a 126) |
| 1.3 | [NNUE](experiments/nnue/) | +278 Elo (232 a 334) |
| 1.3.1 | [Correção das repetições](experiments/repeticao/) | +20 Elo (2 a 38) |
| 1.3.2 | [Mate em rei sozinho](experiments/rei-sozinho/) | +7 Elo (−6 a 19), sem ganho comprovado |

O que a engine tem:

- Busca Alpha-Beta com aprofundamento iterativo e quiescência.
- Capturas promissoras primeiro e tabela de transposição.
- History: entre os lances que não são capturas, tenta antes os que mais funcionaram naquela busca.
- LMR: olha menos longe nos lances que parecem ruins e repete a busca completa se algum surpreender.
- NNUE: uma rede neural pequena avalia as posições. Os dados são partidas da própria engine contra ela mesma, e o programa de treino também é nosso. Novidade da 1.3; antes, a avaliação somava valores escolhidos à mão para cada peça e casa.
- Controle de tempo e protocolo UCI. Opções: `Hash`, em megabytes; `History`, `LMR`, `NNUE`, `Repetition` e `LoneKing`, ligadas; e `Killers`, uma técnica testada que não entrou na versão, desligada. `Repetition` corrige um defeito que empatava partidas ganhas por repetição de posições. `LoneKing` usa uma regra própria para dar mate em um rei sozinho. Sem `LoneKing`, a engine joga como a 1.3.1; sem `Repetition` também, como a 1.3.0; sem `NNUE` também, como a 1.2; sem `LMR` também, como a 1.1; e sem as cinco, como a 1.0.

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

**Status:** version 1.3.2. Version 1.0 is the baseline, and each later version adds a technique that passed its experiment:

| Version | Technique | Gain over the previous one (95% interval) |
|---|---|---|
| 1.1 | [History](experiments/history/) | +116 Elo (79 to 155) |
| 1.2 | [LMR](experiments/lmr/) | +92 Elo (60 to 126) |
| 1.3 | [NNUE](experiments/nnue/) | +278 Elo (232 to 334) |
| 1.3.1 | [Repetition fix](experiments/repeticao/) | +20 Elo (2 to 38) |
| 1.3.2 | [Mating a lone king](experiments/rei-sozinho/) | +7 Elo (−6 to 19), no proven gain |

What the engine has:

- Alpha-beta search with iterative deepening and quiescence.
- Promising captures first and a transposition table.
- History: among moves that are not captures, try first those that worked most often in that search.
- LMR (late move reductions): look less far ahead after moves that seem bad, and repeat the full search if one surprises.
- NNUE: a small neural network judges positions. Its data are games of the engine against itself, and the training program is ours too. New in 1.3; before, the evaluation added up hand-picked values for each piece and square.
- Time control and the UCI protocol. Options: `Hash`, in megabytes; `History`, `LMR`, `NNUE`, `Repetition` and `LoneKing`, on; and `Killers`, a tested technique that did not make it into the version, off. `Repetition` fixes a defect that drew won games by repeating positions. `LoneKing` uses a rule of its own to mate a lone king. Without `LoneKing`, the engine plays like 1.3.1; without `Repetition` too, like 1.3.0; without `NNUE` too, like 1.2; without `LMR` too, like 1.1; and without all five, like 1.0.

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
