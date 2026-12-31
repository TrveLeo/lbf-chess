# Camadas de validação

Toda versão da LBF Chess passa por sete camadas, nesta ordem, antes de ser lançada. Uma camada só começa se a anterior passou. Cada versão tem uma ficha nesta pasta, como `1.7.0.json`, com o resultado e as provas de cada camada.

| # | Camada | Passa quando |
|---|---|---|
| 0 | Registro | A hipótese, os valores e a regra de parada estão commitados, e o teste de força segue o padrão: +10 Elo contra 0, com 5% de risco de erro para cada lado |
| 1 | Correção | Formatação, `clippy`, testes da engine e testes das ferramentas terminam sem falha, em uma cópia limpa do código |
| 2 | Robustez | 200 partidas rápidas contra a versão anterior terminam sem travamento, lance ilegal ou derrota por tempo |
| 3 | Teste barato | O critério escrito no próprio experimento foi cumprido, antes de gastar horas com partidas |
| 4 | Força | O [teste entre versões](../experiments/README.md#como-a-força-é-medida) aceita +10 Elo. Exceções abaixo |
| 5 | Adversário de fora | O match contra o [Stockfish limitado](../experiments/escada-stockfish/), em quatro níveis, não reprova |
| 6 | Lançamento | O arquivo a publicar é o mesmo da camada 5, e 80 partidas rápidas terminam sem defeito |

Uma correção de defeito, ou uma mudança que só prepara outra, não precisa provar ganho. Isso é registrado na camada 0, e na 4 basta o teste de −10 contra 0 Elo aceitar 0: não há sinal de que piore.

**Segundo teste de força.** Um experimento pode prever, antes das partidas, o que fazer se a técnica não mostrar ganho: um segundo teste, de −10 contra 0 Elo, com outro sorteio de aberturas. Ele serve para técnicas que são úteis também como preparação para outras. Só é jogado se já estava na configuração commitada e se o primeiro terminou pela própria regra, sem defeito e sem aceitar +10 Elo. As partidas do primeiro não contam no segundo, e os dois resultados ficam na ficha. Se aceitar 0, a técnica entra, anunciada como preparação, sem ganho comprovado. Se não, fica desligada: não há terceiro teste.

As camadas 0 a 4 testam a técnica. As 5 e 6 testam a versão candidata, já com o número novo e a técnica ligada. As duas precisam ter o mesmo `bench`, a contagem que identifica a engine.

## Quando uma camada reprova

| Onde | O que acontece |
|---|---|
| 1 | Corrige e roda de novo |
| 2 ou 6, ou um defeito nas partidas da 4 | Corrige o defeito e volta à camada 0 |
| 3 ou 4, sem o resultado esperado | A técnica fica registrada, mas desligada. Na 4, só depois do segundo teste, se ele estava previsto |
| 5 | Vai para **correção ou aperfeiçoamento**, abaixo |

**Correção ou aperfeiçoamento.** A causa da reprovação contra o Stockfish é investigada, e a engine muda: corrige-se um defeito ou melhora-se a técnica. A mudança é um experimento próprio, com hipótese e regra de parada, e passa por todas as camadas de novo, desde a 0. Isso só acontece uma vez por versão. **Se reprovar de novo contra o Stockfish, a técnica fica registrada, com o resultado publicado, mas desligada.** A ferramenta confere que a engine voltou a ter o `bench` de antes.

O aperfeiçoamento é escolhido com partidas entre versões, nunca com as partidas contra o Stockfish. Elas podem mostrar um defeito, mas não ajustar valores.

## Regras

- **Sem pular.** A ferramenta não roda uma camada se a anterior não passou.
- **Mudou a engine, volta ao começo.** Os resultados valem para um código. Se ele mudar, saem da ficha e vão para o histórico.
- **Sem repetir até passar.** Partidas só são refeitas depois de uma mudança na engine, de uma interrupção ou, contra o Stockfish, se outros programas usaram o computador.
- **Nada é apagado.** O que foi descartado fica no histórico da ficha, com o motivo.
- **Exceção só do autor,** escrita na ficha com o motivo.
- **Validação não treina.** As partidas destas camadas não entram em treino, escolha de rede nem ajuste de parâmetros.

## Como usar

```
tools/validate.py 1.7.0 start experiments/nome
tools/validate.py 1.7.0 run --cpus 0,2,4,6 --fastchess FASTCHESS --stockfish STOCKFISH --candidate REVISÃO --publish ARQUIVO
tools/validate.py 1.7.0 cheap "o que foi medido e por que passou"
tools/validate.py 1.7.0 correct experiments/nome-correcao "o que mudou"
tools/validate.py 1.7.0 off
tools/validate.py 1.7.0 status
```

`run` segue da primeira camada que falta e para quando uma reprova ou precisa de alguém: o resultado do teste barato, a versão candidata ou o arquivo a publicar. `--binary` usa um programa pronto no lugar de compilar a candidata.

As versões anteriores à 1.6.0 são de antes deste processo e não têm ficha. A 1.6.0 é a referência: as partidas dela contra o Stockfish definem as faixas de pontos das seguintes.
