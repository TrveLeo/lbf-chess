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

*Em andamento.*
