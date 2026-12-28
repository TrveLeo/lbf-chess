# A engine pode aprender a dar mate em um rei sozinho?

## O defeito

A versão 1.3.1 nem sempre ganha finais elementares, como torre contra rei. Ela sabe que está ganhando, mas anda pelo tabuleiro até o empate pela regra dos 50 lances.

O motivo é a avaliação. Nesses finais, a rede dá quase a mesma nota para qualquer posição, e o mate costuma estar longe demais para a busca ver. Assim, nada diz à engine qual lance é um progresso.

A primeira suspeita era outra: a engine para de calcular quando vê uma nota de mate, mesmo que a nota venha da tabela de transposição. Mudamos isso e o número de mates ficou igual, então a mudança foi descartada.

## O que muda

Quando não há peões e um dos lados só tem o rei, a nota passa a vir de uma regra escrita à mão, e não da rede. Ela soma:

- o valor das peças;
- um bônus maior quanto mais perto da borda e do canto estiver o rei sozinho;
- um bônus maior quanto mais próximos estiverem os dois reis.

Com bispo e cavalo, só valem os cantos da cor do bispo, os únicos em que esse mate pode ser forçado. Dois cavalos, ou bispos de uma cor só, valem empate.

A opção se chama `LoneKing`. Com ela desligada, o `bench` é 338.154, igual ao da 1.3.1.

## Medida nos finais

Sorteamos 24 posições de cada final. A engine jogou dos dois lados, com 40 mil posições analisadas por lance. A tabela mostra quantas terminaram em mate:

| Final contra rei sozinho | Versão 1.3.1 | Com a regra |
|---|---|---|
| Dama | 24 de 24 | 24 de 24 |
| Torre | 16 de 24 | 24 de 24 |
| Torre e cavalo | 17 de 24 | 24 de 24 |
| Dois bispos | 3 de 24 | 24 de 24 |
| Bispo e cavalo | 1 de 24 | 24 de 24 |

O mate também vem antes: com torre, em 10 lances em média, contra 23.

## Hipótese

A regra não piora a engine. Esses finais aparecem em poucas partidas, então o ganho em Elo deve ser pequeno, talvez pequeno demais para o teste enxergar.

## Regra de decisão

Como em [repeticao](../repeticao/), isto corrige um defeito, então perguntamos se a engine não piora.

Teste SPRT, −10 contra 0 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas, contra a versão 1.3.1.

- **Aceitou 0 Elo:** não há sinal de que a regra piore a engine. Ela entra, na próxima versão.
- **Aceitou −10 Elo:** a regra piora a engine. Não entra.
- **Inconclusivo:** chegou ao limite sem decidir. A regra não entra sem uma nova análise.

Se alguma partida terminar por travamento, lance ilegal ou tempo, o resultado não vale: corrigimos o defeito e repetimos.

Antes do teste, 200 partidas rápidas não mostraram nenhum defeito.

## Resultado

**A regra entra.** O teste aceitou 0 Elo depois de 1.666 partidas, em 1 hora e 35 minutos. Pela regra de decisão acima, ela entra na próxima versão.

| Vitórias | Empates | Derrotas | Elo (intervalo de 95%) |
|---|---|---|---|
| 598 | 502 | 566 | +7 (−6 a 19) |

Nenhuma partida terminou por travamento, lance ilegal ou tempo.

![Diferença de força estimada ao longo das partidas](elo.png)

![Evidência acumulada no teste SPRT](sprt.png)

Os dados completos estão em [result.json](result.json).

## O que se vê nas partidas

Em 372 das 1.666 partidas, um lado ficou com peças contra um rei sozinho, sem peões no tabuleiro, em um final ganho:

| Quem tinha as peças | Ganhou | Empatou pelos 50 lances |
|---|---|---|
| Com a regra | 185 | 0 |
| Versão 1.3.1 | 173 | 14 |

Ficaram fora da tabela 30 partidas, 15 de cada lado, em que o rei sozinho capturou a última peça, e 2 da versão 1.3.1 com dois cavalos, um mate que não pode ser forçado.

O defeito sumiu, mas ele só custava meio ponto em 14 partidas. Por isso o efeito na força é pequeno, como dizia a hipótese.

## Limites

- **O teste não mostra ganho de força.** O intervalo inclui o zero. O que ele diz é que não há sinal de que a regra piore a engine.
- A regra só vale sem peões no tabuleiro. Com peões, a rede continua decidindo.
- Durante parte do teste, outros programas analisaram partidas em núcleos do processador que as engines não usavam. Isso atinge os dois lados por igual.
- O resultado vale para a LBF Chess neste ritmo de jogo.
