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

**A bancada passou.** O teste aceitou +10 Elo para o lado com o tempo normal depois de 238 partidas, em 11 minutos.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 125 | 65 | 48 | +117 (83 a 153) |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](elo.png)

![Evidência acumulada no teste SPRT](sprt.png)

Os dados completos estão em [result.json](result.json).

## Limites

- A desvantagem era grande. O teste mostra que a bancada percebe uma diferença dessas, não que perceba uma de poucos pontos.
- O teste para assim que decide, então +117 é uma estimativa grosseira, que tende a exagerar um pouco.
- O valor vale para a 1.0.0 neste ritmo e neste processador. Dobrar o tempo pode render outro ganho em partidas mais longas.
