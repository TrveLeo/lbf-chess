# Experimentos

Cada pasta guarda um experimento: a pergunta, a configuração e o resultado, seja positivo, negativo ou inconclusivo.

| Experimento | Pergunta | Resultado |
|---|---|---|
| [bancada-iguais](bancada-iguais/) | A bancada vê diferença onde não existe? | Não: −3 Elo (−13 a +7) em 1.608 partidas |
| [bancada-metade-do-tempo](bancada-metade-do-tempo/) | A bancada percebe uma desvantagem conhecida? | Sim: +117 Elo (83 a 153) em 238 partidas |
| [killer-moves](killer-moves/) | Vale tentar primeiro o lance que acabou de funcionar? | Sim: +79 Elo (49 a 110) em 404 partidas |
| [history](history/) | Vale lembrar quais lances costumam funcionar? | Sim: +116 Elo (79 a 155) em 280 partidas |
| [killers-e-history](killers-e-history/) | Juntos são melhores que separados? | Superam a base: +77 Elo (48 a 106) em 360 partidas. Contra o history sozinho, não houve o ganho procurado: linha abaixo |
| [killers-e-history-decisao](killers-e-history-decisao/) | Vale somar killer moves ao history? | Não: +1 Elo (−6 a +8) em 5.119 partidas. A versão 1.1 recebe só o history |
| [lmr](lmr/) | Pensar menos nos lances que parecem ruins ajuda? | Sim: +92 Elo (60 a 126) em 365 partidas. A versão 1.2 recebe o LMR |
| [qis](qis/) | Uma ordenação inspirada em física quântica ajuda? | Não: em 1.993 posições, não ordena melhor que a última nota de uma busca rasa, e as notas custam mais do que uma ordem perfeita economiza. Encerrado sem partidas |
| [nnue](nnue/) | Uma rede neural pequena avalia melhor que as nossas tabelas? | Sim: a primeira rede deu +278 Elo (232 a 334), a segunda, +272 sobre a versão com a primeira (223 a 331), e a terceira, +100 sobre a versão com a segunda (66 a 136). A engine com a terceira rede ficou +705 acima da 1.0 (650 a 784), em 1.000 partidas |
| [fases-do-jogo](fases-do-jogo/) | Em que fase do jogo a LBF Chess mais perde para o Stockfish? | Em todas: 0 de 10 pontos nas aberturas, 2 de 10 em finais iguais e 2 de 10 em finais com vantagem das brancas. Revelou um defeito com repetição de posições |
| [repeticao](repeticao/) | A engine pode parar de empatar partidas ganhas por repetição? | Sim: não piora a engine, e, com ela, nenhuma grande vantagem acabou em repetição. Entra na versão 1.3.1 |
| [rei-sozinho](rei-sozinho/) | A engine pode aprender a dar mate em um rei sozinho? | Sim: a versão anterior deixou de ganhar 14 finais ganhos, e a regra, nenhum. Não piora a engine; o ganho de força, se houver, é pequeno. Entra na próxima versão |
| [lance-nulo](lance-nulo/) | Dar a vez ao adversário ajuda a descartar ramos? | Sim: +88 Elo (57 a 121) em 354 partidas. A versão 1.6 recebe o lance nulo |
| [pvs](pvs/) | Basta provar que os outros lances não são melhores? | Sim: +33 Elo (14 a 52) em 842 partidas. A versão 1.7 recebe o PVS |

## Como funciona

1. Copie a pasta [modelo](modelo/) e escreva a hipótese, a configuração e a regra de parada.
2. Faça o commit **antes** das partidas. O programa se recusa a começar se o experimento ou as ferramentas tiverem mudanças sem commit.
3. Execute o teste, com um núcleo do processador por partida simultânea:

   ```
   tools/run_experiment.py experiments/nome --cpus 0,2,4,6 --fastchess caminho/do/fastchess
   ```

4. Escreva a conclusão a partir de `result.json`, `elo.png` e `sprt.png`.

Para acompanhar as partidas em uma janela, use `tools/watch.py` (precisa de PyGObject e GTK 3). Ela repete a última partida terminada, com a avaliação dada pelas próprias engines, e mostra o gráfico de Elo do teste, sem atrapalhar as partidas. Quando as partidas são para gerar dados de treino (`examples/selfplay.rs`), mostra o andamento da coleta: tempo restante, posições por hora, resultados e a distribuição das notas e do número de peças. Durante o treino de uma rede (`examples/train.rs`), mostra o erro a cada volta.

É preciso ter Linux, Python 3.12, `matplotlib`, Rust e [fastchess](https://github.com/Disservin/fastchess).

## Como a força é medida

As duas versões jogam entre si, sempre em duplas de partidas: mesma abertura, cores trocadas. O teste (SPRT) compara duas hipóteses, 0 e +10 Elo, e para assim que a evidência basta para escolher uma delas, com 5% de risco de erro para cada lado. O limite é de 10.000 partidas.

- **Aceitou +10:** a técnica funcionou.
- **Aceitou 0:** não há evidência do ganho mínimo procurado.
- **Chegou ao limite:** inconclusivo.

O Elo é publicado com intervalo de 95%. Como o teste para quando a evidência se acumula, a estimativa tende a exagerar um pouco a diferença. Os valores comparam versões da LBF Chess entre si e não equivalem ao rating de sites de xadrez.

Este teste é uma das [sete camadas de validação](../validations/) por que toda versão passa antes do lançamento. Outra é a [escada-stockfish](escada-stockfish/), contra o Stockfish limitado em quatro níveis. Ela procura quedas grandes que os jogos entre versões escondem e não decide se uma técnica entra.

As [aberturas](../tools/openings.pgn) são 5.000 sequências de 8 meios-lances sorteados, geradas por [examples/openings.rs](../examples/openings.rs).
