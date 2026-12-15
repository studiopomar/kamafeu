# Linguagem visual do Kamafeu Studio

Status: guia, protótipos e aplicação incremental no piano roll. A aceitação
visual das alterações depende de inspeção na interface real.

## Intenção

A interface é uma ferramenta de edição para síntese vocal. O piano roll, as
curvas de expressão, os fonemas e os controles de transporte são o conteúdo
principal. A arte ajuda a identificar estados e orientar o olhar, sem disputar
atenção com notas, texto ou controles.

O Kamafeu deve recuperar o prazer de experimentar do UTAU antigo: abrir uma
frase, desenhar uma intenção e ter vontade de continuar. Utilidade, beleza e
acolhimento precisam aparecer juntos nos pequenos gestos da edição. O cuidado
visual deve dar espaço à voz e à personalidade de quem cria.

### Delicadeza no piano roll

- Curvas finas, contínuas e suaves; distinguir pitch base e vibrato sem halos
  largos que escondam o desenho da frase.
- Notas esguias com contornos delicados e espaço entre as linhas. Manter a área
  de interação confortável mesmo quando o corpo desenhado for menor.
- Pontilhados discretos nas subdivisões da grade; compassos e tempos mantêm
  traços contínuos para orientar a leitura musical.
- Pequenos pontos de edição em repouso, com destaque ao aproximar ou arrastar.
  A delicadeza do desenho não deve exigir precisão extra do mouse.
- Preservar letras, seleção e contraste nos temas claros e escuros. Refinamento
  se avalia também ao editar e ouvir uma frase, além da imagem parada.

Primeira aplicação: traços de pitch e vibrato mais finos, envelope em caminho
contínuo, subdivisões pontilhadas e corpo das notas com respiro vertical. Esta
etapa ainda exige inspeção visual na interface real nas condições abaixo.

Calafate é o codinome da linha 3.0.0+. Não define uma identidade visual. O nome
existente do preset “Calafate 3.0” é mantido por compatibilidade e não determina
a linguagem compartilhada descrita aqui.

## Regras visuais

- Preservar os valores de cor, nomes, descrições e configurações dos presets
  existentes. A linguagem comum está na composição, no desenho e na hierarquia,
  não em substituir paletas ou criar uma identidade separada para cada preset.
- Usar cores semânticas do tema para texto, bordas, seleção e estados. Reservar
  coral, âmbar, verde ou outras cores de destaque para informação funcional;
  ilustrações decorativas usam baixa opacidade e não simulam estados.
- Usar formas abstratas inspiradas em waveform, espectro, envelope e curva de
  pitch. Evitar texto dentro da arte e detalhes finos que desapareçam em escala
  compacta.
- Garantir contraste de texto de pelo menos 4,5:1 nas combinações da interface.
  Não depender só de cor para indicar reprodução, progresso ou erro.
- Manter o piano roll e seus alvos de interação limpos. Arte de estado fica em
  espaços vazios, cabeçalhos ou superfícies de espera, nunca sobre notas editáveis.

## Movimento

Movimento fica restrito a entrada, projeto vazio, reprodução e renderização.
Não há ambientação animada em loop durante a edição normal. A animação deve
reforçar um evento ou progresso, terminar quando o estado termina e evitar
flash, deslocamento amplo ou expansão que pareça interação disponível.

Usar as preferências atuais de animação, velocidade e redução de movimento. Com
movimento reduzido, mostrar diretamente o estado final ou progresso estático;
com animações desativadas, não agendar repintura para efeitos decorativos. O
movimento não pode esconder informação nem alterar resposta de controles.

## Auditoria do ponto de partida

O enum de temas em `src/gui/theme.rs` contém `CalafateEditorial`, `PomarNeon`,
`MelodyneGold`, `Cyberpunk`, `NordicSlate`, `MikanTeal`, `SolarizedDark`,
`CleanLight` e `Custom`. As paletas predefinidas incluem variantes claras e
escuras; os temas personalizados vêm do usuário. Os cinco PNGs existentes em
`assets/themes/` são referências de interface, não inventário completo dos oito
presets predefinidos.

O sistema já oferece política central de animação em `src/gui/animation.rs`,
configuração de velocidade e redução de movimento nas preferências, transições
de notificações e indicadores de reprodução/renderização. Existem também
efeitos pulsantes dependentes do tempo em elementos do piano roll/minimapa.
Essa implementação é o ponto de partida para uma integração posterior; a
política proposta acima reserva movimento a estados e elimina ambientação
contínua durante edição normal.

| Estado | Forma proposta | Movimento | Contrato visual |
| --- | --- | --- | --- |
| Abertura | marca e traço de waveform | entrada breve | cede lugar ao editor; não bloqueia ações |
| Projeto vazio | envelope amplo e espectro discreto | nenhum loop | convida a criar ou abrir; não cobre os comandos |
| Reprodução | playhead e waveform | playhead acompanha transporte | estado também identificável por ícone/texto |
| Renderização | envelope segmentado e indicador de progresso | progresso ligado ao trabalho real | percentual/estado permanece legível sem animação |

Os protótipos em `assets/visual-prototypes/` ilustram composição e hierarquia.
São independentes de tema e usam tokens CSS com valores de demonstração; a
integração deve resolver as cores pelos tokens reais de cada preset.

## Limites de escopo e aceitação futura

Não alterar áudio, valores, formato de projeto ou compatibilidade de temas
salvos. Não se prevê API pública. A integração deve ficar restrita aos arquivos
de estilo, animação, artes e documentação necessários.

Antes de aceitar integração, inspecionar a interface real nos temas claro e
escuro, escalas compacta e ampla e nos quatro estados acima. Confirmar que
redução de movimento remove efeitos não essenciais e que a edição normal
continua estática, legível e responsiva. Compilação não substitui aceitação
visual. O baseline conhecido inclui falhas locais WASM/WASI em
`scheduler_position_ms()` e ausência de compiladores cross de Linux e Android;
esses pontos devem ser anotados separadamente na matriz de build.
