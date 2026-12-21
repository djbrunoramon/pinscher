# Validação manual da ocultação em múltiplos monitores

A suíte sem GUI verifica o limite combinado, coordenadas da mesma tela e a transição de recuperação no core. O comportamento do macOS com duas telas ainda precisa ser testado com um monitor externo. O relato motivou um limite conservador do separador. A confirmação da causa original e da distribuição efetiva dos ícones depende dos resultados abaixo. O [relatório da investigação](investigacao-ocultar-multi-monitor.md) descreve a evidência anterior à correção.

## Preparação

- Anote a versão do macOS, o commit testado, a escala das telas, a disposição e a tela principal. Use o mesmo conjunto de itens durante as comparações e teste sem espelhamento na primeira rodada.
- Execute `PINSCHER_LOG=debug cargo run --offline` na raiz. Se já estiver rodando uma cópia do Pinscher, encerre-a antes. Desative temporariamente a ocultação automática e a seção sempre oculta pela interface. No modo expandido, deixe o separador à esquerda do ícone do Pinscher, com itens conhecidos em ambos os lados.
- Em cada etapa, registre o resultado ao recolher e expandir por clique e por ⌥⌘P. Confira se o ícone do Pinscher e os itens fixos continuam acessíveis, se só os itens escolhidos somem e se a ordem volta ao expandir. Observe também se o separador cresceu, se houve recuperação e se a barra deixou de acomodar itens que cabiam antes.

## Matriz física

Com uma única barra mensurável, o app continua tentando recolher pelo limite dessa barra. Com Spaces separados e mais de uma barra relevante, espere que o Pinscher permaneça expandido ou volte a expandir após conectar o monitor. O AppKit fornece a posição do separador na barra de origem, sem uma medida equivalente para as demais. Por exemplo, um trecho de 440 pt com reserva real de 200 pt só permite 240 pt, mesmo que a reserva na origem seja de 100 pt. A política atual pede expansão quando falta essa medida.

| Configuração | O que observar |
|---|---|
| Só a tela interna | Teste com um app ativo de menus curtos e outro de menus longos. No MacBook com notch, observe o trecho à direita da câmera. Se estiver disponível, repita em uma janela com o modo de ajuste abaixo da câmera e depois restaure a opção. |
| Interna principal, externo à direita, à esquerda e acima | Com Spaces separados, acione a partir de cada barra que estiver visível e alterne a janela ativa entre as telas para repetir o teste com o atalho. À esquerda, confira que a origem negativa não invalida uma ordem local correta. Acima, confira que um X sobreposto não mascara diferenças de tela. |
| Externo principal | Repita as posições relevantes e verifique o resultado na interna. Teste também uma combinação de escalas diferentes. |
| Spaces separados desativados | Aplique a preferência conforme indicado pelos Ajustes e repita com cada tela como principal. Registre onde a barra aparece. Com Spaces separados ativados, troque o Space de uma tela com a barra recolhida e confira o resultado nas duas. |
| Conectar, desconectar, reconectar ou mudar a principal | Repita com a barra expandida e recolhida. Observe após a alteração e antes do próximo clique. Se o app mantiver o colapso, confira novamente os itens fixos. Se recuperar o estado expandido, tente recolher depois que a topologia se estabilizar. |
| Overflow do macOS (») aberto, no MacBook com notch | Com a barra recolhida, clique no chevron do sistema. Esperado: em até 0,5 s o Pinscher expande (`recovering expanded menu bar reason=SystemOverflow`), os ícones voltam para a direita e só os que não cabem ficam à esquerda do notch. Com o overflow aberto, recolher é recusado com o mesmo motivo. Feche o overflow e recolha de novo: deve funcionar. Verificado na tela interna em 20/12/2026; numa tela externa sem notch, anote onde o overflow aparece. |
| Overflow do macOS (») aberto, com o divisor sempre oculto ativo | Com a barra recolhida e depois com ela expandida, abra o overflow. Esperado: nenhum item do Pinscher visível à esquerda do notch; o divisor sempre oculto vira uma fatia de 1 pt sem imagem (na Acessibilidade, um item do Pinscher com uns 3 pt de largura e sem descrição). Ícones de outros apps que não cabem à direita podem continuar ali: é o overflow do macOS. Feche o overflow e recolha: o divisor volta ao normal. Verificado na tela interna em 20/12/2026 (build 71); sem teste em monitor externo nem em tela sem notch. |
| Divisor sempre oculto, auto-ocultação e ocultação ao iniciar | Reative um recurso por vez. Com os dois divisores ordenados, confirme as seções ao expandir e recolher. Em um cenário de recuperação, confirme que ambos voltam a fino e que um timer já disparado não volta a alargar o separador. Teste também fechar o arranjo e voltar de uma revelação temporária da barra secundária se os recursos estiverem habilitados. |

Um resultado seguro quando o layout deixa de ser verificável é o retorno dos separadores a fino, com os itens renderizados conforme o espaço normalmente disponível na barra. Quando houver espaço seguro, o app ainda depende de o macOS redistribuir os itens à esquerda. Compare qualquer item que desapareça com o controle expandido usando o mesmo app ativo.

## O que colher do log

- Em `separator geometry`, anote `icon_screen`, `separator_screen`, `screen_width` em pontos, `requested_length` e `reason`. Os números de tela são identificadores locais, úteis para comparar linhas da mesma execução.
- Em `recovering expanded menu bar`, anote o motivo. `LayoutUnknown` indica que faltou uma posição confiável ou as telas divergem. `SeparatorRightOfIcon` indica ordem inválida. `NoSafeLength` indica reserva desconhecida em alguma barra, medida inválida ou espaço insuficiente para alargar com segurança. Na recuperação, a largura pedida ao AppKit volta a comprimento variável (`-1`).
- `SystemOverflow` indica que o overflow do macOS 27 (chevron » "Mostrar Itens Ocultos da Barra de Menus") estava aberto e mostrava um item do Pinscher à esquerda do notch. O Pinscher expande e o menu pede para fechar o overflow; recolher volta a funcionar depois de fechá-lo. Enquanto o overflow está aberto, o divisor sempre oculto fica encolhido e sem imagem; ele não gera linhas `separator geometry` próprias.
- Correlacione com `toggle` ou `auto-hide timer fired`, quando houver. Anote o passo da matriz e o que cada barra mostrou. O log informa o comprimento pedido, enquanto a largura efetivamente aplicada e o deslocamento são observações da interface. Se precisar do log unificado, use `/usr/bin/log stream --level debug --predicate 'subsystem == "io.github.djbrunoramon.pinscher"'`.
- Compartilhe apenas as linhas e observações necessárias, sem nomes de apps, caminhos pessoais ou capturas com conteúdo da interface.

## Ocultação nativa no macOS 27 com monitor externo

Esta seção é o roteiro do dono para a [ocultação nativa](risco-api-privada.md). Ela não foi testada com monitor externo: o Mac de desenvolvimento só tem a tela interna. Na tela interna, a lista de permitidos foi verificada com um app de teste, inclusive a liberação após `SIGKILL`. O app completo com Acessibilidade ainda precisa de teste do dono.

### Preparação

1. Gere o app com `./scripts/bundle.sh` e substitua `/Applications/Pinscher.app` por `dist/Pinscher.app` (guarde a cópia anterior para o rollback). Não deixe outra cópia com o mesmo bundle id em outro lugar. Fora de `/Applications`, ou com outra cópia preferida pelo macOS, o modo nativo fica desligado de propósito: medido neste Mac, o macOS oculta até o próprio ícone de apps permitidos fora de `/Applications`.
2. Encerre qualquer outra cópia do Pinscher. Abra o novo app.
3. Em Ajustes › Avançado, leia o aviso e marque "Ocultar apps de forma nativa no macOS 27" (vem desmarcado; uma config antiga com `native_hiding = true` não conta). Se a nota pedir Acessibilidade, use "Abrir Ajustes do Sistema" e conceda a permissão ao Pinscher. Volte aos Ajustes: a nota deve dizer "A ocultação nativa está ativa."
4. No modo expandido, com ⌘ arrastado, deixe à direita do separador ao menos um app de terceiro que deve ficar visível, à esquerda ao menos dois que devem sumir e, se possível, um app com dois ícones dos dois lados. Os apps que devem ficar visíveis precisam estar em `/Applications`; um app visível fora dela faz o Pinscher recusar e avisar.
5. Para logs: `/usr/bin/log stream --level debug --predicate 'subsystem == "io.github.djbrunoramon.pinscher"'`. Procure `hiding mode`, `native hold` (contagens, inclusive `incomplete`), `native hiding refused` (com o motivo: `ItemOffBar`, `InvalidBoundary`, `UnnamedPartialRead`, `VisibleAppOutsideApplications`…), `display arrangement changed while hiding natively`, `native hiding failed` e `native restriction could not be released`. Para ver o lado do sistema: `/usr/bin/log stream --info --predicate 'process == "MenuBarAgent" AND category == "visibilityRestriction"'`.

### Matriz

Para cada linha, recolha e expanda por clique e por ⌥⌘P. Marque em **cada barra**: os apps à esquerda somem, os da direita ficam, o Pinscher fica, o relógio fica, a ordem volta ao expandir.

O código decide o lado só na barra que mostra o separador. Um app cujo item o Pinscher lê em outra barra fica visível em todas as barras, porque a restrição é por app. Se a Acessibilidade informar itens em mais de uma barra, espere menos apps ocultos, nunca um app da direita sumindo. Anote em que barra o separador estava ao recolher.

| Configuração | O que observar |
|---|---|
| Só a tela interna | Controle. App com menus curtos e longos. No notch, nada à direita do separador pode sumir. |
| Interna + externa, Spaces separados **ligado** | Recolha a partir de cada barra. Troque o Space de uma tela com a barra recolhida: se o separador continuar na mesma barra, os mesmos apps seguem ocultos; se ele passar para a outra barra, tudo deve voltar a aparecer (log `display arrangement changed`). |
| Externo à esquerda, à direita e acima da interna | Em cada posição, um app à direita do separador nunca some, e um app lido na barra sem o separador fica visível. Compare com os testes `items_on_an_external_display_*`. |
| Interna + externa, Spaces separados **desligado** | A barra aparece numa tela só; os apps ocultos devem sumir nela e não reaparecer ao mover janelas. |
| Telas de larguras diferentes (ex.: 1.512 e 2.560 pt) | Nenhum app à esquerda pode aparecer na tela larga; nenhum app à direita pode sumir na estreita. Este é o caso que o separador não resolve. |
| Externo principal, depois interno principal | Repita recolher e expandir em cada caso. |
| Conectar, desconectar ou mover uma tela com a barra recolhida | Depois da mudança, antes de clicar, todos os ícones devem voltar (o arranjo mudou). Recolher de novo deve ler o novo arranjo. |
| App visível instalado fora de `/Applications` (ex.: `~/Applications`) | Recolher não oculta nada e o menu avisa. |
| App com ícones dos dois lados | O app inteiro fica visível e o menu do Pinscher avisa que os ícones de um app são ocultados juntos. |
| Item de sistema (Central de Controle, Wi-Fi, bateria) à esquerda | Continua visível. |
| Relógio com barra recolhida | Anote se abre a Central de Notificações (limitação conhecida pelo Hidden Bar). |
| Câmera ou microfone em uso com barra recolhida | Anote se a cápsula com o nome do app some e se o ponto colorido no canto continua. |

### Recuperação (obrigatório)

| Teste | Esperado |
|---|---|
| Recolher e encerrar pelo menu | Todos os ícones voltam. |
| Recolher e `kill -TERM <pid>` | Todos voltam; no log, `termination signal`. |
| Recolher e `kill -KILL <pid>` | Todos voltam (o macOS libera). Ao reabrir: não recolhe sozinho, a nota diz que a ocultação nativa está desligada até reiniciar, e o separador é usado. Ao reabrir de novo, o modo nativo volta. |
| Recolher e revogar a Acessibilidade do Pinscher | Em até 1 s todos voltam e o menu avisa. |
| Recolher e desmarcar a opção nos Ajustes | Todos voltam. |
| "Revelar todos os ícones para organizar…" e ⌥⌘P | Todos voltam. |
| Ativação sem resposta do macOS | Não reproduzível à mão; coberto por teste com fake (`a_missing_callback_fails_open_after_the_deadline`). Se ocorrer, em até 5 s todos voltam e o separador é usado. |
| Falha ao liberar | Não reproduzível à mão; coberto por teste com fake. Se o menu avisar que o macOS não confirmou, encerre o Pinscher e confira que todos voltam. |

### Resultado na tela interna (21/12/2026, build 75, macOS 27)

Só a tela interna com notch; sem monitor externo. `native hold allowed=8 apps=122 incomplete=29`.

| Cenário | Resultado |
|---|---|
| Recolhido, overflow fechado | Os apps à esquerda do separador somem; nenhum ícone à esquerda do notch; sem chevron (nada sobra). |
| Recolhido, overflow aberto | Nenhum ícone à esquerda do notch. |
| Expandido, overflow fechado | Todos à direita; o que não cabe fica no overflow fechado. |
| Expandido, overflow aberto | Só o que não cabe à direita aparece à esquerda do notch (expandir mostra tudo); o divisor sempre oculto fica escondido. |
| Relógio, recolhido | Não abre a Central de Notificações (abre com a barra expandida). Limitação conhecida. |
| Central de Controle, recolhido | Abre normalmente. |
| Câmera ou microfone | Não testado (nenhum em uso). |
| ⌥⌘P, "Revelar todos…", desmarcar a opção, encerrar pelo menu, `SIGTERM` | Todos voltam. |
| `SIGKILL`, revogar a Acessibilidade | Não testados nesta rodada (sem permissão para mexer na Acessibilidade; `SIGKILL` foi medido antes com o app de teste). |
| Itens na seção sempre oculta com o overflow aberto (separador) | Não testado: esta config não tinha itens nessa seção. Com o separador, o divisor escondido deixa de empurrá-los, e o macOS pode desenhá-los à esquerda do notch enquanto o overflow está aberto; a ocultação nativa os retira da barra. |

Se algum ícone não voltar: encerre o Pinscher; se ainda faltar, `killall MenuBarAgent`. Anote o passo e os logs e compartilhe sem nomes de apps nem capturas.
