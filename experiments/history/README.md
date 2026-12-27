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

*Em andamento.*
