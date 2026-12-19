# Investigação da ocultação em múltiplos monitores

**Conclusão da fase 1.** O deslocamento é parte do mecanismo atual. Ao recolher, o Pinscher alarga um separador próprio e depende de como o macOS redistribui os itens à sua esquerda. A hipótese mais forte para a diferença entre telas é que o comprimento vem do quadro inteiro de uma única tela, enquanto a área disponível para itens em cada barra pode ser diferente. A tela interna com notch é um caso especialmente plausível. A política de distribuição do macOS em duas telas e a condição exata do relato ainda precisam ser observadas com o dono.

## Caminho atual

- O Pinscher cria o ícone e o separador na barra de sistema, com nomes persistentes para a ordem dos itens. O padrão documentado é recolher os itens à esquerda da barra diagonal e revelar ao clique ou com ⌥⌘P. [README.md](../README.md) · [src/platform/status_bar.rs:27](../src/platform/status_bar.rs#L27)
- Clique e atalho chamam `toggle`. Inicialização e auto-ocultação passam pelo timer. O core só exige valores finitos e que a borda esquerda do separador preceda a do ícone. O adaptador lê o X global de duas janelas visíveis, sem comparar tela, altura ou Space. O estado vira `Collapsed` antes de verificar qualquer resultado na barra. [src/app.rs:430](../src/app.rs#L430) · [src/app.rs:127](../src/app.rs#L127) · [src/core/bar.rs:240](../src/core/bar.rs#L240) · [src/platform/status_bar.rs:65](../src/platform/status_bar.rs#L65) · [src/platform/status_bar.rs:228](../src/platform/status_bar.rs#L228)
- O comprimento recolhido é `min(largura_em_pontos × 0,45, 900)`, com 600 pt quando a largura é inválida ou a tela está indisponível. A fonte é `icon.button().window().screen().frame().size.width`. O mesmo valor escalar é aplicado ao separador do sistema e a imagem do separador é removida. Ao expandir, ele volta a comprimento variável e recupera a imagem. A visibilidade dos itens de outros apps fica a cargo do layout do macOS. [src/core/bar.rs:20](../src/core/bar.rs#L20) · [src/platform/status_bar.rs:74](../src/platform/status_bar.rs#L74)
- A seção sempre oculta tem outro separador, usa a mesma fonte de comprimento e tem um timer de observação de ordem quando habilitada. Ela pode redistribuir itens mesmo com a seção comum aberta. A geometria com Y convertido e bounds de tela existe para recursos avançados, fora do caminho básico. [src/app.rs:477](../src/app.rs#L477) · [src/core/bar.rs:206](../src/core/bar.rs#L206) · [src/platform/status_bar.rs:128](../src/platform/status_bar.rs#L128) · [src/platform/status_bar.rs:152](../src/platform/status_bar.rs#L152) · [src/app.rs:726](../src/app.rs#L726)
- O commit `10aa2e0` substituiu 10.000 pt após medir em uma tela de 2.056 pt sob macOS 27 que 950 pt empurravam vizinhos e 1.020 pt deixavam de funcionar. É uma medição histórica em uma tela. O texto de arquitetura ainda descreve 10.000 pt. A Apple documenta o comprimento do item e que a disponibilidade dos itens depende de espaço, sem especificar aquele limiar ou a regra de distribuição entre telas. [docs/architecture.md:26](architecture.md#L26) · [NSStatusItem.length](https://developer.apple.com/documentation/appkit/nsstatusitem/length) · [NSStatusBar](https://developer.apple.com/documentation/appkit/nsstatusbar)

## Evidência e hipóteses em ordem

Base examinada `e2d269a`, macOS 27.0.1 (26A434), Mac Apple M1 Pro. O inventário de telas mostrou somente a Liquid Retina XDR interna online e principal. A consulta do subsistema nas últimas 24 h retornou zero registros. O bug com monitor externo segue sem reprodução física, e ainda faltam a versão do dono, a configuração original e a distinção entre sumir só a seção oculta, perder itens que deveriam permanecer visíveis e perder itens que não voltam ao expandir.

| Ordem | Hipótese e verificação isolada | Observação necessária |
|---|---|---|
| 1 | **Um comprimento para barras com capacidade diferente.** A simulação abaixo muda só a tela usada para calcular o comprimento, de 1.440 para 2.560 pt, mantendo a barra alvo. Resultam 648 e 900 pt. Em seguida, com comprimento fixo, mudar só a borda útil também muda o ponto em que o modelo deixa de acomodar o separador. A largura inteira desconsidera notch, menus do app ativo e espaço já ocupado. | Com as duas telas ligadas, manter arranjo, app ativo e itens fixos. Alternar a tela de acionamento e medir qual tela o botão reporta e a largura solicitada versus o quadro real do separador. Depois manter a tela de origem e variar apenas o espaço dos menus. Se o separador expande só em uma barra ou o efeito segue o espaço útil, a hipótese ganha força. |
| 2 | **Ordem aceita entre telas distintas.** A simulação passa dois X de telas diferentes a `Bar::collapse`, que retorna `Apply(Collapsed)`. Um monitor à esquerda permite X negativo mesmo que a ordem local esteja errada. Acima, os intervalos de X podem coincidir e o guard ignora Y. À direita, o mesmo pareamento pode ser rejeitado pela translação. Falta evidência de que AppKit entregue janelas emparelhadas assim no fluxo real. | Manter larguras e app ativo constantes. Mudar apenas a posição física em Ajustes. Se ícone e separador sempre vierem do mesmo monitor antes do clique/atalho, a hipótese perde força para o caso observado. Se vierem de telas distintas, comparar ordem global e ordem local. |
| 3 | **Comprimento antigo após reconfiguração.** A busca por handlers de `didChangeScreenParameters` e mudança de tela não encontrou revalidação do separador normal. O cálculo é executado ao aplicar a transição; pedir colapso enquanto já recolhido devolve `Action::None`. O timer do divisor opcional pode atualizar aquele divisor. O macOS ainda pode refazer o layout por conta própria. | Recolher, desconectar e reconectar com o divisor opcional desativado. Comparar com expandir e recolher de novo, mantendo a nova topologia fixa. Se melhorar só após novo toggle, comparar o comprimento antes e depois. Um erro no primeiro clique com topologia estável já exige outra explicação. |

A tela da janela do botão, a tela principal das Preferências e `NSScreen.main` são referências distintas. A Apple define `main` pela janela com foco de teclado e a primeira entrada de `screens` pela tela primária, com ressalva para espelhamento. No código atual, a primeira entrada só serve de referência vertical na geometria avançada. A Apple também documenta a mudança de configuração de telas e a consulta de Spaces separados. Nenhuma dessas APIs estabelece como a largura de um item é propagada entre barras. [NSWindow.screen](https://developer.apple.com/documentation/appkit/nswindow/screen) · [NSScreen.main](https://developer.apple.com/documentation/appkit/nsscreen/main) · [NSScreen.screens](https://developer.apple.com/documentation/appkit/nsscreen/screens) · [screensHaveSeparateSpaces](https://developer.apple.com/documentation/appkit/nsscreen/screenshaveseparatespaces) · [didChangeScreenParametersNotification](https://developer.apple.com/documentation/appkit/nsapplication/didchangescreenparametersnotification)

A área superior à direita do notch fornece um limite geométrico para conteúdo naquele trecho. Ela não define o espaço livre para status items. `visibleFrame` exclui a barra e também não serve como medida desse espaço. [NSScreen.auxiliaryTopRightArea](https://developer.apple.com/documentation/AppKit/NSScreen/auxiliaryTopRightArea-gr2n) · [NSScreen.visibleFrame](https://developer.apple.com/documentation/appkit/nsscreen/visibleframe?changes=_11&language=objc) · [Apple Support sobre itens ocultos pelo notch](https://support.apple.com/en-gb/102125)

## Simulação sem GUI

Rodar na raiz do repo. O primeiro caso fixa o X direito do separador, como em um empacotamento ancorado à direita, e compara sua borda esquerda com uma borda útil sintética. O segundo troca apenas a borda útil. O terceiro usa o guard real do core com dois itens de telas hipotéticas. Nenhum caso prevê se o macOS corta, reposiciona ou ignora um item. O script documenta os contraexemplos à geometria atual, sem acrescentar um teste de produto que dependa de uma política inventada do macOS.

```sh
(
  probe_dir=$(mktemp -d)
  trap 'rm -f "$probe_dir/probe"; rmdir "$probe_dir"' EXIT
  rustc --edition=2024 -Awarnings -o "$probe_dir/probe" - <<'RS'
#[path = "src/core/bar.rs"]
mod bar;

use bar::{Action, Bar, Layout, Visibility, collapsed_length};

fn main() {
    let right_edge = 1320.0;
    let usable_left = 600.0;
    let internal_length = collapsed_length(1440.0);
    let external_length = collapsed_length(2560.0);
    assert_eq!(internal_length, 648.0);
    assert_eq!(external_length, 900.0);
    assert!(right_edge - internal_length >= usable_left);
    assert!(right_edge - external_length < usable_left);

    let unobstructed_left = 0.0;
    assert!(right_edge - external_length >= unobstructed_left);

    // Externo de 2560 pt à esquerda, com origem -2560 e X local 2200.
    // Interno com origem 0 e X local 1300. O guard só recebe os X globais.
    let layout = Layout { icon_x: 1300.0, separator_x: -360.0 };
    assert_eq!(
        Bar::default().collapse(Some(layout)),
        Action::Apply(Visibility::Collapsed),
    );
    println!("648/900 pt, cruzamento da borda útil e guard por X verificados");
}
RS
  "$probe_dir/probe"
)
```

O script executado produziu a mensagem acima. A suíte existente também passou, com 27 testes em `cargo test --offline core::bar::tests`. Ela cobre o cálculo escalar e a máquina de estados. O comportamento das duas barras continua dependente da validação física.

## Abordagens para a fase 2

| Abordagem | Benefício | Limitação e risco |
|---|---|---|
| **Calcular pelo espaço útil e validar por tela.** Medir a geometria da mesma barra, usar X relativo à sua origem, limitar o menor crescimento que preserve o ícone e os itens fixos e revalidar depois de mudanças de tela. Se um único comprimento for compartilhado, procurar a interseção entre os comprimentos suficientes e os limites seguros de todas as barras afetadas. Se não houver intervalo seguro ou a geometria for desconhecida, manter ou recuperar o estado expandido. | Evolução pequena, preserva o modo básico sem permissões se a geometria necessária estiver disponível. Corrige o guard entre telas e evita aplicar um valor antigo. | Continua sendo um espaçador. O menor espaço seguro pode impedir esconder todos os itens desejados. Risco médio, pois medir a barra, os itens fixos e o resultado em cada tela com APIs públicas precisa de validação. |
| **Dimensionar pela maior tela.** Usar o maior `frame.width` e manter o teto atual. | Implementação simples. Pode reduzir ícones remanescentes na tela larga se a tela usada hoje for menor. | Nos valores da simulação escolhe sempre 900 pt, agravando pressão sobre a tela interna. Ignora notch e limites por barra, mantém a dependência do deslocamento. Risco alto para o caso relatado. |
| **Ocultar cada item explicitamente, sem espaçador.** Investigar se existe uma interface suportada pelo sistema ou pelo app dono para remover o item do layout e restaurá-lo. A barra secundária pode complementar a revelação. | É a abordagem alinhada ao requisito de ocultar de fato e preservar a ordem sem empurrar. | `NSStatusItem.isVisible` atua sobre o objeto do item, e o Pinscher só detém os próprios itens. Alpha isolado deixa espaço reservado e pode deixar alvos interativos invisíveis. O caminho público documentado consultado não fornece controle genérico dos itens de terceiros. Risco alto de compatibilidade e de permissões caso o projeto dependa de controle externo. Exige demonstrar remoção do layout e restauração. [NSStatusItem.isVisible](https://developer.apple.com/documentation/appkit/nsstatusitem/isvisible) |

**Recomendação.** Confirmar primeiro se comprimento, capacidade útil ou troca de tela explica o relato. Para estabilizar o mecanismo atual, prototipar a primeira abordagem com recuperação por expandir. Se o critério de aceite exigir ocultação real sem deslocamento, tratar a terceira como investigação de viabilidade antes de prometer o comportamento. O Bartender serve como referência visual. Com fontes restritas à documentação oficial da Apple, o mecanismo interno dele ficou sem confirmação.

## Reprodução com o dono e regressão

1. Começar na topologia do relato, com o macOS e a versão do Pinscher anotados. Usar o mesmo conjunto de itens, auto-ocultação e divisor opcional desligados, e confirmar ordem expandida. Comparar com a tela interna sozinha como controle, com o mesmo app ativo.
2. Com a barra visível, recolher com clique na interna, revelar e repetir com clique na externa onde houver uma barra. Repetir com ⌥⌘P depois de ativar uma janela em cada tela, sem trocar de app. Em cada repetição, registrar em ambas as telas o deslocamento, se somem apenas os itens escolhidos, se o Pinscher continua acessível e se expandir restaura conteúdo e ordem. Repetir com divisor opcional e auto-ocultação depois de verificar o caminho básico.
3. Manter a escala e trocar o externo entre direita, esquerda e acima. À direita e à esquerda, observar o efeito da mudança da origem X. Acima, observar barras com X sobreposto e Y diferente. Trocar apenas qual tela é principal e repetir na topologia inicial. Em todas, medir em pontos, inclusive se as escalas forem diferentes.
4. Repetir com “Monitores possuem Spaces separados” ligado e desligado. Fazer a mudança valer conforme indicado pelos Ajustes e registrar em quais telas aparecem barras antes de testar, inclusive se a tela interna estiver como secundária. Com a opção ligada, testar a troca de Space em uma tela sem mexer na outra. Com a opção desligada, testar a barra disponível e repetir ao trocar a tela principal. [Ajustes Mesa e Dock](https://support.apple.com/en-gb/guide/mac-help/mchlp1119/mac)
5. Manter a geometria das telas e comparar um app ativo com menus curtos e outro com menus longos no MacBook com notch. Se o macOS oferecer a opção de ajustar abaixo da câmera, repetir como controle e restaurar a configuração anterior após o teste. Desconectar e reconectar o externo em estados expandido e recolhido, repetindo o clique só depois de registrar o estado encontrado em cada tela.
6. Em execução de diagnóstico, `PINSCHER_LOG=debug cargo run --offline` mostra `toggle` e `auto-hide timer fired` com `layout` e `action`. Conferir `Apply(Collapsed)`, `LayoutUnknown` ou `SeparatorRightOfIcon`. O log existente não diferencia comprimento pedido de largura aplicada. Na sessão de reprodução, complementar com inspeção local dos frames do ícone e dos separadores, tela de cada janela e comprimento solicitado, antes e após o layout estabilizar. Compartilhar só dimensões e estados pertinentes, sem nomes de apps ou capturas. [src/platform/logging.rs:11](../src/platform/logging.rs#L11) · [src/app.rs:131](../src/app.rs#L131) · [src/app.rs:446](../src/app.rs#L446)

Para a futura função pura de geometria, cobrir tela única, duas larguras diferentes, escalas distintas em pontos, origens negativas e Y diferentes, ordem válida na mesma tela e ordem aparente entre monitores, notch e segmento útil zero, bordas com folga zero e 1 pt, teto atual em 2.000 pt, largura ausente ou inválida, ausência de intervalo comum, troca de tela principal e remoção de tela durante colapso. Verificar também recuperação por expandir, idempotência e presença de dois divisores. Na integração com AppKit, confirmar que os itens fixos e o controle do Pinscher permanecem disponíveis nas barras relevantes, que itens escolhidos reaparecem na ordem original e que cada alteração de topologia termina com uma geometria válida ou com expansão recuperável.
