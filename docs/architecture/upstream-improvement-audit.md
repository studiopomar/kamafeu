# Auditoria comparativa de evolução

Este documento transforma a comparação com OpenUtau, Cadencii, UTSU e TuneLab
em decisões específicas para o Kamafeu Studio. Não é uma cópia de código: as
ideias abaixo devem respeitar a arquitetura Rust, o formato APS e os contratos
de segurança já existentes.

## Diagnóstico

O Kamafeu já está forte no núcleo de síntese: fonemização contextual, timing
UTAU, cache, renderização concorrente, diagnóstico, Undo/Redo e vários formatos.
O maior risco atual não é falta de mais um algoritmo de resampling; é o custo de
revisar, comparar e reproduzir alterações em projetos reais.

| Referência | Padrão útil | Situação no Kamafeu | Próxima ação |
| --- | --- | --- | --- |
| OpenUtau | engines e extensões com contratos explícitos | catálogo WASM mostra versão, ABI, capacidades, permissões, limitações e incompatibilidades | ampliar instalação/atualização de pacotes sem editar diretórios manualmente |
| OpenUtau | renderização incremental e prévia rápida | cache por conteúdo, chunks numerados, cancelamento, origem e logs estão visíveis | integrar retry seletivo à UI e persistir estado de chunks |
| Cadencii | editor multifaixa orientado a tempo e engine | modelo multifaixa, stems e restauração de partes existem | separar barramentos e automação de mixagem por faixa |
| UTSU | frontend simples e portátil sobre engines UTAU | desktop, Android e WASM compartilham núcleo e matriz executável | ampliar mensagens de fallback antes de toda ação indisponível |
| TuneLab | pacote de engine/voz instalável e extensível | descoberta e validação de resamplers/plugins existem | fluxo de instalação, validação e atualização de pacotes sem editar diretórios manualmente |

## Ordem recomendada

### 1. Pacote de reprodução determinística — entregue

Criar um manifesto de render contendo versão do projeto, hash dos arquivos de
voz, engine/resampler, wavtool, parâmetros e versão do pipeline. O manifesto
deve acompanhar o cache e ser exportável junto com WAV/stems. Isso torna um
render reproduzível e explica por que duas prévias diferem.

### 2. Extensões com capacidades declaradas — entregue na ABI inicial

Expandir o manifesto de extensão para declarar `formats`, `phonemizers`,
`engines`, `effects`, permissões e versão mínima/máxima do ABI. A descoberta
deve mostrar capacidades e avisos antes da ativação; uma extensão incompatível
não deve desaparecer silenciosamente.

### 3. Revisão de projeto não destrutiva — entregue na camada de projeto/GUI

Usar as seções e snapshots já existentes para criar comparação por faixa/parte,
restauração seletiva e um diff de dados musicais. O diff deve incluir notas,
fonemas, expressões, pitch e referências de áudio, sem comparar somente o JSON
bruto.

### 4. Renderização operacional — parcialmente entregue

Exibir no painel de render: fila, progresso por parte, cache hit/miss, engine
usado, warnings e cancelamento. O resultado de uma falha já identifica a
nota/fonema, e o painel oferece retry de um intervalo isolado por meio de
`ProjectRenderer::retry_progressive_chunk`; permanece pendente persistir o
estado dos chunks entre sessões.

### 5. Compatibilidade multiplataforma — entregue como matriz verificável

Adicionar testes de contrato para desktop, Android e WASM: formatos que abrem,
operações de arquivo disponíveis, áudio e extensões permitidas. A UI deve
indicar a limitação antes de oferecer uma ação indisponível.

## Critérios de aceitação

- Um WAV exportado pode ser auditado e renderizado novamente com o mesmo plano.
- Uma extensão incompatível informa a versão e a capacidade ausentes.
- Uma alteração pode ser comparada e restaurada por parte sem apagar o projeto.
- Uma renderização interrompida pode continuar ou repetir somente os chunks
  inválidos.
- A documentação declara diferenças desktop/Android/WASM verificadas por teste.

## Fontes consultadas

- [OpenUtau](https://github.com/openutau/OpenUtau): plataforma aberta de síntese
  vocal, com suporte a resamplers e plugins.
- [UTSU](https://github.com/titinko/utsu): frontend multiplataforma compatível
  com voicebanks, arquivos e engines UTAU.
- [TuneLab](https://github.com/LiuYunPlayer/TuneLab): editor leve com múltiplos
  engines e formatos de projeto.
- Cadencii: referência histórica para editor de piano roll multifaixa e
  frontend de múltiplos sintetizadores; o repositório original não aparece
  consistentemente indexado nas fontes atuais.
