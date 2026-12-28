# A engine pode parar de empatar partidas ganhas por repetição?

## O defeito

A tabela de transposição guarda a nota das posições já analisadas, mas não quantas vezes cada uma apareceu na partida. Por isso, a engine pode ler uma nota boa sem ver que a resposta do adversário completa a terceira repetição, que é empate.

Foi o que aconteceu em um [final contra o Stockfish](../fases-do-jogo/): com +4,2 na própria conta, a LBF empatou uma partida ganha.

## O que muda

Dentro da busca, uma posição que volta a aparecer já conta como empate na segunda vez, sem esperar a terceira. Assim, o aviso chega um passo antes, quando ainda dá para escolher outro caminho. É uma regra comum em engines.

A opção se chama `Repetition`. Com ela desligada, o `bench` é 338.168, igual ao da 1.3.0. Um teste automático refaz o final da partida: sem a correção, a engine repete o lance que levou ao empate; com ela, evita.

## Hipótese

A correção evita alguns empates em posições ganhas. Eles são poucos, então esperamos um ganho pequeno, talvez pequeno demais para o teste enxergar.

## Regra de decisão

Isto corrige um defeito, então a pergunta não é se a engine ganha +10 Elo, como nos outros experimentos, mas se ela não piora.

Teste SPRT, −10 contra 0 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas, contra a versão 1.3.0.

- **Aceitou 0 Elo:** não há sinal de que a correção piore a engine. Ela entra, na versão 1.3.1.
- **Aceitou −10 Elo:** a correção piora a engine. Não entra, e procuramos outra.
- **Inconclusivo:** chegou ao limite sem decidir. A correção não entra sem uma nova análise.

Se alguma partida terminar por travamento, lance ilegal ou tempo, o resultado não vale: corrigimos o defeito e repetimos.

Antes do teste, 200 partidas rápidas não mostraram nenhum defeito.

## Resultado

*A preencher depois das partidas.*

## Limites

*A preencher.*
