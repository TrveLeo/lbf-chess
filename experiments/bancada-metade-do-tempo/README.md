# A bancada percebe uma desvantagem conhecida?

## Hipótese

A 1.0.0 com o tempo normal é mais forte que a mesma 1.0.0 com metade do tempo. Quem pensa menos enxerga menos lances à frente, então a bancada deve perceber.

## O que muda

Só o relógio: 5 s por lado + 0,05 s por lance contra 2,5 s + 0,025 s. O programa e a memória são iguais.

## Regra de decisão

Teste SPRT, 0 contra +10 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas.

- **A bancada passa** se o teste aceitar +10 Elo para o lado com o tempo normal e nenhuma partida terminar por travamento, lance ilegal ou tempo.
- **A bancada falha** em qualquer outro caso.

## Resultado

*Em andamento.*
