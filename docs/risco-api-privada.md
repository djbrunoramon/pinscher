# Riscos da ocultação nativa no macOS 27 (API privada)

**Resumo.** No macOS 27, o Pinscher pode pedir ao sistema que mostre só uma lista de apps na barra de menus. O `MenuBarAgent` do macOS retira os demais apps de todas as barras, sem depender da largura de cada tela. Essa lista vem de uma interface **privada** (`MenuBarClientCore`, a mesma do modo de avaliação). A técnica vem do **Hidden Bar** (projeto aberto, MIT). **Não há confirmação de que o Bartender use essa interface.** As evidências públicas do Bartender falam de Acessibilidade para mover itens e de Gravação de Tela opcional para imagens ([mecanismo-bartender.md](mecanismo-bartender.md)).

## Por que a API privada foi usada

O dono decidiu em 18/12/2026 que o modo expandido não pode ser o comportamento final com várias telas. Antes de usar a API privada, avaliamos o caminho que as evidências do Bartender descrevem (Acessibilidade para mover e um separador para empurrar). Medições feitas neste Mac (macOS 27.0.1, tela interna de 2.056 pt), sem alterar permissões:

- Os status items não aparecem mais como janelas por app no `CGWindowList`. Eles são cenas do `MenuBarAgent`, que decide quem cabe em cada barra. Um item sem espaço fica em `x≈7`, fora da vista.
- Um item com mais de cerca de 50% da largura da tela é descartado (commit `10aa2e0`: 950 pt funciona, 1.020 pt falha). O comprimento de um `NSStatusItem` é único e vale para todas as barras.
- Para ocultar por deslocamento numa barra, o separador precisa ser maior que o espaço livre à esquerda dele. Numa tela externa larga com menus curtos, esse espaço passa de 50% da tela, e nenhum comprimento oculta ali sem ser descartado. O arrasto por Acessibilidade só muda a ordem. Esse raciocínio vale para a faixa de larguras medida e ainda precisa de confirmação com monitor externo.

A lista privada, por sua vez, funcionou neste Mac: como app registrado, ela ocultou o ícone de um app de teste e o devolveu ao liberar. O mesmo aconteceu depois de um `SIGKILL` sem liberar.

## Fonte consultada

- consolelabs/hidden, licença MIT, commit `60449e8a787ce545a6ac7d40c8519ca04bad994d`, arquivos `HBNativeVisibilityShim.m`, `NativeVisibilityEngine.swift` e `MenuBarEngineFactory.swift`, lidos em 18/12/2026. A técnica foi reimplementada em Rust (`src/platform/native_visibility.rs`) sem copiar código.
- Código GPL (Ice, FoldBar) não foi lido nem usado.

## Riscos e mitigações

| Risco | Efeito | Mitigação no código | Onde |
|---|---|---|---|
| Uma atualização do macOS muda ou remove as classes | A ocultação nativa deixa de funcionar | `dlopen` e checagem de classe e seletor antes de qualquer chamada; ausência vira fallback para o separador, com aviso nos Ajustes | `platform::native_visibility::classes`, `core::native_visibility::mode` |
| A assinatura de um método muda sem mudar o nome | Erro, exceção ou crash | Erro devolvido pelo sistema leva a liberar, expandir e usar o separador até reiniciar. Uma exceção Objective-C aborta o processo; o macOS libera a restrição quando o processo morre, e a próxima partida não oculta nem usa o modo nativo | `Controller::fail_open`, `startup` |
| Ícone preso oculto após crash | Usuário sem ícones | Verificado neste Mac: o `MenuBarAgent` registra a invalidação da conexão quando o processo morre (também com `SIGKILL`) e devolve os ícones. Um marcador sem dados do usuário (`native-hold`, ao lado do `config.toml`) faz a partida seguinte pular o recolher e o modo nativo | `platform::native_marker` |
| O Pinscher oculta a si mesmo | Sem botão para voltar | O bundle do Pinscher sempre está na lista. O modo nativo só roda em `/Applications` e quando o macOS resolve o bundle id para essa mesma cópia. Medido neste Mac: um app permitido rodando de `/tmp` ou de `~/Applications` some mesmo assim, e em `/Applications` fica visível. Uma cópia de teste do Pinscher em `~/Applications` (com outra cópia em `/Applications`) ocultou o próprio ícone; foi revertida com `SIGTERM`. Não há sinal confiável para detectar o próprio ícone oculto (a janela do item continua dizendo "visível"), por isso a regra é preventiva. O atalho global e o encerramento continuam funcionando | `allow_list`, `is_in_applications` |
| Item à direita sem bundle id | Ícone que deveria ficar visível some | Recusa: não oculta nada, expande e avisa | `Refusal::UnnamedVisibleItem` |
| App que não responde à Acessibilidade | Lado desconhecido | Fica visível | `allow_list(.., unread)` |
| Acessibilidade revogada com ícones ocultos | Política sem dados | Checagem a cada 0,5 s enquanto segura: libera e expande | `check_native_permission` |
| Itens do sistema | UI do sistema quebrada | Itens de sistema 0 a 63 e todo bundle `com.apple.*` sempre permitidos | `SYSTEM_ITEMS`, `is_system` |
| Relógio e cápsula de câmera/microfone | Segundo o código do Hidden Bar, com a restrição ativa o clique no relógio pode não abrir a Central de Notificações e a cápsula com o nome do app que usa câmera ou microfone some; o ponto colorido permanece | **Não mitigado nesta versão**, só documentado e exibido nos Ajustes. Expandir (clique no Pinscher ou atalho) devolve os dois. Não verificado neste Mac | Ajustes › Avançado |
| App aberto enquanto há ícones ocultos | Ícone novo fica oculto até expandir | Documentado; expandir mostra tudo | — |
| Seção sempre oculta | No modo nativo ela é tratada como oculta: some ao recolher e aparece ao expandir | Documentado | `refresh_dividers` |

## Distribuição e permissões

- **Mac App Store:** fora. A regra 2.5.1 exclui o uso de API privada no binário submetido. O Pinscher já é distribuído por zip e dmg.
- **Notarização:** processo separado; não certifica a estabilidade de uma API privada.
- **Acessibilidade:** obrigatória para a engine nativa, porque é ela que diz de que lado do separador cada app está. O Pinscher nunca pede na partida. Ao ligar a opção, o pedido vem do clique do usuário. Sem a permissão, o separador é usado.
- **Gravação de Tela:** continua opcional e só para imagens da segunda barra. A engine nativa não captura nada.
- Sem rede, sem telemetria. Nenhum bundle id é registrado em log; só contagens e tipos de erro.

## Recuperação manual

1. Clique no ícone do Pinscher, use o atalho (⌥⌘P por padrão) ou escolha "Revelar todos os ícones para organizar…" no menu. Isso libera a restrição.
2. Encerre o Pinscher. O macOS libera a restrição com o processo.
3. Se ainda faltar algum ícone (não observado), `killall MenuBarAgent` reinicia o agente da barra pelo launchd.
4. Para desligar de vez: Ajustes › Avançado › desmarcar a ocultação nativa, ou `native_hiding = false` em `[advanced]` no `config.toml`.
