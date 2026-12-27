# LBF Chess

[Português](#português) | [English](#english)

## Português

Engine de xadrez de código aberto, escrita do zero em Rust. Serve de laboratório: testamos uma técnica por vez, medimos o efeito em partidas e publicamos o resultado, seja positivo, negativo ou inconclusivo.

**Situação:** a engine conhece todas as regras do xadrez, mas ainda não escolhe lances.

Com o [Rust](https://rustup.rs) instalado:

```
cargo run --release -- perft 5
cargo test
```

`perft 5` conta todas as sequências de 5 lances a partir da posição inicial (4.865.609). É assim que conferimos as regras.

Licença: [MIT](LICENSE).

## English

An open-source chess engine written from scratch in Rust. It is a lab: we test one technique at a time, measure its effect in games and publish the result, whether positive, negative or inconclusive.

**Status:** the engine knows all the rules of chess, but does not choose moves yet.

With [Rust](https://rustup.rs) installed:

```
cargo run --release -- perft 5
cargo test
```

`perft 5` counts every sequence of 5 moves from the starting position (4,865,609). This is how we check the rules.

License: [MIT](LICENSE).
