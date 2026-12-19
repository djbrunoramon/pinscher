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
| Divisor sempre oculto, auto-ocultação e ocultação ao iniciar | Reative um recurso por vez. Com os dois divisores ordenados, confirme as seções ao expandir e recolher. Em um cenário de recuperação, confirme que ambos voltam a fino e que um timer já disparado não volta a alargar o separador. Teste também fechar o arranjo e voltar de uma revelação temporária da barra secundária se os recursos estiverem habilitados. |

Um resultado seguro quando o layout deixa de ser verificável é o retorno dos separadores a fino, com os itens renderizados conforme o espaço normalmente disponível na barra. Quando houver espaço seguro, o app ainda depende de o macOS redistribuir os itens à esquerda. Compare qualquer item que desapareça com o controle expandido usando o mesmo app ativo.

## O que colher do log

- Em `separator geometry`, anote `icon_screen`, `separator_screen`, `screen_width` em pontos, `requested_length` e `reason`. Os números de tela são identificadores locais, úteis para comparar linhas da mesma execução.
- Em `recovering expanded menu bar`, anote o motivo. `LayoutUnknown` indica que faltou uma posição confiável ou as telas divergem. `SeparatorRightOfIcon` indica ordem inválida. `NoSafeLength` indica reserva desconhecida em alguma barra, medida inválida ou espaço insuficiente para alargar com segurança. Na recuperação, a largura pedida ao AppKit volta a comprimento variável (`-1`).
- Correlacione com `toggle` ou `auto-hide timer fired`, quando houver. Anote o passo da matriz e o que cada barra mostrou. O log informa o comprimento pedido, enquanto a largura efetivamente aplicada e o deslocamento são observações da interface. Se precisar do log unificado, use `/usr/bin/log stream --level debug --predicate 'subsystem == "io.github.djbrunoramon.pinscher"'`.
- Compartilhe apenas as linhas e observações necessárias, sem nomes de apps, caminhos pessoais ou capturas com conteúdo da interface.
