//! User-facing text in English and Brazilian Portuguese.
//!
//! Every [`Text`] must have a translation in each language; the exhaustive `match` in each
//! language function makes a missing translation a compile error.

/// A supported interface language.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    #[default]
    En,
    PtBr,
}

impl Lang {
    /// Picks the first supported language from the user's preferred languages (BCP 47 tags,
    /// most preferred first), falling back to English.
    #[must_use]
    pub fn from_preferred<'a>(tags: impl IntoIterator<Item = &'a str>) -> Self {
        tags.into_iter()
            .find_map(|tag| {
                let primary = tag.split(['-', '_']).next()?.to_ascii_lowercase();
                match primary.as_str() {
                    "pt" => Some(Self::PtBr),
                    "en" => Some(Self::En),
                    _ => None,
                }
            })
            .unwrap_or_default()
    }
}

/// Identifier of a user-facing string.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Text {
    IconAccessibility,
    IconTooltip,
    SeparatorAccessibility,
    AlwaysHiddenAccessibility,
    MenuRevealAll,
    SettingsLayout,
    LayoutRefresh,
    LayoutRestore,
    LayoutInstructions,
    LayoutGuide,
    LayoutSystemItem,
    LayoutEmpty,
    LayoutBusy,
    LayoutMoveFailed,
    LayoutSaveFailed,
    LayoutRestored,
    SectionVisible,
    SectionHidden,
    SectionAlwaysHidden,
    SecondaryEmpty,
    SettingsScreenCaptureMissing,
    SettingsOpenScreenCapture,
    SecondaryUnavailable,
    SecondaryItemUnavailable,

    MenuPreferences,
    MenuAbout,
    MenuQuit,
    MenuLaunchAtLogin,
    WarningSeparatorOrder,
    WarningShortcutUnavailable,
    LoginRequiresApproval,
    LoginUnavailable,
    SettingsTitle,
    SettingsGeneral,
    SettingsShortcut,
    SettingsShortcutRecord,
    SettingsShortcutRecording,
    SettingsShortcutClear,
    SettingsShortcutNone,
    SettingsAutoHide,
    SettingsAutoHideSeconds,
    SettingsHideOnLaunch,
    SettingsAdvanced,
    SettingsAlwaysHidden,
    SettingsSecondaryBar,
    SettingsAccessibilityMissing,
    SettingsOpenSystemSettings,
    SettingsNativeHiding,
    SettingsNativeExplanation,
    NativeStatusActive,
    NativeStatusUnsupportedOs,
    NativeStatusEngineUnavailable,
    NativeStatusOutsideApplications,
    NativeStatusBlocked,
    NativeStatusAccessibilityMissing,
    WarningNativeFailed,
    WarningNativeUnnamedItem,
    WarningNativeSplitApps,
    WarningNativeAccessibilityRevoked,
    WarningNativeNeedsAccessibility,
    WarningNativeReleaseFailed,
    WarningNativeUnreadableApp,
    WarningNativeAppOutsideApplications,
    WarningNativeAmbiguousAppCopy,
    WarningSystemOverflow,
}

/// Returns the translation of `text` in `lang`.
#[must_use]
pub fn text(lang: Lang, text: Text) -> &'static str {
    match lang {
        Lang::En => en(text),
        Lang::PtBr => pt_br(text),
    }
}

#[allow(clippy::too_many_lines, reason = "one arm per text")]
fn en(text: Text) -> &'static str {
    match text {
        Text::SettingsLayout => "Layout",
        Text::LayoutRefresh => "Refresh and Arrange…",
        Text::LayoutRestore => "Restore Saved Layout",
        Text::LayoutGuide => {
            "This list follows your menu bar. Hold ⌘ and drag an icon left of the Pinscher bar to hide it, or right of it to show it."
        }
        Text::LayoutSystemItem => "System item",
        Text::LayoutInstructions => {
            "Hidden icons stay visible while arranging. Close Settings to apply hiding."
        }
        Text::LayoutEmpty => "No items found. Allow Accessibility and refresh.",
        Text::LayoutBusy => "Moving an icon…",
        Text::LayoutMoveFailed => "The icon could not be moved. Refresh and try again.",
        Text::LayoutSaveFailed => "The icon moved, but its layout could not be saved.",
        Text::LayoutRestored => "Saved layout restored where possible. Missing items were skipped.",
        Text::SectionVisible => "Visible",
        Text::SectionHidden => "Hidden",
        Text::SectionAlwaysHidden => "Always Hidden",
        Text::SecondaryEmpty => "No hidden icons. Hold ⌘ and drag icons left of a separator.",
        Text::SettingsScreenCaptureMissing => "Allow Screen Recording to capture menu bar icons.",
        Text::SettingsOpenScreenCapture => "Open Screen Recording Settings",
        Text::SecondaryUnavailable => {
            "Enable the secondary bar in Settings and allow Accessibility and Screen Recording."
        }
        Text::SecondaryItemUnavailable => {
            "This icon is unavailable or has no room on screen. Try showing the icons first."
        }

        Text::IconAccessibility => "Pinscher",
        Text::IconTooltip => "Click to show or hide icons. Right-click for options.",
        Text::SeparatorAccessibility => "Pinscher separator",
        Text::AlwaysHiddenAccessibility => "Pinscher always-hidden separator",
        Text::MenuRevealAll => "Reveal All Icons to Arrange…",
        Text::MenuPreferences => "Settings…",
        Text::MenuAbout => "About Pinscher",
        Text::MenuQuit => "Quit Pinscher",
        Text::MenuLaunchAtLogin => "Launch at Login",
        Text::WarningSeparatorOrder => {
            "Icons can't be hidden: the separator must be to the left of the Pinscher icon. Hold ⌘ and drag to reorder."
        }
        Text::WarningShortcutUnavailable => {
            "The keyboard shortcut is unavailable. Choose another one in Settings."
        }
        Text::LoginRequiresApproval => "Allow Pinscher in System Settings › General › Login Items.",
        Text::LoginUnavailable => {
            "Launch at login only works when Pinscher runs from its app bundle."
        }
        Text::SettingsTitle => "Pinscher Settings",
        Text::SettingsGeneral => "General",
        Text::SettingsShortcut => "Show or hide icons:",
        Text::SettingsShortcutRecord => "Record Shortcut",
        Text::SettingsShortcutRecording => "Press a shortcut… (Esc to cancel)",
        Text::SettingsShortcutClear => "Clear",
        Text::SettingsShortcutNone => "None",
        Text::SettingsAutoHide => "Hide icons again automatically after",
        Text::SettingsAutoHideSeconds => "seconds",
        Text::SettingsHideOnLaunch => "Hide icons as soon as Pinscher starts",
        Text::SettingsAdvanced => "Advanced",
        Text::SettingsAlwaysHidden => "Add an always-hidden section (second separator)",
        Text::SettingsSecondaryBar => {
            "Show hidden icons in a bar below the menu bar (⌥-click the icon)"
        }
        Text::SettingsAccessibilityMissing => {
            "Pinscher needs Accessibility permission for this feature."
        }
        Text::SettingsOpenSystemSettings => "Open System Settings",
        Text::SettingsNativeHiding => "Hide apps natively on macOS 27 (every display)",
        Text::SettingsNativeExplanation => {
            "Off unless you turn it on. Read this first: while icons are hidden, the name of the app using the camera or microphone may not show next to the colored dot (not yet checked on every Mac), and clicking the clock may not open Notification Center; expanding shows both again. macOS removes the apps left of the separator from every menu bar, whatever the display width. This uses a private macOS interface (the approach of the open-source Hidden Bar, not a documented Apple API) and Accessibility to read which apps are on each side. Hiding is per app: all icons of an app hide or show together. Apps that stay visible must be in the Applications folder. If anything fails, every icon is shown and the separator is used."
        }
        Text::NativeStatusActive => "Native hiding is on.",
        Text::NativeStatusUnsupportedOs => "Native hiding needs macOS 27. The separator is used.",
        Text::NativeStatusEngineUnavailable => {
            "This macOS build does not offer native hiding. The separator is used."
        }
        Text::NativeStatusOutsideApplications => {
            "Native hiding needs Pinscher in the Applications folder, with no other copy installed. The separator is used until then."
        }
        Text::NativeStatusBlocked => {
            "Native hiding stopped after a failure and stays off until Pinscher restarts. The separator is used."
        }
        Text::NativeStatusAccessibilityMissing => {
            "Allow Accessibility to hide natively. The separator is used until then."
        }
        Text::WarningNativeFailed => {
            "Native hiding failed, so every icon is shown. The separator is used until Pinscher restarts."
        }
        Text::WarningNativeUnnamedItem => {
            "An icon right of the separator cannot be kept visible natively. Move it left of the separator, or turn off native hiding in Settings."
        }
        Text::WarningNativeSplitApps => {
            "Some apps have icons on both sides. macOS hides an app's icons together, so they stay visible."
        }
        Text::WarningNativeAccessibilityRevoked => {
            "Accessibility was turned off, so every icon is shown."
        }
        Text::WarningNativeNeedsAccessibility => {
            "To hide icons on every display, allow Accessibility in Settings."
        }
        Text::WarningSystemOverflow => {
            "The macOS menu of hidden icons (») is open and was showing them next to the app menus, so every icon is shown. Close it to hide icons again."
        }
        Text::WarningNativeReleaseFailed => {
            "macOS did not confirm that hidden icons were shown again. Pinscher keeps trying; quit Pinscher to show them for sure."
        }
        Text::WarningNativeUnreadableApp => {
            "An app did not answer and cannot be named, so nothing was hidden natively. Try again in a moment, or turn off native hiding in Settings."
        }
        Text::WarningNativeAppOutsideApplications => {
            "An app that should stay visible runs outside the Applications folder, where macOS would hide it anyway, so nothing was hidden natively. Move it to Applications or left of the separator."
        }
        Text::WarningNativeAmbiguousAppCopy => {
            "An app that should stay visible has more than one copy, or runs from a copy other than the one macOS knows, so nothing was hidden natively. Keep a single copy in Applications."
        }
    }
}

#[allow(clippy::too_many_lines, reason = "one arm per text")]
fn pt_br(text: Text) -> &'static str {
    match text {
        Text::SettingsLayout => "Layout",
        Text::LayoutRefresh => "Atualizar e organizar…",
        Text::LayoutRestore => "Restaurar organização salva",
        Text::LayoutGuide => {
            "Esta lista acompanha a sua barra de menus. Segure ⌘ e arraste um ícone para a esquerda da barra do Pinscher para ocultá-lo, ou para a direita para mostrá-lo."
        }
        Text::LayoutSystemItem => "Item do sistema",
        Text::LayoutInstructions => {
            "Ícones ocultos ficam visíveis durante a organização. Feche os Ajustes para ocultá-los."
        }
        Text::LayoutEmpty => "Nenhum item encontrado. Permita Acessibilidade e atualize.",
        Text::LayoutBusy => "Movendo um ícone…",
        Text::LayoutMoveFailed => "Não foi possível mover o ícone. Atualize e tente de novo.",
        Text::LayoutSaveFailed => "O ícone foi movido, mas não foi possível salvar a organização.",
        Text::LayoutRestored => {
            "Organização salva restaurada onde possível. Itens ausentes foram ignorados."
        }
        Text::SectionVisible => "Visível",
        Text::SectionHidden => "Oculto",
        Text::SectionAlwaysHidden => "Sempre oculto",
        Text::SecondaryEmpty => {
            "Nenhum ícone oculto. Segure ⌘ e arraste ícones à esquerda de um separador."
        }
        Text::SettingsScreenCaptureMissing => {
            "Permita Gravação de Tela para capturar ícones da barra de menus."
        }
        Text::SettingsOpenScreenCapture => "Abrir ajustes de Gravação de Tela",
        Text::SecondaryUnavailable => {
            "Ative a segunda barra nos Ajustes e permita Acessibilidade e Gravação de Tela."
        }
        Text::SecondaryItemUnavailable => {
            "Este ícone está indisponível ou não cabe na tela. Tente mostrar os ícones primeiro."
        }

        Text::IconAccessibility => "Pinscher",
        Text::IconTooltip => {
            "Clique para mostrar ou ocultar ícones. Clique com o botão direito para opções."
        }
        Text::SeparatorAccessibility => "Separador do Pinscher",
        Text::AlwaysHiddenAccessibility => "Separador sempre oculto do Pinscher",
        Text::MenuRevealAll => "Revelar todos os ícones para organizar…",
        Text::MenuPreferences => "Ajustes…",
        Text::MenuAbout => "Sobre o Pinscher",
        Text::MenuQuit => "Encerrar o Pinscher",
        Text::MenuLaunchAtLogin => "Iniciar com o login",
        Text::WarningSeparatorOrder => {
            "Não dá para ocultar ícones: o separador precisa ficar à esquerda do ícone do Pinscher. Segure ⌘ e arraste para reordenar."
        }
        Text::WarningShortcutUnavailable => {
            "O atalho de teclado não está disponível. Escolha outro nos Ajustes."
        }
        Text::LoginRequiresApproval => {
            "Permita o Pinscher em Ajustes do Sistema › Geral › Itens de Início."
        }
        Text::LoginUnavailable => {
            "Iniciar com o login só funciona quando o Pinscher roda a partir do app."
        }
        Text::SettingsTitle => "Ajustes do Pinscher",
        Text::SettingsGeneral => "Geral",
        Text::SettingsShortcut => "Mostrar ou ocultar ícones:",
        Text::SettingsShortcutRecord => "Gravar atalho",
        Text::SettingsShortcutRecording => "Pressione um atalho… (Esc cancela)",
        Text::SettingsShortcutClear => "Limpar",
        Text::SettingsShortcutNone => "Nenhum",
        Text::SettingsAutoHide => "Ocultar ícones de novo automaticamente após",
        Text::SettingsAutoHideSeconds => "segundos",
        Text::SettingsHideOnLaunch => "Ocultar os ícones assim que o Pinscher abrir",
        Text::SettingsAdvanced => "Avançado",
        Text::SettingsAlwaysHidden => "Adicionar seção sempre oculta (segundo separador)",
        Text::SettingsSecondaryBar => {
            "Mostrar ícones ocultos numa barra abaixo da barra de menus (⌥ + clique no ícone)"
        }
        Text::SettingsAccessibilityMissing => {
            "O Pinscher precisa da permissão de Acessibilidade para este recurso."
        }
        Text::SettingsOpenSystemSettings => "Abrir Ajustes do Sistema",
        Text::SettingsNativeHiding => "Ocultar apps de forma nativa no macOS 27 (todas as telas)",
        Text::SettingsNativeExplanation => {
            "Desligado até você ligar. Leia antes: com ícones ocultos, o nome do app que usa câmera ou microfone pode não aparecer ao lado do ponto colorido (ainda não verificado em todo Mac), e o clique no relógio pode não abrir a Central de Notificações; expandir devolve os dois. O macOS retira de todas as barras de menus os apps à esquerda do separador, seja qual for a largura da tela. Isso usa uma interface privada do macOS (a técnica do Hidden Bar, projeto aberto, e não uma API documentada pela Apple) e a Acessibilidade para ler em que lado fica cada app. A ocultação é por app: todos os ícones de um app são ocultados ou mostrados juntos. Os apps que ficam visíveis precisam estar na pasta Aplicativos. Se algo falhar, todos os ícones aparecem e o separador é usado."
        }
        Text::NativeStatusActive => "A ocultação nativa está ativa.",
        Text::NativeStatusUnsupportedOs => {
            "A ocultação nativa precisa do macOS 27. O separador é usado."
        }
        Text::NativeStatusEngineUnavailable => {
            "Esta versão do macOS não oferece a ocultação nativa. O separador é usado."
        }
        Text::NativeStatusOutsideApplications => {
            "A ocultação nativa precisa do Pinscher na pasta Aplicativos, sem outra cópia instalada. Até lá, o separador é usado."
        }
        Text::NativeStatusBlocked => {
            "A ocultação nativa parou após uma falha e fica desligada até o Pinscher reabrir. O separador é usado."
        }
        Text::NativeStatusAccessibilityMissing => {
            "Permita a Acessibilidade para ocultar de forma nativa. Até lá, o separador é usado."
        }
        Text::WarningNativeFailed => {
            "A ocultação nativa falhou, por isso todos os ícones aparecem. O separador é usado até o Pinscher reabrir."
        }
        Text::WarningNativeUnnamedItem => {
            "Um ícone à direita do separador não pode ficar visível no modo nativo. Mova-o para a esquerda do separador ou desligue a ocultação nativa nos Ajustes."
        }
        Text::WarningNativeSplitApps => {
            "Alguns apps têm ícones dos dois lados. O macOS oculta os ícones de um app juntos, por isso eles continuam visíveis."
        }
        Text::WarningNativeAccessibilityRevoked => {
            "A Acessibilidade foi desligada, por isso todos os ícones aparecem."
        }
        Text::WarningNativeNeedsAccessibility => {
            "Para ocultar ícones em todas as telas, permita a Acessibilidade nos Ajustes."
        }
        Text::WarningSystemOverflow => {
            "O menu de ícones ocultos do macOS (») está aberto e os mostrava ao lado dos menus dos apps, por isso todos os ícones aparecem. Feche-o para ocultar de novo."
        }
        Text::WarningNativeReleaseFailed => {
            "O macOS não confirmou que os ícones ocultos voltaram. O Pinscher continua tentando; encerre o Pinscher para mostrá-los com certeza."
        }
        Text::WarningNativeUnreadableApp => {
            "Um app não respondeu e não pode ser identificado, por isso nada foi ocultado no modo nativo. Tente de novo em instantes ou desligue a ocultação nativa nos Ajustes."
        }
        Text::WarningNativeAppOutsideApplications => {
            "Um app que deveria ficar visível roda fora da pasta Aplicativos, onde o macOS o ocultaria mesmo assim, por isso nada foi ocultado no modo nativo. Mova-o para Aplicativos ou para a esquerda do separador."
        }
        Text::WarningNativeAmbiguousAppCopy => {
            "Um app que deveria ficar visível tem mais de uma cópia, ou roda de uma cópia diferente da que o macOS conhece, por isso nada foi ocultado no modo nativo. Deixe uma única cópia em Aplicativos."
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_portuguese_for_any_pt_tag() {
        assert_eq!(Lang::from_preferred(["pt-BR"]), Lang::PtBr);
        assert_eq!(Lang::from_preferred(["pt_PT"]), Lang::PtBr);
        assert_eq!(Lang::from_preferred(["PT"]), Lang::PtBr);
    }

    #[test]
    fn picks_first_supported_language_in_order() {
        assert_eq!(Lang::from_preferred(["de-DE", "en-GB", "pt-BR"]), Lang::En);
        assert_eq!(Lang::from_preferred(["fr", "pt-BR", "en"]), Lang::PtBr);
    }

    #[test]
    fn falls_back_to_english() {
        assert_eq!(Lang::from_preferred(["ja-JP", "de"]), Lang::En);
        assert_eq!(Lang::from_preferred([]), Lang::En);
        assert_eq!(Lang::from_preferred([""]), Lang::En);
    }

    #[test]
    fn languages_differ_where_expected() {
        assert_ne!(
            text(Lang::En, Text::MenuQuit),
            text(Lang::PtBr, Text::MenuQuit)
        );
        assert_eq!(text(Lang::PtBr, Text::MenuQuit), "Encerrar o Pinscher");
    }
}
