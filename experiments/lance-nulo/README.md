# Lance nulo: imaginar que passou a vez ajuda?

## Hipótese

No xadrez, jogar quase sempre é melhor que passar a vez. Então, se um lado está tão bem que nem passando a vez o adversário consegue equilibrar, dificilmente vale a pena estudar aquele ramo a fundo: o adversário não teria escolhido entrar nele.

A engine faz essa pergunta com uma busca mais curta, que custa pouco. Quando a resposta é sim, ela abandona o ramo. O tempo que sobra vai para enxergar mais longe nos outros, e a engine joga melhor.

O risco são as posições em que passar a vez seria melhor que qualquer lance, chamadas de *zugzwang*. São mais frequentes nos finais de rei e peões, mas acontecem também com bispo, cavalo, torre e dama, e até no meio de jogo. Nelas a pergunta engana, e a engine pode descartar o ramo certo.

## O que muda

*Null move pruning*, poda por lance nulo. Antes de testar os lances de uma posição, a engine passa a vez e busca com distância menor. Se a nota ainda alcança o limite que faz o adversário evitar aquele ramo (o beta da busca Alpha-Beta), o ramo é abandonado com a nota desse limite.

A pergunta só é feita quando todas as condições valem:

- faltam pelo menos 3 meios-lances;
- não é a posição atual da partida, em que é preciso escolher um lance;
- o lado que joga não está em xeque;
- ele tem ao menos uma peça além do rei e dos peões;
- o lance anterior não foi também um lance nulo;
- a avaliação da posição já alcança o limite;
- o limite não é uma nota de mate.

Uma nota de mate achada depois de passar a vez não vale como mate: ela usa um lance que não existe. Por isso o ramo recebe a nota do limite, nunca a da busca. As posições de antes do lance nulo também não contam como repetição para as de depois.

**A proteção contra *zugzwang*** depende das peças do lado que joga, sem contar rei e peões:

| Peças | O que a engine faz |
|---|---|
| Nenhuma | Nunca passa a vez |
| 1 ou 2 | Passa a vez, mas confere sempre |
| 3 ou mais | Passa a vez e confere só quando faltam 8 meios-lances ou mais |

Conferir é repetir a pergunta sem passar a vez: uma busca com os lances de verdade, na mesma distância encurtada. O ramo só é abandonado se ela também alcançar o limite. Isso custa tempo, e por isso, com muitas peças, fica para as distâncias grandes, em que um erro estraga uma parte maior da busca. A conferência também é curta, então pode deixar passar um *zugzwang* que só aparece mais longe.

**Quanto encurta** é a escolha em aberto. São três candidatas, em meios-lances, além do próprio lance nulo:

| Regra | Corte |
|---|---|
| Leve | 2 |
| Média | 3 |
| Forte | 3, mais 1 para cada 4 meios-lances que faltam |

Os dois lados são o mesmo programa, a versão 1.5.0. Um joga com a opção `NullMove` ligada e o outro, desligada. Com ela desligada, o `bench` precisa continuar em 238.526.

## Por que esta proteção

A primeira versão desta proposta só evitava o lance nulo quando o lado tinha apenas rei e peões. Antes de escrever código, medimos em que posições passar a vez seria melhor que jogar. Foram 6.300 posições sorteadas das partidas da engine contra ela mesma, 700 para cada grupo de peças do lado que joga, sem xeque e com nota de até 6 peões. O Stockfish 19 avaliou cada uma duas vezes: jogando e passando a vez.

| Peças do lado que joga | Posições | Passar valeria ao menos 0,2 ponto a mais |
|---|---|---|
| Só rei e peões | 700 | 3 |
| 1 peça (cavalo, bispo, torre ou dama) | 2.800 | 1, com bispo |
| 2 peças | 2.100 | 0 |
| 3 ou mais | 700 | 0 |

O caso do bispo é `4b3/6k1/3R3p/5Kp1/6P1/5P2/8/8 b - - 0 1`: jogar perde e passar a vez empataria. A regra antiga não o protegeria.

A medida diz que o *zugzwang* é raro nas partidas, não que seja raro na busca. A busca visita muitas posições que ninguém jogaria, e nos finais o adversário procura justamente essas. O próprio Stockfish usa lance nulo e pode não ter visto alguns casos. Por isso a proteção cobre também os grupos em que não achamos nenhum.

## Antes das partidas

Nesta ordem. Nenhuma destas medidas decide se a técnica entra.

1. **Conferência.** Com a opção desligada, o mesmo `bench`; com ela ligada, a mesma busca repetida dá o mesmo resultado. A posição volta a ser exatamente a de antes depois do lance nulo. Os testes das regras do jogo continuam passando.
2. **Contagem.** Quantas posições a engine visita com e sem o lance nulo, em 100 posições de meio de jogo, com distância de 8 meios-lances.
3. **Finais.** Os mates elementares do experimento [rei-sozinho](../rei-sozinho/) precisam continuar saindo. Uma lista de posições de *zugzwang*, com peões, cavalo, bispo, torre, dama e de meio de jogo, compara o lance escolhido com e sem a técnica, com 1 segundo por posição. A lista é escrita antes de rodar, e o resultado é publicado mesmo que seja ruim. Se a técnica errar mais posições que a engine sem ela, a conferência passa a valer sempre, com qualquer número de peças e a qualquer distância, e a lista é repetida. É a única mudança prevista.
4. **Escolha da regra.** 1.000 partidas rápidas de cada uma das três contra a 1.5.0 (1 segundo por lado, mais 0,01 por lance). Fica a de maior estimativa; se houver empate, a mais leve. Essas partidas não contam para o resultado.

Se a contagem não diminuir em nenhuma das três regras, o experimento para antes das partidas, porque não haveria tempo sobrando para enxergar mais longe.

### O que as medidas deram

Escrito depois das medidas 1 a 3 e antes de qualquer partida.

**Conferência: passou.** Com a opção desligada, o `bench` é 238.526. A conferência contra *zugzwang* usa ao menos 1 meio-lance: com distância 0 ninguém é obrigado a jogar, e ela não conferiria nada.

**Contagem.** Posições visitadas em relação à 1.5.0, nas mesmas 100 posições. A distância 10 foi acrescentada para ver a tendência:

| Regra | Distância 8 | Distância 10 |
|---|---|---|
| Leve | 61,3% | 48,1% |
| Média | 53,9% | 39,8% |
| Forte | 52,3% | 33,4% |

Para repetir: `cargo run --release --example measure -- 100 8 7 History+LMR+NNUE+Repetition+LoneKing History+LMR+NNUE+Repetition+LoneKing+NullMove`. A proteção contra *zugzwang* quase não muda a contagem no meio de jogo.

**Mates elementares.** Com 40 mil posições por lance, em 24 posições de cada final, só a regra forte deixou de dar mate, em 2 com bispo e cavalo. Repetimos esse final em 150 posições: a 1.5.0 deu 147 mates; a leve, 145; a média, 147; e a forte, 150. As diferenças são pequenas e não apontam defeito da técnica.

**Lista de *zugzwang*.** São 39 posições em [zugzwang.epd](zugzwang.epd): 9 só com peões, 12 com cavalo, 11 com bispo, 6 com torre e 1 de meio de jogo. Muitas são variações do mesmo final. Não achamos nenhuma com dama.

- As três regras acertaram as 38 de final, como a 1.5.0. Na de meio de jogo (Sämisch contra Nimzowitsch, 1923), a média e a forte jogaram Be7, que não estava na lista. A lista só tinha cinco lances; conferindo todos, 34 dos 49 ganham, e Be7 é um deles. Contamos como acerto, e a mudança prevista não foi necessária.
- **A lista não prova que a proteção ajuda.** Uma versão da engine sem proteção nenhuma também acertou tudo, mesmo com muito menos tempo. Essas posições são fáceis demais para separar as duas. O que mostra a proteção funcionando são dois testes do código, que falham quando ela é retirada.

### Escolha da regra

1.000 partidas rápidas de cada regra contra a 1.5.0 (1 segundo por lado, mais 0,01 por lance), com as mesmas aberturas:

| Regra | Vitórias | Empates | Derrotas | Elo (intervalo de 95%) | Distância média (com / sem) |
|---|---|---|---|---|---|
| Leve | 458 | 227 | 315 | +50 (32 a 68) | 6,30 / 5,85 |
| Média | 472 | 229 | 299 | +61 (43 a 78) | 6,44 / 5,84 |
| **Forte** | 494 | 203 | 303 | **+67 (50 a 85)** | 6,57 / 5,87 |

Fica a forte, a de maior estimativa. Os intervalos se sobrepõem: isso não prova que ela seja a melhor das três. Nenhuma partida terminou por travamento, lance ilegal ou tempo.

A distância média usa os 40 primeiros lances de cada lado, sem os de abertura nem as buscas que acharam mate. O computador estava em uso leve durante as partidas, o que afeta os dois lados do mesmo jeito. Com a regra forte, o `bench` com a opção ligada é 222.805.

## Regra de decisão

Teste SPRT, 0 contra +10 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas, 5 segundos por lado mais 0,05 por lance, semente 13.

- **Funcionou:** o teste aceitou +10 Elo. A próxima versão recebe o lance nulo.
- **Não funcionou:** o teste aceitou 0 Elo, ou seja, não há evidência do ganho mínimo procurado.
- **Inconclusivo:** chegou ao limite sem decidir.

Nos dois últimos casos, o lance nulo fica disponível, mas desligado. Não testamos outra regra de corte no lugar.

Se alguma partida terminar por travamento, lance ilegal ou tempo, o resultado não vale: corrigimos o defeito e repetimos.

## O que esperamos

Um ganho de distância, como no [LMR](../lmr/), mas talvez menor: as duas técnicas economizam em parte nos mesmos ramos. O ganho deve aparecer mais no meio de jogo que nos finais.

Uma pista a favor vem de partidas contra o Stockfish limitado: em um final de torres ganho, a 1.5.0 jogou um lance que só empatava. O lance certo aparece com 15 meios-lances, e na partida ela chegou a 13. É um caso só, e não prova nada.

## Resultado

**Funcionou.** O teste aceitou +10 Elo depois de 354 partidas, em 20 minutos. Pela regra acima, a próxima versão recebe o lance nulo.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 179 | 84 | 91 | +88 (57 a 121) |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](elo.png)

![Evidência acumulada no teste SPRT](sprt.png)

Os dados completos estão em [result.json](result.json).

## Por quê

Com o mesmo tempo, a engine enxergou mais longe: 9,28 meios-lances por jogada, em média, contra 8,02 do adversário. A conta usa os 40 primeiros lances de cada lado, sem os de abertura nem as buscas que acharam mate.

Esperávamos mais ganho no meio de jogo que nos finais. Na distância, foi o contrário. A tabela usa todos os lances das partidas, separados pelo número de peças no tabuleiro, somando os dois lados e sem contar reis e peões:

| Peças | Com lance nulo | Sem lance nulo | Diferença |
|---|---|---|---|
| 9 ou mais | 8,52 | 7,46 | +1,06 |
| 5 a 8 | 9,59 | 8,26 | +1,33 |
| 1 a 4 | 12,92 | 10,73 | +2,19 |
| Só reis e peões | 17,34 | 16,32 | +1,02 |

A última linha tem menos de 200 lances de cada lado. Nela o lance nulo nunca é tentado na posição do tabuleiro, só em ramos em que um peão é promovido. Isso mede distância, não força: não sabemos em que fase os 88 Elo foram ganhos.

## Limites

- O teste para assim que decide, então a estimativa de Elo tende a exagerar um pouco.
- A regra forte foi escolhida entre três com intervalos sobrepostos. Outra pode ser melhor que esta.
- Não testamos em partidas quanto vale a proteção contra *zugzwang*. Sabemos que ela age, pelos testes do código, mas a lista de posições não mostrou diferença.
- O resultado vale para a LBF Chess neste ritmo de jogo. Outra engine, ou partidas mais longas, podem ter outro ganho.
