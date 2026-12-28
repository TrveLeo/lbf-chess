# LBF Chess

[Português](#português) | [English](#english)

## Português

Engine de xadrez de código aberto, escrita do zero em Rust. Serve de laboratório: testamos uma técnica por vez, medimos o efeito em partidas e publicamos o resultado, seja positivo, negativo ou inconclusivo.

**Situação:** versão 1.1, a primeira com uma técnica aprovada nos experimentos. Ela ganhou [+116 Elo (79 a 155)](experiments/history/) da 1.0, a engine-base que serve de referência.

- Busca Alpha-Beta com aprofundamento iterativo e quiescência.
- Capturas promissoras primeiro e tabela de transposição.
- History: entre os lances que não são capturas, tenta antes os que mais funcionaram naquela busca. Novidade da 1.1.
- Avaliação por material e posição das peças, com valores escolhidos à mão.
- Controle de tempo e protocolo UCI. Opções: `Hash`, em megabytes; `History`, ligada; e `Killers`, uma técnica testada que não entrou na versão, desligada. Com `History` e `Killers` desligadas, a engine joga como a 1.0.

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

**Status:** version 1.1, the first with a technique that passed its experiment. It gained [+116 Elo (79 to 155)](experiments/history/) over 1.0, the baseline that experiments are measured against.

- Alpha-beta search with iterative deepening and quiescence.
- Promising captures first and a transposition table.
- History: among moves that are not captures, try first those that worked most often in that search. New in 1.1.
- Evaluation by material and piece placement, with values chosen by hand.
- Time control and the UCI protocol. Options: `Hash`, in megabytes; `History`, on; and `Killers`, a tested technique that did not make it into the version, off. With `History` and `Killers` off, the engine plays like 1.0.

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
