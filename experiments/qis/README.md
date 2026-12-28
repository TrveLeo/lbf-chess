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
tools/root_orders.py compare decisao.jsonl settings.json --chart ranks.png
```

## Resultado

**Não funcionou.** O QIS não passou em nenhuma das duas exigências, medidas em 1.993 posições (das 2.000, saem as que têm mate forçado). O experimento termina aqui, sem partidas.

![Lugar médio do melhor lance em cada método](ranks.png)

### 1. Ordena melhor? Não

| Método | Lugar médio do melhor lance | Vantagem do QIS, em lugares |
|---|---|---|
| Última nota | 2,71 | −0,05 (−0,10 a +0,01) |
| Penalização | 2,72 | −0,04 (−0,08 a +0,01) |
| Média | 2,75 | −0,01 (−0,02 a +0,00) |
| **QIS** | **2,75** | |
| QIS sem interferência | 2,76 | +0,00 (−0,00 a +0,01) |
| QIS com os valores do piloto | 2,83 | +0,07 (+0,01 a +0,14) |
| QIS invertido | 3,07 | +0,32 (+0,21 a +0,42) |
| Versão atual | 6,57 | +3,81 (+3,46 a +4,17) |

O QIS só supera a versão atual, entre os cinco métodos da regra. Essa vantagem vem das notas, não da fórmula: ordenar só pela última nota consegue o mesmo.

### 2. Vale o custo? Não

| Em 300 posições | Parte da busca funda |
|---|---|
| O que as notas custam | 17,4% (16,3% a 18,6%) |
| O que uma ordem perfeita economiza | 1,1% (0,0% a 2,2%) |

Os dados completos estão em [result.json](result.json).

## Por quê

**A interferência não trouxe informação.** O teste mais direto é comparar o QIS com a mesma fórmula sem interferência: a diferença é de 0,002 lugar, com margem de 0,003. O próprio ajuste já tinha reduzido o papel dela, ao escolher a menor temperatura disponível. Com ela, a fórmula quase repete a ordem das notas.

**A divergência não ajudou em nenhuma direção.** Penalizar o lance incerto não superou a última nota, e dar prioridade a ele piorou a ordem.

**A ordem na posição atual vale pouco.** A engine já começa pelo melhor lance da etapa anterior, que em 55% das posições é também o melhor da busca funda. Os outros precisam ser conferidos de qualquer jeito, em qualquer ordem. Por isso nem uma ordem perfeita compensa o custo das notas.

## Limites

- O teste mostra que o QIS, como definido aqui, não melhora a ordem dos lances na posição atual. Não diz nada sobre computação quântica de verdade.
- As notas vêm de buscas de 3 e 4 meios-lances. Outra fonte de notas, ou outra profundidade, não foi testada.
- A resposta certa é a de uma busca mais funda da própria engine, que também erra.
- A economia foi medida na última etapa da busca, com 9 meios-lances. A LBF Chess não encurta os lances da posição atual. Em uma engine que encurte, a ordem deles pode valer mais.
- Usar a ideia dentro da árvore de busca seria outro experimento. Lá as notas custariam ainda mais, porque seriam necessárias em cada posição.
