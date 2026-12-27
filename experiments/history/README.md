# History: vale lembrar quais lances costumam funcionar?

## Hipótese

Alguns lances quietos (sem captura nem promoção) funcionam em muitas posições da mesma busca. Se a engine ordenar os lances quietos por esse histórico, descarta mais cedo as linhas ruins, enxerga mais longe no mesmo tempo e joga melhor.

## O que muda

Só a ordem dos lances na busca principal. A engine mantém uma nota para cada cor, casa de origem e casa de destino:

- O lance quieto que causa um corte ganha pontos: a profundidade da busca naquele ponto, ao quadrado.
- Os lances quietos testados antes dele perdem os mesmos pontos.
- Quanto mais perto do limite (16.384, para cima ou para baixo), menos a nota anda.

As notas começam zeradas a cada lance da partida. A busca de quiescência não muda.

Os dois lados são o mesmo programa. Um joga com a opção `History` ligada e o outro, desligada. Com ela desligada, o `bench` é 942.344, igual ao da 1.0.0.

## Antes das partidas

Em 100 posições de meio de jogo, olhando 6 meios-lances à frente, contamos quantas posições cada versão visita. Menos é melhor.

| Versão | Posições visitadas | Em relação à base |
|---|---|---|
| Sem técnicas | 75.290.598 | 100% |
| Killer moves | 43.148.885 | 57,3% |
| History | 38.036.292 | 50,5% |
| As duas | 37.511.716 | 49,8% |

Para repetir: `cargo run --release --example measure -- 100 6 7`. Essa conta não mede força: só mostra que vale a pena jogar as partidas.

Também comparamos uma versão sem a perda de pontos, em outras 100 posições: ela visitou 52,0% das posições da base, contra 50,4% da versão com perda. Ficou a versão com perda. Nenhuma partida foi usada nessa escolha.

## Regra de decisão

Teste SPRT, 0 contra +10 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas.

- **Funcionou:** o teste aceitou +10 Elo.
- **Não funcionou:** o teste aceitou 0 Elo, ou seja, não há evidência do ganho mínimo procurado.
- **Inconclusivo:** chegou ao limite sem decidir.

Se alguma partida terminar por travamento, lance ilegal ou tempo, o resultado não vale: corrigimos o defeito e repetimos.

## Resultado

**Funcionou.** O teste aceitou +10 Elo depois de 280 partidas, em 17 minutos.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 157 | 56 | 67 | +116 (79 a 155) |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](elo.png)

![Evidência acumulada no teste SPRT](sprt.png)

Os dados completos estão em [result.json](result.json).

## Por quê

Nas partidas, com o mesmo tempo, a engine enxergou mais longe: 6,11 meios-lances por jogada, em média, contra 5,85 do adversário. A conta usa os 40 primeiros lances de cada lado, sem os de abertura nem as buscas que acharam mate. Isso combina com a contagem feita antes: a técnica visita menos posições para olhar igualmente longe.

## Limites

- O teste para assim que decide, então a estimativa de Elo tende a exagerar um pouco.
- O Elo estimado é maior que o de [killer moves](../killer-moves/), mas os intervalos se sobrepõem. Este teste não mostra qual das duas é melhor.
- O resultado vale para a LBF Chess neste ritmo de jogo. Outra engine, ou partidas mais longas, podem ter outro ganho.
