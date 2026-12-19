# Como o Bartender oculta ícones com monitor externo

**Pergunta do dono (18/12/2026).** O que o Bartender usa para manter ícones ocultos também com monitor externo, Spaces separados e duas ou mais telas?

**Resposta curta.** Não consegui confirmar o mecanismo interno do Bartender. A documentação oficial do fabricante não o nomeia, e, seguindo uma orientação recebida durante a pesquisa, não inspecionei o binário. A documentação descreve, porém, sintomas no macOS 27 parecidos com os de dois projetos abertos que usam uma restrição privada do sistema: a lista de apps permitidos do modo de avaliação (`MenuBarClientCore`). Com essa restrição, o próprio macOS remove os ícones dos apps não permitidos sem depender da largura de cada tela. A semelhança é uma **hipótese candidata a teste** sobre o Bartender 7 no macOS 27, não uma confirmação: sintomas parecidos podem ter causas diferentes. No macOS 26 e anteriores, não há fonte que diga como o Bartender oculta; ver seção 5.

## Escopo, método e o que faltou

- Fontes: páginas públicas de macbartender.com, issues e PRs públicos no GitHub e código aberto de licença compatível com leitura. Tudo foi acessado em **18/12/2026**. Os trechos do fabricante são citações curtas com atribuição. O código aberto é descrito, sem copiar trechos.
- **Não feito:** inspeção do binário do Bartender. Uma tentativa parcial de download foi interrompida e o arquivo parcial foi apagado sem ser aberto. Nenhuma afirmação abaixo vem do binário.
- **Observação em execução:** o Bartender não está instalado nem rodando nesta máquina. Não houve leitura de janelas nem da árvore AX dele. Mesmo quando feita, essa observação distingue efeitos (item sem janela, item fora da tela), mas não identifica com certeza a API interna usada. Também não há monitor externo aqui (macOS 27.0.1, só a tela interna, segundo a investigação anterior em [investigacao-ocultar-multi-monitor.md](investigacao-ocultar-multi-monitor.md)).
- Graus de certeza usados: **confirmado** (a fonte diz isso explicitamente), **indício** (comportamento publicado que aponta para uma técnica sem nomeá-la) e **inferência** (dedução minha a partir de indícios).

## 1. O que está comprovado sobre o Bartender (fonte oficial)

| # | Afirmação | Fonte | Certeza |
|---|---|---|---|
| B1 | A Acessibilidade serve para mover e organizar itens: "Bartender needs Accessibility permissions to move your menu bar items". | [Bartender 5 – Permissions](https://www.macbartender.com/Bartender5/PermissionInfo/) | confirmado (v5) |
| B2 | A Gravação de Tela serve para ler as imagens dos itens: "reads your menu bar items so it can show the correct image for each item. The only area Bartender reads is the menu bar." | mesma página; [Purple menu bar item](https://www.macbartender.com/Bartender5/ScreenCaptureMenuBarItem/) | confirmado (v5) |
| B3 | A Gravação de Tela é opcional no v7. Sem ela, o app "will just show app icons instead of snapshots". As capturas ficam "cached on disk". Logo, a captura não é requisito do mecanismo de ocultação. | [Meet Bartender 7](https://www.macbartender.com/Bartender7/Blog/meet-bartender-7/), [Bartender 7](https://www.macbartender.com/bartender7/) | confirmado |
| B4 | O Bartender 6 no Tahoe (26) "periodically moves your mouse to keep your menu bar layout in check". O fabricante diz que o Bartender 7 "never moves or interrupts your mouse". | [Suporte](https://www.macbartender.com/Bartender6/support/) | confirmado |
| B5 | No macOS 27, a ocultação é **por app**: "When an app has multiple bar items, you can re-arrange them independently, but hiding any of them will hide all of them." A versão 7.0.4 acrescenta "an explanation of how macOS 27 hides or shows every menu bar item from an app together". | [Notas do v7](https://www.macbartender.com/Bartender7/release_notes/), [Prévias Golden Gate](https://www.macbartender.com/goldengate/releases/) | confirmado (comportamento), e o fabricante atribui o limite ao próprio macOS |
| B6 | Problemas do macOS 27 corrigidos ou listados: o relógio não abria a Central de Notificações com itens ocultos (corrigido em 7.0.5 e 7.3.0); "Some apps, like iStat menus, don't currently work with Bartender, and are automatically hidden"; alguns itens do sistema só podem ser ocultados atrás de uma flag, porque isso "will prevent system UI like the volume pop-up from correctly working". | Notas do v7 e prévias | confirmado (sintomas) |
| B7 | Itens ocultados pelo usuário nos ajustes da Central de Controle aparecem numa seção "Disabled Items". "Bartender cannot show/hide any item you've hidden in Control Center." A versão 7.1.0 traz "Improved permission recovery when macOS stops allowing changes to Control Center settings". | Prévias (Beta Four, Preview Three), notas 7.1.0 | confirmado (texto); o significado técnico é inferência |
| B8 | Existem dois métodos de ocultação, **Standard Mode** e **Compatibility Mode**. "In Compatibility Mode, temporarily revealed menu bar items are hidden again when you quit Bartender, restart it, or switch hiding methods." | Notas 7.3.0 | confirmado (existência); diferença técnica não documentada |
| B9 | Várias telas: "On macOS 27, menu bar items stay visible on a wider display even when they don't fit on your MacBook. Bartender adjusts when you connect or disconnect a display." Também há presets automáticos por monitor ou combinação de monitores e correções de restauração "including setups with multiple displays". | Notas 7.3.0, 7.1.0 e 7.0.0 | confirmado (comportamento) |
| B10 | O Bartender 7 roda no macOS 26 Tahoe e no 27 Golden Gate. As primeiras prévias eram só para o 27. | [Bartender 7](https://www.macbartender.com/bartender7/), prévias | confirmado |

**Não encontrei em nenhuma página oficial:** o nome de uma API (pública ou privada), qualquer menção a "Displays have separate Spaces" e uma explicação de como a ocultação se propaga entre barras. A permissão "Menu Bar Access" citada nas prévias também não é definida. Ela pode ser só o nome que a interface dá à Acessibilidade.

## 2. Resposta à pergunta do maestro: Acessibilidade e captura viram ocultação em cada barra?

- **Captura:** não é requisito do mecanismo de ocultação. Desde o v7, é opcional e só alimenta imagens (B3). Certeza: **confirmado**.
- **Acessibilidade:** a fonte oficial liga essa permissão a *mover e organizar* (B1). Nenhuma fonte oficial diz que ela, sozinha, oculta itens em cada barra. Certeza: **não confirmado**.
- No macOS 26 e anteriores, a técnica pública conhecida combina dois passos. O app arrasta o item com Cmd para o lado de um separador próprio (eventos sintéticos, com Acessibilidade). Depois, esse separador cresce e empurra para fora tudo o que está à sua esquerda. O movimento de mouse do Bartender 6 (B4) é compatível com o arraste. Que o Bartender oculte pelo separador é **inferência**, sem fonte oficial.
- No macOS 27, a ocultação é por app e atribuída ao sistema (B5). Uma hipótese candidata a teste é que esse limite venha de um pedido ao macOS para retirar apps, e não de deslocamento por separador. Ela não está demonstrada: outras causas também poderiam agrupar itens por app. Certeza: **hipótese** (ver seção 3).
- Em duas telas: se o pedido ao macOS for por app, a retirada vale em todas as barras, porque a lista é global. B9 mostra que, além disso, o Bartender reage a cada tela para decidir o que cabe. Que a retirada seja global no Bartender é **inferência**; nos projetos abertos da seção 3, é **indício documentado em teste**.

## 3. Projetos abertos que reproduzem o comportamento (outros apps, não o Bartender)

| Projeto e licença | Técnica | Fonte | Certeza sobre o projeto |
|---|---|---|---|
| Hidden Bar, MIT | **macOS 27, distribuição direta.** A seção de cada app é lida por AX. Os apps visíveis vão para uma lista de permitidos, aplicada pelas classes privadas `MBAssessmentModeConfiguration` e `MBAssessmentModeAssertion` do framework privado `MenuBarClientCore`, carregado em tempo de execução. O macOS retira os demais apps e refaz a barra sozinho, "so the result does not depend on display width, the notch or the frontmost app's menus". Limites documentados: oculta por app; itens do sistema ficam sempre visíveis; o relógio deixa de abrir a Central de Notificações; some a cápsula que indica uso de câmera ou microfone; apps fora de uma pasta Applications (o projeto cita o iStat Menus) somem mesmo quando permitidos. | [NativeVisibilityEngine.swift @60449e8](https://github.com/consolelabs/hidden/blob/60449e8a787ce545a6ac7d40c8519ca04bad994d/hidden/Features/StatusBar/Engine/NativeVisibilityEngine.swift#L10-L74), [HBNativeVisibilityShim.m @60449e8](https://github.com/consolelabs/hidden/blob/60449e8a787ce545a6ac7d40c8519ca04bad994d/hidden/Features/StatusBar/Engine/Native/HBNativeVisibilityShim.m#L23-L85) | confirmado (código) |
| Hidden Bar: o limite do macOS 27 | O PR #397 relata, com medição em hardware, que no 27 cada status item tem janela própria e que um item com comprimento perto de **metade da largura da tela** é descartado, em vez de limitado como no 26. Sem a ocultação nativa, um único comprimento não funciona em telas de larguras diferentes (PR #400). | [#360](https://github.com/consolelabs/hidden/issues/360), [#397](https://github.com/consolelabs/hidden/pull/397), [#400](https://github.com/consolelabs/hidden/pull/400) | indício (relato com medição) |
| Hidden Bar: várias telas | O PR #400 foi testado com uma tela interna de 3.456 pt e uma externa de 2.560 pt. O PR #422 projeta a fronteira em cada tela e mantém um app visível em todas as barras se ele estiver do lado visível em qualquer uma. O PR registra: "does not claim independent per-display visibility choices for the same app". A conferência visual final ficou pendente. | [#400](https://github.com/consolelabs/hidden/pull/400), [#422](https://github.com/consolelabs/hidden/pull/422) | indício |
| FoldBar (williamjinq), GPL-3.0 | Também é só para o macOS 27 e pede Acessibilidade. O README diz que usa "a private macOS interface that may change between OS builds", que o multi-monitor "is not exhaustively tested" e que mudanças de tela revelam tudo. O PR #400 do Hidden Bar credita a documentação do FoldBar pela direção do modo de avaliação. Não li nem descrevo o código. | [README @0fc84b3](https://github.com/williamjinq/FoldBar/blob/0fc84b3032b77d615496a558c88f30de4cebfc17/README.md) | confirmado (README) |
| Ice, GPL-3.0 | O separador expande até 10.000 pt, o arraste é feito com Cmd via CGEvent, CGS privado serve para inventário e a Ice Bar usa captura. Issues públicas mostram falhas com monitores externos e com "Displays have separate Spaces" desligado. Não encontrei no Ice um motor equivalente para o macOS 27 na revisão estudada. | [ver viabilidade-ocultacao-real.md](viabilidade-ocultacao-real.md); issues [#96](https://github.com/jordanbaird/Ice/issues/96), [#383](https://github.com/jordanbaird/Ice/issues/383), [#849](https://github.com/jordanbaird/Ice/issues/849), [#1034](https://github.com/jordanbaird/Ice/issues/1034) | confirmado (código e issues), sem descrever código GPL |

**Sintomas parecidos entre o Bartender 7 no 27 e o motor por lista de permitidos** (cada linha compara o texto oficial com o código do Hidden Bar; sintoma não é causa):

| Sintoma | Bartender (oficial) | Hidden Bar, lista de permitidos |
|---|---|---|
| Ocultar um item oculta todos os itens do app | B5 | sim |
| O relógio não abre a Central de Notificações enquanto há itens ocultos | corrigido em 7.0.5 e 7.3.0 | limite documentado (#410), contornado no próprio app |
| O iStat Menus some ou não funciona | B6. O fabricante diz que certos apps ocultam os próprios itens; a causa no Bartender não é descrita | #521 atribui ao local de execução (fora de Applications) |
| Ocultar itens do sistema quebra outras partes da UI do sistema | B6 | itens do sistema ficam fora da lista |
| O limite é atribuído ao macOS 27 | B5 | idem |

Esses sintomas tornam plausível, como hipótese candidata a teste, que o Bartender 7 no 27 use a mesma restrição do sistema ou outra próxima. Não provam isso: o iStat, por exemplo, tem explicações diferentes em cada fonte. A certeza é de **hipótese, não confirmada**. O "Compatibility Mode" (B8), que volta a ocultar depois que o app é reaberto, e as menções aos ajustes da Central de Controle (B7) sugerem um segundo método, persistente, talvez apoiado nos ajustes por app de "Permitir na barra de menus". Isso é **inferência fraca**.

## 4. Observação em execução

Não foi feita. O Bartender não está instalado nem rodando, e não há monitor externo. Só com a tela interna, o máximo que esta máquina mostra é o que já está em [viabilidade-ocultacao-real.md](viabilidade-ocultacao-real.md#prova-local-e-limites): o inventário AX lê as barras dos apps. Para provar o que o Bartender faz em duas telas, o dono teria de rodar o Bartender e permitir uma leitura somente leitura de `CGWindowListCopyWindowInfo` (owner, layer, frame, onscreen) e da árvore AX nas duas telas, com o app recolhido e expandido. Se um item oculto **não tiver janela** em nenhuma das duas barras, a hipótese de retirada pelo sistema ganha força. Se a janela existir com X fora da tela, a hipótese de deslocamento ganha força.

## 5. Síntese

| Afirmação | Certeza |
|---|---|
| O Bartender move itens com Acessibilidade e captura imagens com Gravação de Tela; a captura não oculta. | confirmado |
| No macOS 27, o Bartender oculta por app, e o fabricante atribui esse limite ao macOS. | confirmado |
| No 27, o Bartender usa a lista de permitidos do modo de avaliação (`MenuBarClientCore`). | hipótese candidata a teste (sintomas parecidos com o Hidden Bar) |
| No 27, a ocultação vale para todas as barras por ser global no sistema, e por isso funciona com monitor externo e Spaces separados. | inferência; indício nos testes de duas telas do Hidden Bar |
| No 26 e anteriores, o Bartender oculta alargando um separador depois de arrastar com Cmd. | inferência fraca (só o movimento de mouse do v6 é oficial; as notas 7.3.0 também registram correções de ponteiro puxado e de itens movidos por Cmd-drag no Tahoe, o que vai além do relato do v6, mas não prova o mecanismo de ocultação) |
| O Compatibility Mode usa os ajustes persistentes de visibilidade por app do sistema. | inferência fraca |
| O Bartender usa SkyLight/CGS, CGEventPost ou ScreenCaptureKit. | não verificado (exigiria olhar o binário) |

Os dados do próprio Pinscher apoiam o limite do 27. O commit `10aa2e0` mediu, numa tela de 2.056 pt, que 950 pt empurravam os itens e 1.020 pt deixavam de funcionar. Isso dá cerca de metade da tela, como relata o PR #397 do Hidden Bar. Logo, no 27 nenhum comprimento único de separador serve para telas de larguras diferentes. Certeza: **indício forte**, com duas medições independentes.

### Caminho para o Pinscher (não implementado)

| Caminho | Resolve 2+ telas? | APIs e permissões | Riscos | Mac App Store | Esforço |
|---|---|---|---|---|---|
| **A. Separador atual com limite por tela** | Provavelmente não no 27: o limite de cerca de 50% vale por tela, e não se demonstrou um comprimento único que sirva para todas. O limite por tela, sozinho, não prova que não exista interseção de comprimentos que funcionem; isso pede teste com monitor externo. Parcial no 26. | Públicas, sem permissão | Ícones restantes na tela larga ou itens perdidos na estreita | Sim: não se identificou impedimento, mas sandbox e revisão ainda se aplicam | P (já está feito) |
| **B. Lista de permitidos do modo de avaliação (macOS 27)** | Provavelmente sim, por ser global. Granularidade por app. | **API privada** (`MenuBarClientCore`) + **Acessibilidade** para ler as seções | Risco de incompatibilidade em atualizações do macOS. Segundo o código do Hidden Bar: o relógio segue visível, mas o clique pode falhar ao abrir a Central de Notificações; a cápsula com o nome do app que usa câmera ou microfone some, e o ponto de privacidade permanece; apps fora de Applications somem. Precisa de recuperação se o Pinscher travar; não existe no 26 | **Não**: a regra 2.5.1 exclui o uso de API privada no binário submetido | G |
| **C. Ajustes do macOS, "Permitir na barra de menus" por app** | A Apple confirma o ajuste manual por app, mas não documenta a abrangência com duas telas | Interface do sistema; manual pelo usuário. Não se demonstrou que automatizar exija preferências privadas da Central de Controle; não foi verificado. | A versão manual é segura; a automática não foi avaliada | Manual: sim; automática: não avaliada | P (orientar) / G (automatizar) |
| **D. Segunda barra (cópias por captura)** | Mostra itens numa tela escolhida, mas não oculta os originais | ScreenCaptureKit + Gravação de Tela + Acessibilidade | Privacidade; não resolve a ocultação | Talvez, com revisão; exige consentimento e indicação de captura (regra 2.5.14) | M |

**Recomendação.** Pela evidência atual, o caminho B é o candidato mais forte para ocultar de verdade no macOS 27 com várias telas. Não está demonstrado que seja o que o Bartender usa. Ele usa **API privada e uma permissão nova (Acessibilidade) no caminho de ocultar**. Isso tira o Pinscher da Mac App Store e contraria a promessa atual de um modo básico sem permissões. **É decisão do dono.** Se ele aprovar, o caminho deve ficar num adaptador opcional e isolado em `platform/`, com a política em `core`: lista por app, falha aberta (expandir) quando a API não existir, liberação garantida ao sair ou travar, e preservação do relógio e do indicador de câmera e microfone, seguindo os critérios de ameaça de [viabilidade-ocultacao-real.md](viabilidade-ocultacao-real.md#ameaças-e-critérios-de-aceitação). Sem essa decisão, manter A e documentar C.

### O que só se prova com monitor externo e com o dono

1. Se, com o Bartender 7 no 27 e Spaces separados, um item oculto deixa de ter janela nas duas barras ou fica com X fora da tela. É a leitura somente leitura da seção 4, feita com o Bartender aberto pelo dono.
2. Se a lista de permitidos se aplica igualmente a cada barra, inclusive com a tela principal invertida, telas de larguras diferentes, notch e "Displays have separate Spaces" ligado e desligado.
3. Como o Bartender se comporta no macOS 26 com duas telas (deslocamento ou outro método).
4. O que diferencia o Standard Mode do Compatibility Mode. Só o fabricante ou um teste visual do dono responde isso.
