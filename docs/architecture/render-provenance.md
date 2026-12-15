# Manifesto de proveniência de render

Cada exportação headless pode gerar um arquivo `*.kamafeu.json` ao lado do
áudio. O manifesto explica quais entradas produziram o resultado e permite
comparar renders sem confiar em timestamps.

No `oto.ini`, cada uma das cinco colunas numéricas precisa estar presente.
Uma coluna presente e vazia tem valor zero, igual ao texto `0`; coluna ausente,
texto numérico inválido e valores não finitos são erros. Alias vazio mantém a
regra UTAU de usar o nome do WAV sem extensão.

Campos principais:

- `schema`: versão do formato do manifesto;
- `pipeline_version`: versão do pipeline de renderização;
- `project_fingerprint` e `voicebank_fingerprint`: identidades de conteúdo;
- `resampler`, `wavtool`, `options` e `effective_flags`: configuração final;
- `artifacts`: arquivos usados, cada um com fingerprint de conteúdo;
- `warnings`, `cache_hit` e `extensions`: diagnóstico operacional;
- `cache_hits` e `cache_misses`: contagem de cada evento observado por fonema;
- `extension_details`: ID, versão, origem e fingerprint do manifesto de cada
  extensão participante; a troca de bytes no mesmo caminho fica observável
  mesmo quando a versão declarada não muda;
- `timing_diagnostics`: resolução vocal por fonema.
- `timing_boundary_diagnostics`: RMS observado no início e no fim de cada
  fonema, quando o host capturou o log do render.
- `phoneme_renders`: contrato efetivo entre resampler e wavtool por fonema,
  incluindo comando, flags, alias de entrada, timing, taxas de amostragem e
  métricas de amplitude antes e depois do wavtool;
- `commands`: descrições textuais, ordenadas e sem execução, dos comandos de
  resampler e wavtool usados no render; caminhos e argumentos aparecem para
  auditoria, nunca são reencaminhados a um shell;

Um item de `timing_diagnostics` preserva os valores de origem (`oto_preutter_ms`
e `oto_overlap_ms`), alterações manuais (`*_delta_ms`) e o resultado efetivo
(`preutter_ms`, `overlap_ms`, `leading_ms`, `skip_over_ms`, `tail_intrude_ms` e
`tail_overlap_ms`). Assim é possível identificar se uma diferença veio do
voicebank, de um override ou de uma limitação geométrica automática.

Durante o render, o log `[Timing]` também contém uma linha
`boundary-rms phone='...' head=... tail=... window_ms=10.0` para cada fonema.
`head` e `tail` são o RMS das primeiras e últimas 10 ms do buffer após
resampler, wavtool e expressões; a janela é apenas observacional e não é
alterada pelo pipeline. O filtro `Timing` do terminal mostra essas linhas
junto com os diagnósticos geométricos. Valores muito baixos indicam possível
silêncio artificial; uma diferença grande entre `head` e `tail` deve ser
interpretada junto com `tail_intrude_ms`, `tail_overlap_ms` e o envelope, não
como uma correção automática de loudness. Sidecars antigos sem
`timing_boundary_diagnostics` são lidos como uma lista vazia.

Exemplo reduzido:

```json
{
  "schema": 1,
  "pipeline_version": "kamafeu-render-1",
  "timing_diagnostics": [
    {
      "index": 0,
      "position_ms": 0.0,
      "duration_ms": 350.0,
      "oto_preutter_ms": 30.0,
      "oto_overlap_ms": 10.0,
      "preutter_delta_ms": 0.0,
      "overlap_delta_ms": 0.0,
      "adjacent": false,
      "preutter_ms": 30.0,
      "overlap_ms": 10.0,
      "leading_ms": 30.0,
      "skip_over_ms": 0.0,
      "tail_intrude_ms": 0.0,
      "tail_overlap_ms": 0.0
    }
  ]
}
```

Consumidores devem ignorar campos desconhecidos e tratar
`timing_diagnostics` ausente como uma lista vazia. Isso mantém a leitura de
sidecars produzidos por versões anteriores.
O mesmo vale para `commands`: sidecars antigos são lidos com uma lista vazia.
Sidecars antigos também leem `phoneme_renders` como uma lista vazia.

Para listar junções que receberam intrusão temporal:

```sh
jq '.timing_diagnostics[] | select(.tail_intrude_ms != 0) |
  {index, position_ms, tail_intrude_ms, tail_overlap_ms}' \
  render.wav.kamafeu.json
```

Para comparar os diagnósticos de dois renders de forma estável:

```sh
jq -S '.timing_diagnostics' render-a.wav.kamafeu.json > a.timing.json
jq -S '.timing_diagnostics' render-b.wav.kamafeu.json > b.timing.json
diff -u a.timing.json b.timing.json
```

## Perfis de flags

Flags literais authored são preservadas e recebem os ajustes estruturados no
final da resolução. Os mapeamentos de expressão atualmente implementados são:

| Perfil | Gender | Breathiness | Observação |
| --- | --- | --- | --- |
| `straycat-rs` | `gN` | `B(50 + N/2)` para `N > 0` | `B50` é o neutro; um `B` existente é substituído quando a expressão é positiva |
| Hifisampler/Catalina | `gN` | `Hb(100 + 2N)`, limitado a `0..500` | `Hb100` é o neutro |
| Outros perfis UTAU | `gN` | `B` literal | flags desconhecidas permanecem intactas |

O comando final, incluindo a linha efetiva de flags, caminhos e engine, é
registrado em `commands` sem ser reexecutável pelo manifesto.

O mesmo manifesto pode ser inspecionado pelo CLI:

```sh
kamafeu provenance-info render.wav.kamafeu.json --json
```

## Cancelamento

O botão `Cancelar` do terminal de renderização sinaliza o worker de forma
cooperativa. A sinalização é verificada entre fonemas, durante a espera por
slots de resampler e antes da publicação de cada chunk. Exportações completas,
vocais e stems compartilham esse comportamento.

Um cancelamento retorna erro controlado, não gera notificação de sucesso e não
produz manifesto de render concluído. Arquivos parciais existentes no caminho
de destino nunca devem ser tratados como uma exportação válida; o usuário deve
removê-los ou escolher outro caminho antes de repetir o trabalho.
