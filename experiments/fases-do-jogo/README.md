# Em que fase do jogo a LBF Chess mais perde para o Stockfish?

## Pergunta

Em 10 partidas contra o Stockfish 19 completo, com aberturas sorteadas, a versão 1.3.0 fez meio ponto. Aqui, as partidas começam em pontos escolhidos, para ver onde a diferença aparece: na partida inteira, em finais iguais ou em finais em que um lado tem vantagem.

É um experimento pequeno e exploratório. Ele descreve o que acontece; não mede Elo nem decide nada sobre a engine.

## Condições

Três confrontos de 10 partidas. Em cada um, 5 posições, cada uma jogada duas vezes, com as cores trocadas.

| Item | Valor |
|---|---|
| Engines | LBF Chess 1.3.0 e Stockfish 19, sem limite de força |
| Tempo | 60 segundos por lado, mais 0,6 por lance |
| Recursos | 1 thread e 16 MB para cada uma, sem tabelas de finais |

As notas abaixo são do Stockfish, em peões, com 6 segundos por posição. Acima de 0, as brancas estão melhores.

**1. [Aberturas conhecidas](aberturas.pgn)**

| Abertura | Estilo | Nota |
|---|---|---|
| Italiana | Manobras lentas | +0,3 |
| Siciliana Najdorf | Tática, ataques dos dois lados | +0,3 |
| Francesa Winawer | Estruturas assimétricas | +0,5 |
| Gambito da Dama | Posicional | +0,1 |
| Índia do Rei | Centro fechado, ataques em alas opostas | +0,5 |

**2. [Finais equilibrados](finais-equilibrados.pgn)**

| Final | Nota |
|---|---|
| Torres | 0,0 |
| Cavalos | −0,1 |
| Bispos de cores opostas | −0,1 |
| Bispo contra cavalo | −0,1 |
| Damas | 0,0 |

**3. [Finais com vantagem das brancas](finais-com-vantagem.pgn)**

| Final | Nota | Previsão do Stockfish |
|---|---|---|
| Bispos de cores opostas, dois peões a mais | +0,6 | Deve empatar |
| Torre e bispo contra torre e cavalo, um peão a mais | +1,1 | Vitória provável |
| Cavalo contra bispo mau | +2,0 | Vitória |
| Damas, um peão a mais | +2,7 | Vitória |
| Torres, um peão a mais | +3,6 | Vitória |

## Hipótese

- **Aberturas:** o Stockfish vence quase todas.
- **Finais equilibrados:** a LBF empata várias. Há menos peças, e menos chances de errar.
- **Finais com vantagem:** de brancas, a LBF ganha parte dos finais que deveria ganhar; de pretas, perde quase todos.

## Regra de parada

São 30 partidas, sem repetir nenhuma, e todas contam. Se alguma terminar por travamento, lance ilegal ou tempo, isso é informado.

Para repetir cada confronto, trocando o arquivo de posições:

```
tools/run_match.py --new LBF --base STOCKFISH --games 10 --tc 60+0.6 --seed 1 --cpus 0,2,4,6 --openings experiments/fases-do-jogo/aberturas.pgn --out matches/fases-aberturas
```

## Resultado

*A preencher depois das partidas.*

## Limites

*A preencher.*
