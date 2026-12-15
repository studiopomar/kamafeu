# Barra para a primeira versão estável

Este documento define o que a equipe precisa aceitar antes de promover uma
release candidata a estável. A existência de um binário ou um build verde não
significa que esses critérios funcionais foram aceitos.

## Escopo da promessa

A promessa inicial cobre o desktop principal em Windows x64, macOS ARM64,
macOS Intel x86_64 e Linux x86_64. O fluxo garantido é abrir e salvar projetos,
editar notas e fonemas, ouvir a prévia e exportar áudio. O conjunto candidato de
formatos para aceitação é `.aps`, `.ustx`, `.ust` e `.mid`/`.midi`, que devem ser
exercitados com fixtures compatíveis antes da promoção. `.ufdata`, `.svp`,
`.vsqx` e `.kfv` continuam formatos de intercâmbio/recursos experimentais até
terem fixtures e conversão de ida e volta aceitas.

Copaíba, KAMUSE, KFV2 e demais ferramentas autorais recentes são experimentais
até concluírem validação funcional própria. Android, WASM, ARM desktop e Linux
musl não integram a promessa inicial.

Tainah é WORLD-only: erros não podem trocar silenciosamente para SOLA ou outro
motor. O build de sua biblioteca, os testes de ABI e os testes de mapa temporal
são gates técnicos, mas a aceitação do motor depende também de render real e
escuta comparativa controlada. Até essa rodada ser registrada, a qualidade
perceptiva de Tainah permanece pendente e ele não deve ser anunciado como motor
estável por padrão.

## Gates automatizados

O workflow `Build & Publish Release Binaries` deve bloquear a publicação se
falhar qualquer um destes alvos: Windows x64, macOS ARM64, macOS Intel ou Linux
x86_64. Esses alvos precisam compilar, empacotar e passar por smoke test de
inicialização do executável empacotado. Os alvos secundários são best-effort e
não ampliam a promessa de suporte.

CI compila Tainah WORLD, executa os testes de round-trip de formatos, contratos
de drivers e engines e agora verifica a gravação, leitura e colisão de nomes dos
snapshots APS de recuperação. Os testes ainda não simulam o intervalo de
autosave da interface nem recuperação após encerramento inesperado; esses casos
permanecem na aceitação manual. Os checks de ABI WORLD e o smoke de CLI não
substituem a aceitação auditiva de Tainah. O smoke test de inicialização dos
pacotes tampouco valida o fluxo da interface ou a troca de dispositivos de áudio.

## Aceitação manual do release candidate

Para cada plataforma suportada, registrar versão do sistema, versão do app,
projeto mínimo e logs e conferir:

- abrir, editar notas e fonemas, salvar, fechar e reabrir sem perda;
- desfazer e refazer as edições;
- pré-visualizar e exportar áudio;
- recuperar o projeto após encerramento inesperado e validar autosave;
- lidar com projeto longo, voicebank ausente, áudio inválido e render
  interrompido sem travar nem corromper o projeto;
- trocar o dispositivo de áudio e voltar a ouvir a prévia.

Manter fixtures pequenas e voicebanks autorizados para a validação. Para
aprovar Tainah, guardar renders WORLD reais e o resultado da escuta comparativa
com a referência escolhida. Falhas devem ter passos reproduzíveis e ser
resolvidas antes da promoção.

Modelo de relato:

```text
Versão:
Sistema e arquitetura:
Etapas para reproduzir:
Projeto mínimo ou fixture:
Resultado esperado:
Resultado observado:
Logs/anexos:
```

## Publicação

Publicar primeiro como release candidate/pré-release para testadores. Promover
a estável somente quando os quatro gates de plataforma passam, os cenários
essenciais não perdem dados nem travam e os renders cuja qualidade é prometida
foram ouvidos e aceitos. Anexar `SHA256SUMS.txt`, instruções de instalação e
recuperação, e um modelo de relato contendo versão, sistema, projeto mínimo e
logs. A automação atual sempre publica tags `v*` como pré-release; a promoção
para estável ainda exige uma etapa explícita de release e não ocorre por esse
workflow.
