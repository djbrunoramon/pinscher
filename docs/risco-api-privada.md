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
| A assinatura de um método muda sem mudar o nome | Erro, exceção ou crash | A sonda compara os tipos de retorno e de argumento de cada seletor (lidos com `class_getInstanceMethod`) com o contrato visto no 27.0.1: `@ @ : @ @` para o inicializador, `v @ : @ @?` para a ativação e `v @ : ` para `invalidate`. Contrato diferente deixa a engine indisponível. Um erro devolvido pelo sistema leva a liberar, expandir e usar o separador até reiniciar. Uma exceção Objective-C ainda aborta o processo; o macOS libera a restrição quando o processo morre, e a próxima partida não oculta nem usa o modo nativo | `implements`, `core::native_visibility::types_match`, `Controller::fail_open`, `startup` |
| A callback de ativação não chega ou não tem destino | Restrição pendente sem fim, ou a anterior presa durante a troca | A entrega confere `respondsToSelector:` e a assinatura de `nativeActivated:` no delegate antes de enviar. Uma ativação sem resposta em 5 s (`ACTIVATION_DEADLINE`) libera a nova e a anterior e volta ao separador, verificado a cada tick de 0,5 s | `deliver`, `Controller::tick` |
| `invalidate` não pode ser chamado | Ícones presos ocultos com o app dizendo "expandido" | A plataforma só descarta a assertion depois de invalidá-la. O controller guarda a geração, continua dizendo que segura, devolve `ReleaseFailed`, tenta de novo a cada tick e mantém o marcador. O menu avisa que é preciso encerrar o Pinscher para ter certeza. Encerrar sempre libera | `NativeEngine::release`, `Controller::release`, `Outcome::ReleaseFailed` |
| Ícone preso oculto após crash | Usuário sem ícones | Verificado neste Mac: o `MenuBarAgent` registra a invalidação da conexão quando o processo morre (também com `SIGKILL`) e devolve os ícones. Um marcador sem dados do usuário (`native-hold`, ao lado do `config.toml`) faz a partida seguinte pular o recolher e o modo nativo. O marcador é gravado **antes** de cada ativação; se a gravação falhar, nada é ativado. Ele só é removido quando nenhuma restrição pode estar ativa | `platform::native_marker`, `VisibilityEngine::persist` |
| O Pinscher oculta a si mesmo | Sem botão para voltar | O bundle do Pinscher sempre está na lista. O modo nativo só roda em `/Applications` e quando o macOS resolve o bundle id para essa mesma cópia. Medido neste Mac: um app permitido rodando de `/tmp` ou de `~/Applications` some mesmo assim, e em `/Applications` fica visível. Uma cópia de teste do Pinscher em `~/Applications` (com outra cópia em `/Applications`) ocultou o próprio ícone; foi revertida com `SIGTERM`. Não há sinal confiável para detectar o próprio ícone oculto (a janela do item continua dizendo "visível"), por isso a regra é preventiva. O atalho global e o encerramento continuam funcionando | `allow_list`, `is_in_applications` |
| Um app que deveria ficar visível roda fora de `/Applications`, ou de uma cópia que o macOS não reconhece | Some mesmo estando na lista | Todo app de terceiros que precisa ficar visível (inclusive os lidos pela metade) precisa estar em `/Applications` ou `/System`. A comparação é por componente de caminho, depois de resolver symlinks, `.` e `..` (`/ApplicationsX` ou um link em `/Applications` para outra pasta não passam). Além disso, a cópia em execução precisa ser a que o macOS resolve para o bundle id (a mesma regra do próprio Pinscher), e não pode haver outra cópia do mesmo bundle rodando. Essa busca cobre todo processo em execução, com bundle id e caminho guardados mesmo quando a Acessibilidade diz que o app não tem barra de extras (vira leitura completa sem itens). Em qualquer dúvida nada é ocultado e o menu avisa. Apps `com.apple.*` não passam por essa checagem. Não verificado em máquina: o efeito real de duas cópias no `MenuBarAgent`; a regra é preventiva | `check_copy`, `menu_extras::app_read`, `Refusal::VisibleAppOutsideApplications`, `Refusal::AmbiguousAppCopy` |
| Várias telas | Um item de outra barra cai do lado errado se só o X do separador for usado | Cada item é atribuído à barra de tela que contém o centro do seu frame (X e Y). Só a barra que mostra o separador decide lado; item em outra barra fica visível. Item ou separador fora de toda barra conhecida recusa o recolhimento. Coberto por testes com externo à esquerda, à direita e acima. **Sem teste com monitor externo físico** | `Geometry`, `allow_list`, `side` |
| Troca de tela ou de Space com a barra recolhida | Lista decidida num arranjo aplicada em outro | Troca de Space sempre libera e mostra tudo, mesmo com barras e separador nos mesmos retângulos: outro Space pode mostrar outros apps ou outras posições. Depois de uma troca de tela, a lista só é reativada se as barras e a barra do separador forem as mesmas da decisão; senão tudo volta a aparecer. O próximo recolher lê de novo com nada oculto | `can_reapply`, `reapply_native` |
| Item à direita sem bundle id | Ícone que deveria ficar visível some | Recusa: não oculta nada, expande e avisa | `Refusal::UnnamedVisibleItem` |
| App que não responde à Acessibilidade, ou responde pela metade | Lado desconhecido | Um app cujo pai ou algum item falhou (timeout, frame ilegível) volta como leitura incompleta e fica visível. Se ele não tiver bundle id utilizável, nada é ocultado e o menu avisa | `AppRead::complete`, `Refusal::UnnamedPartialRead` |
| Acessibilidade revogada com ícones ocultos | Política sem dados | Checagem a cada 0,5 s enquanto segura: libera e expande | `check_native_permission` |
| Itens do sistema | UI do sistema quebrada | Itens de sistema 0 a 63 e todo bundle `com.apple.*` sempre permitidos | `SYSTEM_ITEMS`, `is_system` |
| Relógio e cápsula de câmera/microfone | Segundo o código do Hidden Bar, com a restrição ativa o clique no relógio pode não abrir a Central de Notificações e a cápsula com o nome do app que usa câmera ou microfone some; o ponto colorido permanece | **Condição de uso, não mitigado no código.** A opção vem desligada e usa uma chave nova (`native_hiding_opt_in`): nem o padrão ligado das versões de teste nem uma Acessibilidade já concedida para outro recurso ligam a ocultação nativa sozinhos. O texto ao lado da caixa põe esse aviso primeiro; marcar a caixa é o consentimento. Expandir devolve os dois. Não verificado neste Mac | `Advanced::native_hiding`, Ajustes › Avançado |
| App aberto enquanto há ícones ocultos | Ícone novo fica oculto até expandir | Documentado; expandir mostra tudo | — |
| Seção sempre oculta | No modo nativo ela é tratada como oculta: some ao recolher e aparece ao expandir | Documentado | `refresh_dividers` |

## Distribuição e permissões

- **Mac App Store:** fora. A regra 2.5.1 exclui o uso de API privada no binário submetido. O Pinscher já é distribuído por zip e dmg.
- **Notarização:** processo separado; não certifica a estabilidade de uma API privada.
- **Acessibilidade:** obrigatória para a engine nativa, porque é ela que diz de que lado do separador cada app está. O Pinscher nunca pede na partida. A opção vem desligada; ao ligá-la, o pedido vem do clique do usuário. Sem a permissão, o separador é usado.
- **Gravação de Tela:** continua opcional e só para imagens da segunda barra. A engine nativa não captura nada.
- Sem rede, sem telemetria. Nenhum bundle id é registrado em log; só contagens e tipos de erro.

## Recuperação manual

1. Clique no ícone do Pinscher, use o atalho (⌥⌘P por padrão) ou escolha "Revelar todos os ícones para organizar…" no menu. Isso libera a restrição.
2. Encerre o Pinscher. O macOS libera a restrição com o processo.
3. Se ainda faltar algum ícone (não observado), `killall MenuBarAgent` reinicia o agente da barra pelo launchd.
4. Para desligar de vez: Ajustes › Avançado › desmarcar a ocultação nativa, ou `native_hiding_opt_in = false` em `[advanced]` no `config.toml`.
