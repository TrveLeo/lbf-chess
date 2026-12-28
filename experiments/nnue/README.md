# NNUE: uma rede neural pequena avalia melhor que as nossas tabelas?

## Hipótese

Hoje a engine julga uma posição somando valores escolhidos à mão: quanto vale cada peça e quanto vale a casa em que ela está. Essa conta não vê relações entre peças, como um rei sem defesa ou um peão sem ninguém na frente.

Uma rede neural pode aprender essas relações com exemplos. A ideia é ensiná-la a dar, de relance, a nota que a engine só encontra depois de pensar. Com notas melhores no fim de cada linha calculada, a engine joga melhor.

O risco é o custo. Em um protótipo, a rede levou 77 ns por posição, o que deixaria a engine cerca de 13% mais lenta. Estimamos que isso custe uns 21 Elo: a rede precisa ganhar mais do que isso só para empatar.

## O que muda

NNUE quer dizer *efficiently updatable neural network*, rede neural que se atualiza com pouco trabalho: quando uma peça se move, só a parte da conta ligada a ela é refeita. A técnica é conhecida. A rede, os dados e o programa de treino são nossos.

| Parte | Escolha |
|---|---|
| Entrada | 768 sinais: tipo de peça, cor e casa |
| Pontos de vista | Dois: o de quem joga e o do adversário |
| Camada do meio | 128 neurônios por ponto de vista. Cada valor é limitado entre 0 e 1 e elevado ao quadrado |
| Saída | Um número: a nota da posição |
| Tamanho | 98.689 números aprendidos |

Na engine, a rede é a opção `NNUE`. Com ela desligada, o `bench` deve ser 385.200, igual ao da 1.2.0. A busca não muda.

## Dados

Só partidas da LBF Chess contra ela mesma, sem notas de outra engine nem partidas de terceiros.

| Item | Valor |
|---|---|
| Partidas | 140.000, cerca de 10 milhões de posições úteis |
| Quem joga | Versão 1.2.0 dos dois lados |
| Esforço | 20.000 posições visitadas por lance, uns 5,7 meios-lances de distância |
| Começo | 8 meios-lances sorteados. Se um lado já sai com mais de 3 peões de vantagem, sorteia de novo |
| Fim antecipado | Vitória quando a nota passa de 15 peões por 6 meios-lances seguidos ou quando há mate forçado |
| Fora do treino | Posições em xeque, com captura ou promoção como melhor lance, ou com mate forçado. Nelas, calcular importa mais que julgar |
| Guardado | A posição, a nota da busca e o resultado da partida |
| Semente | 101 |

Para repetir, com o código do commit `fd9c6bb` (a mesma semente gera os mesmos dados em qualquer computador):

```
cargo run --release --example selfplay -- matches/nnue-dados-1 140000 101
```

## Treino

O programa de treino é escrito em Rust, sem biblioteca de IA.

- **O que a rede aprende:** uma mistura de 70% da nota da busca e 30% do resultado da partida. As duas viram um número de 0 (derrota) a 1 (vitória). A curva que converte a nota é ajustada aos resultados das partidas de treino, uma vez, antes do treino.
- **Partidas separadas:** 5% delas, as de número múltiplo de 20, nunca entram no treino. A divisão é por partida porque posições da mesma partida são parecidas demais.
- **Método:** Adam, em grupos de 16.384 posições. A taxa de aprendizado e a duração do treino são escolhidas pelo erro nas partidas separadas, nunca por partidas contra outra versão.
- **Conferência da matemática:** os gradientes são comparados com uma medida direta, e um treino pequeno é repetido no PyTorch.

## Antes das partidas

Três verificações, nesta ordem:

1. **Mesma nota:** a engine e o programa de treino dão a mesma nota às mesmas posições.
2. **Prevê melhor:** nas partidas separadas, o erro médio da rede é menor que o da avaliação atual, com a mesma mistura como resposta certa. O intervalo de 95% da diferença, calculado por partida, não pode incluir o 0.
3. **Sem defeito:** cerca de 200 partidas rápidas, sem travamento nem lance ilegal. Elas não dizem nada sobre força.

Se a primeira ou a terceira falhar, há um defeito: corrigimos e repetimos. Se a segunda falhar, a rede conta como reprovada, sem partidas.

## Regra de decisão

Teste SPRT contra a versão anterior, com o mesmo tempo para os dois lados: 0 contra +10 Elo, 5% de risco de erro para cada lado, limite de 10.000 partidas, 5 segundos por lado mais 0,05 por lance.

- **Funcionou:** o teste aceitou +10 Elo. A rede entra na engine, e a primeira aprovada vira a versão 1.3.
- **Não funcionou:** o teste aceitou 0 Elo, ou seja, não há evidência do ganho mínimo procurado.
- **Inconclusivo:** chegou ao limite sem decidir. A rede não entra.

Se alguma partida terminar por travamento, lance ilegal ou tempo, o resultado não vale: corrigimos o defeito e repetimos.

## Quando parar

São no máximo três gerações. Cada rede aprovada joga as partidas que ensinam a seguinte, com a mesma receita e outra semente.

- **Se a primeira não passar:** uma única revisão, escrita aqui antes de ser testada. Se ela também não passar, o experimento termina, e o resultado negativo é publicado.
- **Se a segunda ou a terceira não passar:** o experimento termina com a última rede aprovada.
- **No fim:** a melhor rede enfrenta a versão 1.0, para medir o caminho todo. Essa medida não muda a decisão.

Usar notas do Stockfish seria outro experimento, com registro próprio.

## Resultado

*A preencher depois das partidas.*

## Por quê

*A preencher: erro nas partidas separadas, posições por segundo e distância.*

## Limites

*A preencher: o que este resultado não permite concluir.*
