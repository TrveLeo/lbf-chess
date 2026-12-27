# A bancada vê diferença onde não existe?

## Hipótese

A 1.0.0 contra ela mesma não mostra diferença de força. Se mostrar, o problema está na bancada: um lado com processador melhor, aberturas desequilibradas ou erro na conta.

## O que muda

Nada. Os dois lados são o mesmo programa, com o mesmo tempo e a mesma memória. As partidas não saem idênticas porque o tempo real de cada lance varia.

## Regra de decisão

Teste SPRT, 0 contra +10 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas.

- **A bancada passa** se o teste não aceitar +10 Elo e nenhuma partida terminar por travamento, lance ilegal ou tempo.
- **A bancada falha** se o teste aceitar +10 Elo. Nesse caso, investigamos antes de repetir. Uma bancada perfeita falharia assim em cerca de 5% das vezes.

## Resultado

**A bancada passou.** O teste aceitou 0 Elo depois de 1.608 partidas, em 1 hora e 36 minutos.

| Vitórias de A | Empates | Vitórias de B | Elo de A (intervalo de 95%) |
|---|---|---|---|
| 571 | 452 | 585 | −3 (−13 a +7) |

O zero está dentro do intervalo: a diferença de 14 vitórias cabe no acaso. Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](elo.png)

![Evidência acumulada no teste SPRT](sprt.png)

O primeiro gráfico mostra por que não se tira conclusão cedo: entre 40 e 200 partidas, a estimativa entre dois programas idênticos variou de −25 a +8 Elo.

Os dados completos estão em [result.json](result.json).

## Limites

- O teste não prova que a bancada seja perfeita. Um desvio de poucos pontos de Elo passaria despercebido.
- Foi uma execução só. Com 5% de risco de erro, uma bancada boa ainda pode aprovar uma técnica inútil de vez em quando.
