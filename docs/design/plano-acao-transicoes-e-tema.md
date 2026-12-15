# Plano de ação: transições vocais e legibilidade do editor

## Objetivo

Tornar a passagem entre fonemas e notas contínua e natural, sem consoantes
saltando de volume, cortes, estalos ou dupla aplicação de envelopes. Garantir
também que letras e fonemas permaneçam legíveis e que todas as cores editáveis
do tema sejam efetivamente usadas pela interface.

## Fases e critérios de aceite

### 1. Diagnóstico determinístico

- Registrar, por fonema, alias, posição, preutterance, overlap, `tail_intrude`,
  envelope, ganho de dinâmica e faixa usada no mixador.
- Separar três casos: nota adjacente, fonema interno da mesma nota e nota com
  silêncio entre elas.
- Reproduzir cada caso com fixture WAV sintético e com pelo menos um voicebank
  real antes de alterar parâmetros.

### 2. Timing e envelope

- Preservar `oto.ini` como fonte de preutterance/overlap quando houver dados
  calibrados.
- Aplicar crossfade de segurança somente a transições internas sem overlap
  calibrado, limitado pela duração real dos fonemas.
- Garantir que o envelope seja aplicado uma única vez: resampler/wavtool ou
  mixador, nunca os dois.
- Aceite: nenhuma descontinuidade acima do limite do fixture e nenhuma região
  de silêncio artificial na junção.

### 3. Loudness e articulação

- Fazer nivelamento RMS apenas dentro de overlap real e limitar o ganho para
  não transformar consoantes em eventos mais altos que as vogais vizinhas.
- Não nivelar o início de um fonema sem overlap comparando-o com o final da
  nota anterior.
- Aceite: a diferença de RMS entre os lados da junção fica dentro da margem
  definida pelo envelope, sem pico artificial.

### 4. Visualização

- Usar exclusivamente cores do `ThemeConfig` para letras, badges de fonemas,
  textos selecionados e textos secundários.
- Garantir contraste mínimo entre texto e fundo da nota, incluindo temas claro,
  escuro e personalizados.
- Aceite: alterar `text_primary`, `text_muted` ou `text_note_tag` muda o
  elemento correspondente sem reiniciar o editor.

### 5. Regressão e validação

- Adicionar testes unitários para cada geometria de transição.
- Adicionar teste de serialização/aplicação das cores do tema.
- Executar `cargo test --all-targets --all-features`, `cargo fmt --check` e
  `git diff --check` antes de cada entrega.

## Correções já aplicadas nesta rodada

- O mixador não faz `level matching` no caminho de fonemas sem crossfade real;
  isso evita o ganho artificial de até 1,5x em consoantes isoladas.
- O crossfade global agora é reservado para handoffs internos da mesma nota;
  entre notas diferentes, somente overlap calibrado ou override explícito gera
  intrusão temporal.
- O wavtool nativo aplica uma curva S de potência igual nos envelopes, alinhada
  ao caminho Galapagos, reduzindo mudanças abruptas de inclinação em ataques e
  releases curtos.
- O merge final não aplica mais nivelamento RMS automático; o envelope do
  wavtool é a única autoridade de energia na junção, evitando consoantes
  artificialmente altas.
- O texto das letras deixou de usar uma cor preta fixa e passou a usar
  `ThemeConfig::text_note_tag`.
- O cálculo da galley e a pintura final usam a mesma cor configurável, evitando
  que a edição do tema pareça não funcionar.

## Próximo foco técnico

Usar `renderer::timing::diagnostics` para instrumentar a resolução de timing e
comparar a energia nos limites `tail_intrude`/`overlap` dos fixtures CV, VC, VCV
e VCCV. Só depois dessa
medição ajustar os limites de crossfade, para não mascarar uma falha de
fonemização com ganho ou fade global.

## Validação com dados reais

- O voicebank `felinewasteland_jp_vcv_eff_roma_v3.5.1 2026-09-20` foi validado:
  956 entradas, 136 WAVs legíveis, nenhum arquivo ausente e nenhum timing
  inválido.
- Os projetos UST/USTX disponíveis nos Downloads foram aceitos pelo parser,
  mas suas letras não correspondem ao inventário desse voicebank e produziram
  render silencioso. Eles comprovam a estabilidade do pipeline, mas não a
  qualidade perceptiva das transições.
- O projeto `project.aps` do mesmo conjunto foi renderizado com 630 notas usando
  o wavtool nativo: WAV estéreo de 44,1 kHz audível, pico `0.8842`, RMS `0.1678`
  e nenhum sample clipped. O `ffmpeg astats` confirmou pico de `-7.51 dBFS` e
  RMS de `-16.61 dBFS`.
- A validação auditiva final permanece pendente de um projeto mínimo com letras
  compatíveis com um voicebank real; um resultado silencioso não será tratado
  como prova de transição suave.
