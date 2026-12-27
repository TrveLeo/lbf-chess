# LBF Chess

[Português](#português) | [English](#english)

## Português

Engine de xadrez de código aberto, escrita do zero em Rust. Serve de laboratório: testamos uma técnica por vez, medimos o efeito em partidas e publicamos o resultado, seja positivo, negativo ou inconclusivo.

**Situação:** versão 1.0, a engine-base que serve de referência para os experimentos.

- Busca Alpha-Beta com aprofundamento iterativo e quiescência.
- Capturas promissoras primeiro e tabela de transposição.
- Avaliação por material e posição das peças, com valores escolhidos à mão.
- Controle de tempo e protocolo UCI. Opção: `Hash`, em megabytes.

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

Partidas de teste entre versões usam o [fastchess](https://github.com/Disservin/fastchess) e `tools/run_match.py`.

Licença: [MIT](LICENSE).

## English

An open-source chess engine written from scratch in Rust. It is a lab: we test one technique at a time, measure its effect in games and publish the result, whether positive, negative or inconclusive.

**Status:** version 1.0, the baseline that experiments are measured against.

- Alpha-beta search with iterative deepening and quiescence.
- Promising captures first and a transposition table.
- Evaluation by material and piece placement, with values chosen by hand.
- Time control and the UCI protocol. Option: `Hash`, in megabytes.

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

Test games between versions use [fastchess](https://github.com/Disservin/fastchess) and `tools/run_match.py`.

License: [MIT](LICENSE).
