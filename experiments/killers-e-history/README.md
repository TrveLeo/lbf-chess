# Killer moves e history: juntos são melhores que separados?

## Hipótese

As duas técnicas juntas são mais fortes que a engine sem elas. Mas elas aprendem coisas parecidas, então o ganho das duas deve ser bem menor que a soma dos ganhos separados.

## O que muda

As opções `Killers` e `History` ligadas ao mesmo tempo, como descritas em [killer-moves](../killer-moves/) e [history](../history/). Os lances são testados nesta ordem: melhor lance já conhecido, capturas e promoções, killer moves e os demais lances quietos, pelo histórico.

Os dois lados são o mesmo programa, e o adversário joga com as opções desligadas.

## Antes das partidas

Em 100 posições de meio de jogo, olhando 6 meios-lances à frente, contamos quantas posições cada versão visita. Menos é melhor.

| Versão | Posições visitadas | Em relação à base |
|---|---|---|
| Sem técnicas | 75.290.598 | 100% |
| Killer moves | 43.148.885 | 57,3% |
| History | 38.036.292 | 50,5% |
| As duas | 37.511.716 | 49,8% |

Para repetir: `cargo run --release --example measure -- 100 6 7`. Essa conta não mede força: só mostra que vale a pena jogar as partidas.

A economia das duas juntas é quase igual à do history sozinho.

## Regra de decisão

Teste SPRT, 0 contra +10 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas.

- **Funcionou:** o teste aceitou +10 Elo.
- **Não funcionou:** o teste aceitou 0 Elo, ou seja, não há evidência do ganho mínimo procurado.
- **Inconclusivo:** chegou ao limite sem decidir.

Se alguma partida terminar por travamento, lance ilegal ou tempo, o resultado não vale: corrigimos o defeito e repetimos.

### O que entra na versão 1.1

Escrito antes de qualquer partida dos três testes:

1. **Se pelo menos uma técnica sozinha passar**, a melhor delas é a que tiver o maior Elo estimado. As duas juntas enfrentam essa melhor, em um quarto teste com as mesmas regras. Se passarem, a 1.1 recebe as duas; senão, recebe só a melhor.
2. **Se nenhuma passar sozinha, mas as duas juntas passarem**, a 1.1 recebe as duas.
3. **Se nada passar**, a 1.1 não recebe nenhuma. As técnicas ficam disponíveis, mas desligadas.

## Resultado

**Funcionou.** O teste aceitou +10 Elo depois de 360 partidas, em 22 minutos.

A segunda parte da hipótese também se sustenta: a soma dos ganhos separados seria perto de +195, bem acima do intervalo medido.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 175 | 88 | 97 | +77 (48 a 106) |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](elo.png)

![Evidência acumulada no teste SPRT](sprt.png)

Os dados completos estão em [result.json](result.json).

## Por quê

Nas partidas, com o mesmo tempo, a engine enxergou mais longe: 6,09 meios-lances por jogada, em média, contra 5,78 do adversário. A conta usa os 40 primeiros lances de cada lado, sem os de abertura nem as buscas que acharam mate. É quase o mesmo ganho de cada técnica sozinha.

## Limites

- O teste para assim que decide, então a estimativa de Elo tende a exagerar um pouco.
- Os três testes têm o mesmo adversário, mas aberturas diferentes, e os intervalos se sobrepõem. O +77 das duas juntas não prova que elas sejam piores que o history sozinho (+116).
- O resultado vale para a LBF Chess neste ritmo de jogo. Outra engine, ou partidas mais longas, podem ter outro ganho.

## Próximo passo

As duas técnicas passaram sozinhas, e a de maior Elo estimado é o history. Pela regra acima, as duas juntas enfrentam o history sozinho em [killers-e-history-decisao](../killers-e-history-decisao/).
