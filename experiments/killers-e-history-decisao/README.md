# Vale somar killer moves ao history?

## Por que este teste

A regra de decisão de [killers-e-history](../killers-e-history/), escrita antes das partidas, diz: se pelo menos uma técnica passar sozinha, as duas juntas enfrentam a de maior Elo estimado. As duas passaram:

| Técnica | Elo contra a engine sem técnicas (intervalo de 95%) |
|---|---|
| [Killer moves](../killer-moves/) | +79 (49 a 110) |
| [History](../history/) | +116 (79 a 155) |

O adversário é, portanto, o history sozinho. Os intervalos se sobrepõem, então isso não prova que ele seja melhor que killer moves.

## Hipótese

As duas técnicas aprendem coisas parecidas. Na contagem de posições feita antes das partidas, as duas juntas economizaram quase o mesmo que o history sozinho (49,8% contra 50,5% das posições da base). Esperamos um ganho pequeno, talvez menor que os +10 Elo procurados.

## O que muda

Só a opção `Killers`: ligada de um lado e desligada do outro. Os dois lados são o mesmo programa e usam `History` ligada.

## Regra de decisão

Teste SPRT, 0 contra +10 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas.

- **Aceitou +10 Elo:** a versão 1.1 recebe as duas técnicas.
- **Aceitou 0 Elo ou chegou ao limite sem decidir:** a 1.1 recebe só o history. Killer moves fica disponível, mas desligada.

Se alguma partida terminar por travamento, lance ilegal ou tempo, o resultado não vale: corrigimos o defeito e repetimos.

## Resultado

**Não funcionou: somar killer moves ao history não trouxe o ganho procurado.** O teste aceitou 0 Elo depois de 5.119 partidas, em 5,1 horas. Pela regra acima, a versão 1.1 recebe só o history. Killer moves fica disponível, mas desligada.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 1.893 | 1.347 | 1.879 | +1 (−6 a +8) |

A hipótese se sustenta: se existe ganho, ele é pequeno.

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](elo.png)

![Evidência acumulada no teste SPRT](sprt.png)

O segundo gráfico mostra por que não se decide antes da hora. Perto das 1.300 partidas, a evidência já tinha andado mais da metade do caminho para aceitar +10 Elo. Depois mudou de direção.

Os dados completos estão em [result.json](result.json).

## Por quê

Nas partidas, com o mesmo tempo, os dois lados enxergaram praticamente a mesma distância: 6,14 meios-lances por jogada, em média, com as duas técnicas, contra 6,13 só com o history. A conta usa os 40 primeiros lances de cada lado, sem os de abertura nem as buscas que acharam mate.

Isso combina com a contagem feita antes das partidas. As duas técnicas procuram a mesma coisa, os bons lances que não são capturas. Com o history ligado, sobra pouco para killer moves melhorar.

## Limites

- Aceitar 0 Elo não prova que as versões sejam iguais. O intervalo ainda permite uma diferença pequena, de −6 a +8.
- Killer moves funciona: sozinha, ganhou +79 Elo da engine sem técnicas. O que este teste mostra é que ela acrescenta pouco a este history.
- O resultado vale para a LBF Chess neste ritmo de jogo. Com outras técnicas ligadas, ou em partidas mais longas, a resposta pode mudar.
