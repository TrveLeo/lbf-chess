# LBF Chess

[Português](#português) | [English](#english)

## Português

Engine de xadrez de código aberto, escrita do zero em Rust. Serve de laboratório: testamos uma técnica por vez, medimos o efeito em partidas e publicamos o resultado, seja positivo, negativo ou inconclusivo.

**Situação:** versão 0.2. A engine joga, mas mal: já administra o tempo, só que ainda conta apenas o valor das peças.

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

**Status:** version 0.2. The engine plays, but badly: it manages its time, but still only counts the value of the pieces.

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
