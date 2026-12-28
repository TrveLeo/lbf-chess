# LMR: pensar menos nos lances que parecem ruins ajuda?

## Hipótese

A engine testa os lances do mais ao menos promissor. Se a ordem for boa, os últimos da lista quase nunca são os melhores, e olhar menos longe neles custa pouco. O tempo que sobra vai para enxergar mais longe nos outros, e a engine joga melhor.

O risco é deixar passar um lance bom que parecia ruim. Por isso, enxergar mais longe aqui não garante jogar melhor.

## O que muda

LMR quer dizer *late move reductions*, reduções nos lances tardios. Do quarto lance da lista em diante, a engine olha primeiro alguns meios-lances a menos. Se mesmo assim o lance parecer melhor que o melhor até ali, ela repete a busca com a distância completa antes de confiar nele.

- **Quanto encurta:** 0,5 + ln(distância que falta) × ln(posição do lance na lista) ÷ 2, arredondado para baixo. O mínimo é 1, e sempre sobra pelo menos 1 meio-lance para olhar.
- **O que nunca é encurtado:** os três primeiros lances, capturas, promoções, xeques, respostas a xeque, os lances que a engine pode jogar na posição atual e as buscas em que faltam menos de 3 meios-lances.

Exemplos do corte, em meios-lances:

| Distância que falta | 4º lance | 10º lance | 20º lance | 40º lance |
|---|---|---|---|---|
| 3 | 1 | 1 | 1 | 1 |
| 6 | 1 | 2 | 3 | 3 |
| 10 | 2 | 3 | 3 | 4 |

Os dois lados são o mesmo programa e usam o [history](../history/), como a versão 1.1. Um joga com a opção `LMR` ligada e o outro, desligada. Com ela desligada, o `bench` é 864.294, igual ao da 1.1.0.

## Antes das partidas

**Contagem.** Em 100 posições de meio de jogo, com distância de 6 meios-lances, a engine visita 9.445.331 posições com LMR e 38.036.292 sem: 24,8%. Para repetir: `cargo run --release --example measure -- 100 6 7 History History+LMR`. Aqui a conta engana mais que nos experimentos anteriores, porque parte dos lances é mesmo olhada menos longe.

**Escolha da regra.** Comparamos três regras com a 1.1.0, em 600 partidas rápidas cada (1 segundo por lado, mais 0,01 por lance):

| Regra | Elo (intervalo de 95%) | Distância média (LMR / 1.1.0) |
|---|---|---|
| Leve: sempre 1 | +23 (−1 a +48) | 5,32 / 4,81 |
| Média: 1, ou 2 do nono lance em diante | +13 (−11 a +38) | 5,47 / 4,82 |
| Forte: a fórmula acima | +28 (4 a 53) | 5,56 / 4,82 |

Ficou a de maior estimativa, mas os intervalos se sobrepõem: isso não prova que ela seja a melhor das três. Essas partidas não contam para o resultado. O teste abaixo começa do zero, com outro sorteio de aberturas.

Em 40 partidas no ritmo do teste, com a regra leve, só para medir a distância, ela subiu de 6,12 para 7,14 meios-lances. É um ganho maior que no ritmo rápido, então esperamos também um Elo maior.

## Regra de decisão

Teste SPRT, 0 contra +10 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas.

- **Funcionou:** o teste aceitou +10 Elo. A versão 1.2 recebe o LMR.
- **Não funcionou:** o teste aceitou 0 Elo, ou seja, não há evidência do ganho mínimo procurado.
- **Inconclusivo:** chegou ao limite sem decidir.

Nos dois últimos casos, o LMR fica disponível, mas desligado.

Se alguma partida terminar por travamento, lance ilegal ou tempo, o resultado não vale: corrigimos o defeito e repetimos.

## Resultado

**Funcionou.** O teste aceitou +10 Elo depois de 365 partidas, em 20 minutos. Pela regra acima, a versão 1.2 recebe o LMR.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 192 | 76 | 97 | +92 (60 a 126) |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](elo.png)

![Evidência acumulada no teste SPRT](sprt.png)

Os dados completos estão em [result.json](result.json).

## Por quê

Nas partidas, com o mesmo tempo, a engine enxergou mais longe: 7,82 meios-lances por jogada, em média, contra 6,17 do adversário. A conta usa os 40 primeiros lances de cada lado, sem os de abertura nem as buscas que acharam mate.

O ganho de distância é bem maior que o do history (6,11 contra 5,85), mas o de Elo é parecido. Faz sentido: com LMR, parte dos lances é olhada menos longe do que o número diz.

O ganho também foi maior que nas partidas rápidas da escolha (+28, de 4 a 53). Isso combina com a hipótese: com mais tempo, há mais busca para encurtar.

## Limites

- O teste para assim que decide, então a estimativa de Elo tende a exagerar um pouco.
- A regra foi escolhida entre três que empataram nas partidas rápidas. Outra regra pode ser melhor que esta.
- O +92 é contra a versão 1.1, e o +116 do history foi contra a 1.0. Os dois não podem ser somados para dizer quanto a 1.2 ganha da 1.0: isso precisa de um teste direto.
- O resultado vale para a LBF Chess neste ritmo de jogo. Outra engine, ou partidas mais longas, podem ter outro ganho.
