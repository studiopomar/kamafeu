# Extensões do Kamafeu Studio

O catálogo de extensões lê 'kamafeu-extension.json' antes de executar qualquer
entrypoint. A descoberta é somente leitura: encontrar uma extensão não concede
as permissões solicitadas.

Exemplo mínimo:

~~~json
{
  "id": "org.example.voice-engine",
  "name": "Example Voice Engine",
  "version": "1.0.0",
  "api_version": 1,
  "abi_min_version": 1,
  "abi_max_version": 1,
  "kind": "synthesis_engine",
  "capabilities": [
    "engine.utau",
    "engine.pitch_bend"
  ],
  "permissions": [
    "read_voicebank",
    "write_render_cache"
  ],
  "limitations": [
    "não suporta voicebanks DiffSinger"
  ],
  "entrypoint": "engine.wasm"
}
~~~

Campos:

- 'id': identificador único em formato reverso, com segmentos minúsculos.
- 'version': versão da extensão, independente da versão da API.
- 'api_version': versão do contrato aceito pelo Kamafeu.
- 'abi_min_version' e 'abi_max_version': intervalo inclusivo da ABI suportada.
  Se omitidos, 'api_version' é tratado como intervalo exato.
- 'kind': 'synthesis_engine', 'project_format', 'phonemizer', 'effect' ou
  'instrument', 'analysis', 'transform', 'preset' ou 'editor_panel'.
- 'capabilities': identificadores do que a extensão oferece.
- 'permissions': identificadores dos recursos que a extensão solicita. São
  metadados declarativos; o host deve aprovar e aplicar a política antes de
  ativar a extensão.
- 'limitations': limitações informativas exibidas no catálogo e antes do
  consentimento. Nunca concedem permissões nem alteram o sandbox.
- 'platforms': restrições opcionais como 'desktop', 'android' e 'wasm'. Um
  conjunto vazio significa que o manifesto não declara restrição.
- 'entrypoint': caminho relativo dentro do diretório da extensão. Caminhos
  absolutos e segmentos '..' são rejeitados.

Os nomes de capacidades e permissões aceitam apenas letras minúsculas, números,
ponto, hífen e sublinhado. Campos novos são opcionais para manter manifests
anteriores compatíveis.

Para inspecionar o catálogo:

~~~sh
kamafeu extensions ./extensions --json
~~~

O resultado inclui 'api_version', 'capabilities', 'permissions' e diagnósticos
de manifests inválidos ou duplicados. A verificação WASM continua sendo uma
etapa separada e explícita.

## Extensões persistidas em projetos

O APS registra ID, versão, origem e fingerprint do manifesto das extensões
associadas ao projeto. Ao reabrir um projeto, compare essas referências com o
resultado de `discover()` usando
`extensions::diagnose_project_extensions`. A função não executa WASM e produz
diagnósticos separados para extensão ausente, versão diferente ou manifesto
alterado. A GUI deve manter a referência visível e oferecer consentimento ou
reinstalação; não deve substituir silenciosamente a extensão.

O host atual aceita módulos WASM sem imports: a extensão não recebe acesso
implícito a arquivos, processos, rede ou áudio. A descoberta nunca executa o
entrypoint. Permissões são declarações e só podem ser concedidas por uma
política explícita do host.

`ExtensionPermissionPolicy` começa negando todas as permissões. O aplicativo
deve carregar o consentimento do usuário e fornecer somente os identificadores
aprovados à verificação/ativação; uma extensão nunca pode auto-conceder o que
declarou no manifesto.

Extensões devem exportar `kamafeu_extension_api_version() -> i32`. A ABI será
expandida somente por versões compatíveis e cada novo entrypoint terá teste de
contrato. Plugins nativos ficam fora da primeira versão pública.

O host entrega ao engine a linha final de flags depois de mesclar os escopos do
projeto, faixa, perfil de render e nota/fonema. Um engine não deve presumir que
a linha contenha apenas flags conhecidas: tokens desconhecidos são preservados.
Ferramentas de edição devem usar `set_utau_flag` para mudanças estruturadas e
manter a string literal para tokens proprietários de cada resampler.

Para extensões que inspecionam o plano vocal, `RenderPhone` já contém os
valores efetivos de envelope, vibrato e pitch/portamento. Um override de
fonema tem precedência sobre o valor da nota somente para o campo que ele
declara; isso permite plugins de análise e transformação trabalharem sem
reimplementar a resolução de herança.
