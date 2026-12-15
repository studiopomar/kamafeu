# SDK de extensões WASM

Este documento descreve o contrato mínimo para criar uma extensão do Kamafeu
Studio. A primeira ABI é deliberadamente pequena: o host pode descobrir e
validar o módulo sem executar código com acesso implícito ao sistema.

## Estrutura

Uma extensão é uma pasta com `kamafeu-extension.json` e um entrypoint WASM:

```text
minha-extensao/
├── kamafeu-extension.json
└── plugin.wasm
```

Manifesto mínimo:

```json
{
  "id": "org.exemplo.meu-fonemizador",
  "name": "Meu Fonemizador",
  "version": "0.1.0",
  "api_version": 1,
  "abi_min_version": 1,
  "abi_max_version": 1,
  "kind": "phonemizer",
  "capabilities": ["phonemizer.pt-br"],
  "formats": [],
  "phonemizers": ["pt-br"],
  "permissions": [],
  "platforms": ["desktop", "wasm"],
  "limitations": ["requer um modelo compatível instalado"],
  "parameters": {
    "mix": {
      "kind": "number",
      "default": 1.0,
      "minimum": 0.0,
      "maximum": 1.0
    }
  },
  "entrypoint": "plugin.wasm"
}
```

Tipos disponíveis: `synthesis_engine`, `project_format`, `phonemizer`,
`effect`, `instrument`, `analysis`, `transform`, `preset` e `editor_panel`.
Cada parâmetro usa `kind` (`number`, `integer`, `boolean` ou `string`) e pode
declarar `default`, `minimum`, `maximum` e `required`. O catálogo expõe esses
dados sem executar o plugin.
`formats` e `phonemizers` são listas declarativas separadas de `capabilities`;
o catálogo pode filtrá-las sem carregar o WASM.
`limitations` é uma lista informativa exibida no catálogo e no consentimento;
ela não concede permissões nem altera os limites de sandbox do host. Cada item
deve conter texto não vazio; limitações em branco são recusadas na descoberta.
O campo `default` é um valor JSON e deve corresponder ao tipo declarado; limites
numéricos se aplicam somente a `number` e `integer`.
Antes de uma chamada, o host deve passar os valores por
`ExtensionManifest::validate_parameter_values`; chaves desconhecidas, campos
obrigatórios ausentes, tipos incorretos e valores fora da faixa são recusados.

## ABI mínima

O módulo deve exportar:

```wat
(func (export "kamafeu_extension_api_version") (result i32)
  (i32.const 1))
```

O retorno precisa ser `1` nesta versão. Imports WASM não são aceitos pela
verificação inicial; portanto, o módulo não pode abrir arquivos, iniciar
processos ou acessar a rede através do host.

Para plugins simples de análise ou preset, o host também oferece
`invoke_wasm_i32`, que chama um export nomeado com assinatura
`(i32) -> i32`. A função continua sujeita à política de permissões, ao limite
de fuel e à proibição de imports. O export de versão da ABI é validado antes
da chamada. Hosts que fornecem controles devem usar
`invoke_wasm_i32_with_parameters`; a validação do manifesto ocorre antes de
instanciar o módulo.

Para análise e transformação de dados, `invoke_wasm_bytes` chama um export com
assinatura `(i32) -> i64`. O retorno empacota o ponteiro nos 32 bits superiores
e o tamanho nos 32 bits inferiores; o módulo deve exportar a memória linear
`memory`. O host copia no máximo 1 MiB, valida os limites do buffer e nunca
expõe imports implícitos. O plugin é responsável por manter o buffer válido
até o retorno da função.

## ABI JSON v2 para análise de faixa

Plugins de análise também podem declarar `abi_min_version: 2` e
`abi_max_version: 2` e exportar `kamafeu_extension_alloc(i32) -> i32`,
`memory` e `analyze_json(i32, i32) -> i64`. O host serializa um contexto JSON de
até 1 MiB, solicita ao plugin um buffer, escreve os bytes nessa memória, chama
o export e valida a resposta como JSON. A faixa ativa enviada pela interface
contém `project_name`, `track_index` e `notes` (letra, nota, posição, duração e
PITD em cents), sem caminhos de arquivos nem áudio. A saída também tem limite
de 1 MiB. A política de imports proibidos, fuel e memória permanece a mesma.

O menu Plugins oferece `Analisar faixa ativa` para extensões de tipo `analysis`
que suportem ABI v2. A execução é acionada pelo usuário e começa com todas as
permissões negadas; análises que não precisam de acesso externo devem declarar
`permissions: []`.

## Ciclo de ativação

1. O catálogo lê e valida o manifesto sem executar o módulo.
2. O host mostra tipo, capacidades, versão e permissões solicitadas.
3. O usuário concede permissões individualmente, quando aplicável.
4. `verify_wasm_extension_with_policy` valida o arquivo, a política de
   permissões e a plataforma declarada; extensões incompatíveis não são
   ativadas.
5. O host registra a identidade da extensão no diagnóstico e na proveniência
   do render.

A política começa negando todas as permissões. Declarar uma permissão não a
	concede automaticamente.

## Capacidades e compatibilidade

Use identificadores minúsculos e estáveis, como `phonemizer.pt-br`,
`engine.utau`, `effect.reverb` ou `analysis.pitch-diagnostics`. A extensão deve
declarar apenas capacidades que realmente implementa. Uma extensão incompatível
deve continuar visível no catálogo com o motivo da incompatibilidade.
As plataformas aceitas são `desktop`, `android` e `wasm`; a restrição é
verificada novamente na ativação, não apenas durante a descoberta.

Na execução, o host aplica um orçamento determinístico de 100.000 unidades de
fuel, limite de 64 MiB por memória linear e limites de instâncias, memórias e
tabelas. Exceder esses limites aborta a chamada e produz um diagnóstico; o
plugin não recebe acesso implícito a arquivos, rede ou processos.

## Desenvolvimento e teste

Inspecione uma pasta local com:

```sh
kamafeu extensions ./extensions --json
kamafeu extensions ./extensions --json --verify-wasm
# somente quando o usuário tiver consentido explicitamente:
kamafeu extensions ./extensions --verify-wasm \
  --grant-permission read_voicebank
```

O teste de contrato deve cobrir manifesto válido, ABI incompatível, entrypoint
ausente, import WASM proibido, permissão não concedida e módulo válido.

Plugins nativos ficam fora da ABI inicial. Uma futura ABI só deve ser ampliada
com entrypoints versionados e testes de compatibilidade, sem alterar o
significado de campos existentes.

Há dois exemplos em `examples/extensions/`: `minimal/` é uma extensão de
análise WASM executável que retorna `hello`; `preset-basic/` declara dois
parâmetros de preset, sem entrypoint ou permissões. O segundo exemplo demonstra
descoberta e validação de metadados; o editor ainda não aplica presets de
extensão.

O menu **Plugins** também lista ferramentas integradas do Kamafeu. `Vocal para
APS — GAME` é uma delas: usa um backend externo que aceite `mvt midi`, gera uma
prévia das notas e salva um projeto APS com o áudio copiado ao lado do projeto.
O backend e o modelo não são embutidos no Kamafeu; o usuário escolhe o comando e
o ID/caminho do modelo. A transcrição estima notas, durações e afinação, não a
letra cantada. O campo de letra da prévia fornece somente um valor provisório
editável. Esse recurso executa no host nativo e não é um módulo WASM.

Exemplo do protocolo usado pelo catálogo:

```sh
mvt midi vocal.wav --model game-large --tempo 120 --formats csv --out ./saida
```

O CSV deve conter as colunas `onset`, `offset` e `pitch`; afinações podem ser
nomes de nota com cents, como `C4+17`, ou números MIDI fracionários. O Kamafeu
mantém a fração em `PITD` e apresenta a transcrição para revisão antes de criar
o arquivo. A instalação/modelos e seus termos são responsabilidade do backend;
confira os termos do modelo antes de baixá-lo.

O catálogo calcula `platform_compatible` usando o rótulo atual (`desktop`,
`android` ou `wasm`). Uma lista vazia mantém compatibilidade ampla; uma lista
não vazia deve conter explicitamente o destino desejado.
O catálogo CLI pode filtrar sem executar plugins:
`kamafeu extensions --format-filter ustx` ou
`kamafeu extensions --phonemizer-filter pt-br`.
As requisições de automação `Extensions` aceitam os mesmos campos
`format_filter` e `phonemizer_filter`.

A execução precisa ser explícita e pode ser feita pelo CLI selecionando o ID do
manifesto: `kamafeu extensions ./extensions --invoke-id org.exemplo.plugin
--invoke-export analyze --invoke-argument 0`. Para o ABI de buffers, acrescente
`--invoke-bytes`; o resultado inclui comprimento, UTF-8 e hexadecimal. Essa
operação exige as permissões com `--grant-permission` e nunca é acionada pela
descoberta normal.
Parâmetros podem ser enviados repetindo `--invoke-parameter chave=valor`; o
valor é interpretado como JSON quando possível e validado contra o manifesto
antes da instanciação WASM.
O protocolo de automação JSON Lines aceita os mesmos campos `invoke_id`,
`invoke_export`, `invoke_argument`, `invoke_bytes` e `invoke_parameters` no
comando `extensions`, retornando o mesmo formato estruturado.

Cada extensão descoberta também informa `entrypoint_status`: `available` indica
um `.wasm` presente no diretório do manifesto; `missing` indica um arquivo
declarado que não existe; `not_wasm` indica um entrypoint de outro formato; e
`not_declared` indica que o manifesto não declara entrypoint. Esses estados são
diagnósticos de descoberta e não executam o plugin.

Além da lista textual legada `diagnostics`, o catálogo JSON fornece
`diagnostic_records`. Cada registro contém `manifest_path` e `reason`, de modo
que uma GUI ou ferramenta de CI possa localizar um manifesto inválido sem
interpretar mensagens localizadas. Registros continuam presentes mesmo quando
outras extensões válidas foram descobertas.
