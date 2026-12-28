# QIS: uma ordenação inspirada em física quântica ajuda?

## A ideia

QIS quer dizer *quantum-inspired search*, busca inspirada em física quântica. Cada lance da posição atual recebe duas notas, de duas buscas rasas. Cada nota vira uma onda, e as duas ondas se somam:

- Se as notas concordam, as ondas se reforçam, e o lance vai para o começo da fila.
- Se discordam, as ondas se cancelam, e o lance vai para o fim.

É um cálculo comum, feito em um processador comum. Não é computação quântica, e a fórmula com números complexos dá exatamente o mesmo resultado que esta, com um cosseno:

```
peso = p1 + p2 + 2 · √(p1 · p2) · cos(fase)
fase = π · min(1, |nota2 − nota1| / delta)
```

`p1` e `p2` são as notas transformadas em proporções (softmax), com uma temperatura `T`: quanto menor, mais o lance de melhor nota se destaca.

## Hipótese

A ideia original é que a divergência entre as notas traz informação: usá-la na ordem deixaria o melhor lance mais perto do começo da fila do que ordenar só pela última nota.

## O teste

Este é um teste barato, sem partidas. Para cada posição:

1. **Notas:** cada lance ganha uma busca própria, de 2 a 4 meios-lances contados da posição atual. São notas exatas, coisa que a busca normal da engine não dá: nela, quase só o melhor lance tem nota exata.
2. **Resposta certa:** uma busca de 9 meios-lances diz qual é o melhor lance.
3. **Medida:** em que lugar da fila cada método deixa esse lance. Quanto menor, melhor.

Todos os métodos recebem as mesmas notas, pagam o mesmo custo e começam pelo mesmo lance, o melhor da última busca, como a engine já faz.

| Método | Como ordena |
|---|---|
| Versão atual | Capturas e history da 1.2, sem usar as notas |
| Última nota | Só pela segunda nota |
| Média | Média de `p1` e `p2` |
| Penalização | Segunda nota menos (ou mais) uma parte da divergência |
| QIS sem interferência | A fórmula com a fase sempre em 0 |
| **QIS** | A fórmula acima, com parâmetros ajustados |
| QIS com os valores do piloto | `T` = 100 e `delta` = 150 |
| QIS invertido | Direção oposta: a divergência leva o lance para o começo |

Dois pontos do projeto-piloto ficaram de fora porque não mudam a ordem, e há testes para isso: o piso `eps` e a softmax de uma nota só.

## Ajuste dos parâmetros

Cada método escolheu os parâmetros com que se saiu melhor em 1.000 posições (995 úteis: saem as que têm mate forçado). As escolhas estão em [settings.json](settings.json).

| Método | Lugar médio do melhor lance no ajuste |
|---|---|
| Versão atual | 6,73 |
| Última nota | 2,52 |
| Média | 2,57 |
| Penalização | 2,53 |
| QIS sem interferência | 2,58 |
| **QIS** | 2,58 |
| QIS com os valores do piloto | 2,70 |
| QIS invertido | 2,92 |

O ajuste sugere que o QIS não supera a última nota. Também medimos o custo em 99 posições: dar as notas gastou 18% das posições visitadas pela busca funda, e uma ordem perfeita, com o melhor lance sempre em primeiro, economizaria só 2%.

Com esses números, esperamos que o QIS **não** passe. O conjunto de decisão existe para confirmar isso em posições que não influenciaram nenhuma escolha.

## Regra de decisão

Escrita antes de gerar o conjunto de decisão: 2.000 posições novas, com outra semente. O custo é medido nas 300 primeiras. Os intervalos são de 95%.

1. **Ordena melhor?** O QIS precisa deixar o melhor lance mais perto do começo que cada um destes cinco: versão atual, última nota, média, penalização e QIS sem interferência. Em cada comparação, o intervalo da diferença não pode incluir o 0.
2. **Vale o custo?** O que uma ordem perfeita economiza precisa superar o que as notas custam. Se nem a perfeita compensa, nenhum método que dependa dessas notas compensa.

- **Passou nas duas:** o QIS entra na engine como técnica opcional e vai para as partidas.
- **Passou só na primeira:** a ideia ordena bem, mas precisa de uma fonte de notas mais barata antes de jogar partidas.
- **Não passou na primeira:** o experimento termina aqui, sem partidas, e o resultado é publicado.

Para repetir:

```
cargo run --release --example root_order -- 1000 100 4 9 101 > ajuste.jsonl
tools/root_orders.py tune ajuste.jsonl settings.json
cargo run --release --example root_order -- 2000 300 4 9 202 > decisao.jsonl
tools/root_orders.py compare decisao.jsonl settings.json
```

## Resultado

*Em andamento.*
