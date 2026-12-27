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

*Em andamento.*
