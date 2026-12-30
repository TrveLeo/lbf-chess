# A versão nova aguenta adversários de fora?

Cada versão é testada contra a anterior, ou seja, contra a própria família. Isso pode esconder uma fraqueza que as duas têm em comum, ou um ganho que só vale entre elas. Aqui, cada versão enfrenta o Stockfish 19 com a força limitada, em quatro níveis, antes de ser lançada.

**É a camada 5 da [validação](../../validations/), não treino nem seleção de técnicas.** Quem decide se uma técnica entra continua sendo o [teste entre versões](../README.md#como-a-força-é-medida).

## Condições

| Item | Valor |
|---|---|
| Níveis (`UCI_Elo`) | 2400, 2600, 2800 e 3000 |
| Partidas | 100 por nível: 50 aberturas, cada uma com as duas cores. Todas são jogadas |
| Tempo | 60 segundos por lado, mais 0,6 por lance |
| Recursos | 1 thread e 16 MB para cada engine |
| Aberturas | [50 sequências](aberturas.pgn) de 8 meios-lances sorteados, feitas por `examples/openings.rs` com a semente 2026. Nenhuma termina em posição do conjunto usado nos outros testes |

A configuração completa está em [escada.toml](escada.toml). O número do nível é a escala do próprio Stockfish e não equivale ao rating de sites.

## O que é medido em cada nível

- **Pontos em 100**, comparados com as faixas abaixo.
- **Defeitos:** travamento, lance ilegal ou derrota por tempo da LBF Chess. O limite é zero.
- **Vantagens desperdiçadas:** partidas em que as duas engines deram 3 peões ou mais para a LBF Chess, em lances seguidos, e ela não ganhou.

O resumo é o ponto de equilíbrio: a força em que o match terminaria empatado, com intervalo de 95%.

## Faixas

*A preencher depois da calibração, em que a versão 1.6.0 joga as 400 partidas e vira a referência. São fixadas antes de qualquer outra versão ser validada.*

| Faixa | Pontos |
|---|---|
| Reprova | Mais de 2,33 erros-padrão abaixo da referência, ou qualquer defeito |
| Atenção | Mais de 1,28 erro-padrão abaixo da referência, ou vantagens desperdiçadas acima do limite |
| Mantém | Perto da referência |
| Subiu | Mais de 2,33 erros-padrão acima da referência |

O erro-padrão é o da diferença entre duas rodadas, porque a referência também teve a sorte das próprias partidas. A conta soma cinco duplas imaginárias, uma de cada resultado possível, porque nos níveis fáceis quase toda dupla é ganha e a variação pareceria menor do que é. Em simulações, uma versão igual à referência reprova por azar em cerca de 1% das vezes em cada nível, e em 3% a 4% das vezes no conjunto.

## Veredito

- **Reprovada:** algum nível reprovou. A versão vai para correção ou aperfeiçoamento, uma vez. Se reprovar de novo, a técnica fica registrada, mas desligada.
- **Atenção:** nenhum reprovou, mas algum ficou em atenção. Pode ser lançada, com o aviso registrado.
- **Aprovada:** o resto.

## Regras

- Nenhuma partida, posição, nota ou abertura daqui entra em dados de treino, escolha de rede ou ajuste de parâmetros.
- Uma rodada por versão, qualquer que seja o placar. Outra só depois de mudar a engine, pelas regras das [camadas de validação](../../validations/).
- Um nível só é jogado de novo se foi interrompido ou se outros programas usaram o computador: mais de 5% das medidas, feitas a cada 30 segundos, acima de 50% de um núcleo. A ferramenta decide isso antes de mostrar o placar, guarda as partidas descartadas e as lista no resultado.
- As derrotas podem ser estudadas para achar defeitos no código. A correção precisa passar pelo teste entre versões.
- As faixas só mudam antes de uma rodada. Se a LBF Chess passar de 85 pontos no nível 2800, sai o 2400 e entra o 3190, o máximo do Stockfish.

Esta camada é chamada por `tools/validate.py`. Sozinha, com o computador livre:

```
tools/run_ladder.py experiments/escada-stockfish --engine LBF --stockfish STOCKFISH --cpus 0,2,4,6 --fastchess caminho/do/fastchess
```

O resultado fica em um arquivo com o nome da versão, como `1.6.0.json`.

## Resultados

*A preencher.*

## Limites

- No nível de equilíbrio, 100 partidas só mostram com segurança quedas de uns 130 Elo. Passar não prova que a versão melhorou.
- É um adversário só, enfraquecido de propósito: ele erra de um jeito que outras engines e pessoas não erram.
