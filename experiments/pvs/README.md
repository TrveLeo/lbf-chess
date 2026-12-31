# PVS: basta provar que os outros lances não são melhores?

## Hipótese

Em cada posição, a engine tenta primeiro o lance que parece o melhor. Quando a fila está bem ordenada, ele quase sempre é mesmo o melhor. Dos outros, não é preciso saber a nota exata: basta saber que não o superam. Essa pergunta, de sim ou não, custa menos.

Quando a resposta é sim, a engine precisa buscar o lance outra vez, agora para saber a nota. Se isso for raro, sobra tempo. O tempo que sobra vai para enxergar mais longe, e a engine joga melhor.

## O que muda

*Principal variation search*, busca de variante principal. A busca Alpha-Beta procura a nota dentro de uma janela, entre o melhor que cada lado já garantiu. Hoje, quase todos os lances são buscados com a janela da posição inteira. Com o PVS:

1. o primeiro lance da fila é buscado como hoje;
2. cada um dos outros é buscado com a janela fechada em volta da melhor nota até ali, que só responde se o lance a supera;
3. se ele supera, mas não chega ao limite que encerraria a posição, a busca é repetida com a janela inteira.

O [LMR](../lmr/) já faz a pergunta de sim ou não, em uma distância menor, nos lances que encurta. Quando um deles surpreende, hoje a engine passa direto para a janela inteira. Com o PVS, ela antes repete a pergunta na distância normal.

Nada mais muda: a ordem dos lances, os cortes do LMR, as condições do [lance nulo](../lance-nulo/) e o uso da tabela de transposição são os da versão 1.6.0. A quiescência também fica como está. Buscar a partir da nota esperada (*aspiration windows*), que costuma acompanhar o PVS, fica fora: seria outra técnica no mesmo teste.

Os dois lados são o mesmo programa. Um joga com a opção `PVS` ligada e o outro, desligada. Com ela desligada, o `bench` precisa continuar em 222.805. Não há regra nem número a escolher, então não há partidas rápidas de escolha.

## Quanto dá para economizar

Medimos a versão 1.6.0 antes de escrever o código do PVS, em 100 posições de meio de jogo. A coluna mostra a parte das posições visitadas que ainda usa a janela aberta, a única em que o PVS muda alguma coisa:

| Distância | Com a janela aberta |
|---|---|
| 6 | 74% |
| 8 | 47% |
| 10 | 34% |
| 11 | 29% |

O LMR e o lance nulo já fecham a janela no resto. Por isso a economia tem um teto, que baixa com a distância. Nas partidas do último teste, a engine enxergou 9,3 meios-lances, em média.

A favor da hipótese: na distância 10, dos lances que não eram o primeiro e foram buscados com a janela aberta, 93,6% não superaram o melhor, 4,6% encerraram a posição e só 1,8% ficaram no meio, o caso em que o PVS repete a busca.

**O que esperamos:** uma economia pequena e um ganho modesto, talvez pequeno demais para o teste aceitar. Em outras engines, os autores publicaram de [+102 ± 26](https://github.com/Toby-Faucher/lemonate/pull/62) a [+19 ± 7](https://github.com/SystematicError/updog/pull/18), e também um resultado [sem ganho](https://dspace.iee.ihu.gr/bitstreams/d65a121e-fde6-4a03-83fe-d1e726a4f5da/download), em ritmo rápido e com o PVS incluído depois do LMR, como aqui.

## Antes das partidas

Nesta ordem. Nenhuma destas medidas decide se a técnica entra.

1. **Conferência.** Com a opção desligada, o mesmo `bench`; com ela ligada, a mesma busca repetida dá o mesmo resultado. Sem LMR, sem lance nulo, sem tabela e sem histórico, o PVS precisa dar exatamente a mesma nota e o mesmo lance da busca comum: ele muda o trabalho, não a resposta. O histórico fica de fora porque aprende com cada busca, também com as repetidas, e pode trocar a ordem de lances com a mesma nota. Os testes das regras do jogo continuam passando.
2. **Contagem.** Posições visitadas e tempo com e sem o PVS, em 300 posições de meio de jogo sorteadas de novo (semente 22), com distâncias de 8 e 10 meios-lances.

Se, na distância 10, o total de posições visitadas não diminuir, o experimento para antes das partidas: não haveria tempo sobrando para enxergar mais longe. O PVS fica disponível, mas desligado.

### O que as medidas deram

Escrito depois das medidas e antes de qualquer partida.

**Conferência: passou.** Com a opção desligada, o `bench` é 222.805; com ela ligada, 165.571. Sem LMR, sem lance nulo, sem tabela e sem histórico, a nota e o lance foram os mesmos da busca comum em 180 posições de meio de jogo, com distâncias de 3 e 5 meios-lances. Nas mesmas posições, com tudo ligado e distância 8, repetir a busca deu o mesmo resultado.

**Contagem: há economia, e o experimento segue.** Total nas 300 posições, em relação à versão 1.6.0:

| Distância | Posições visitadas | Tempo |
|---|---|---|
| 8 | 85,3% | 76% |
| 10 | 82,0% | 83% |

O tempo da distância 8 é menos confiável: a velocidade da engine variou 11% entre as duas medidas. Na distância 10 variou 1%, e o tempo acompanhou a contagem. O tempo foi medido nos quatro núcleos lentos do computador, com partidas rodando nos outros. Uma primeira medida do tempo foi descartada porque dividiu os núcleos com essas partidas; a contagem deu igual nas duas.

Para repetir: `cargo run --release --example measure -- 300 10 22 History+LMR+NNUE+Repetition+NullMove+LoneKing History+LMR+NNUE+Repetition+NullMove+LoneKing+PVS`.

## Regra de decisão

**Primeiro teste: o PVS dá ganho?** SPRT, 0 contra +10 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas, 5 segundos por lado mais 0,05 por lance, semente 14.

- **Aceitou +10 Elo:** funcionou. A próxima versão recebe o PVS.
- **Aceitou 0 Elo, ou chegou ao limite sem decidir:** não há evidência do ganho mínimo procurado. Fazemos o segundo teste.

**Segundo teste, só nesse caso: o PVS piora a engine?** SPRT, −10 contra 0 Elo, com o mesmo risco, limite e ritmo, semente 15. As partidas do primeiro não contam.

- **Aceitou 0 Elo:** não há sinal de que piore. A próxima versão recebe o PVS, anunciado como preparação, sem ganho comprovado.
- **Aceitou −10 Elo, ou chegou ao limite sem decidir:** fica disponível, mas desligado.

O segundo teste existe porque o PVS tem uma utilidade além do próprio ganho: as podas que queremos testar depois agem melhor onde a janela está fechada, e ele fecha quase todas. As [killer moves](../killers-e-history-decisao/), que também não somaram, não tinham esse papel e ficaram de fora.

Se alguma partida terminar por travamento, lance ilegal ou tempo, o resultado não vale: corrigimos o defeito e repetimos.

## Resultado

**Funcionou.** O primeiro teste aceitou +10 Elo depois de 842 partidas, em 48 minutos. Pela regra acima, a próxima versão recebe o PVS, e o segundo teste não é necessário.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 340 | 242 | 260 | +33 (14 a 52) |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](elo.png)

![Evidência acumulada no teste SPRT](sprt.png)

Os dados completos estão em [result.json](result.json).

## Por quê

Com o mesmo tempo, a engine enxergou um pouco mais longe: 9,51 meios-lances por jogada, em média, contra 9,23 do adversário. A conta usa os 40 primeiros lances de cada lado, sem os de abertura nem as buscas que acharam mate. É o que a hipótese previa: a economia é pequena, porque o LMR e o lance nulo já fecham a janela na maior parte da busca, e o ganho é modesto. Com o [lance nulo](../lance-nulo/), a diferença tinha sido de 1,26 meio-lance.

## Condições das partidas

As partidas foram jogadas em um notebook, em 31/12/2026. Os arquivos de resultado não registram dois fatos:

- **Bateria.** O teste de força rodou inteiro fora da tomada. As duas versões jogaram ao mesmo tempo, nas mesmas condições, e a comparação entre elas continua justa. No [match contra o Stockfish](../escada-stockfish/1.7.0.json), que valida a versão 1.7.0, os primeiros minutos do nível 2400 também foram na bateria, e a energia caiu por instantes algumas vezes durante os níveis 2400 e 2600.
- **Pausa.** O match contra o Stockfish parou por 72 minutos entre os níveis 2600 e 2800, a pedido do autor. O nível 2800 não tinha começado, e nenhuma partida foi interrompida, descartada ou repetida.

## Limites

- O teste para assim que decide, então a estimativa de Elo tende a exagerar um pouco.
- O teste mostra que há ganho, mas não o tamanho exato: o intervalo vai de 14 a 52.
- A distância média é compatível com a hipótese, mas não prova que todo o ganho venha dela.
- O resultado vale para a LBF Chess neste ritmo de jogo. Outra engine, ou partidas mais longas, podem ter outro ganho.
