//! What the in-game screens narrate where vanilla's override
//! `getNarrationMessage` or `updateNarrationState`: the `ScreenInfo`s their
//! drawers begin. Built only while the narrator records (`begin_screen`'s
//! closure), with the translator given so tests can see the keys.
use horizon_client::widgets::{ElementType, ScreenInfo, join_for_narration};

/// A translation of `key` with plain arguments (`I18n.get`).
pub(super) type Tr<'a> = &'a dyn Fn(&str, &[&str]) -> String;

/// The game's translator.
pub(super) fn tr(key: &str, args: &[&str]) -> String {
    horizon_client::screen_narrator::translate(key, args)
}

/// `CommonComponents.joinLines`: the parts, a line each.
#[cfg(test)]
fn join_lines(parts: &[&str]) -> String {
    parts.join("\n")
}

/// `ChatScreen.updateNarrationState` (and `InBedChatScreen`'s): its title,
/// how to send (and that the chat is restricted), and the message typed so
/// far one level in. No widget and no navigation.
pub(super) fn chat(in_bed: bool, value: &str, restricted: bool, tr: Tr<'_>) -> ScreenInfo {
    let usage = tr("chat_screen.usage", &[]);
    let usage = if restricted {
        join_for_narration(&[&usage, &tr("chat_screen.restricted.narration", &[])])
    } else {
        usage
    };
    let id = if in_bed { "chat/in_bed" } else { "chat" };
    let info = ScreenInfo::new(id, tr("chat_screen.title", &[]))
        .without_widgets()
        .without_navigation()
        .element(ElementType::Usage, 0, usage);
    if value.is_empty() {
        info
    } else {
        info.element(ElementType::Title, 1, tr("chat_screen.message", &[value]))
    }
}

/// `LevelLoadingScreen`: no title and no navigation; `updateNarratedWidget`
/// says the server's progress (`loading.progress`, floored to a percent) in
/// the title's place when there is one, and `extractRenderState` narrates
/// what changed every 2 s.
pub(super) fn level_loading(progress: Option<f32>, tr: Tr<'_>) -> ScreenInfo {
    let info = ScreenInfo::new("level_loading", "")
        .without_widgets()
        .without_navigation()
        .repeat_every(2000);
    match progress {
        Some(p) => {
            let percent = ((p * 100.0).floor() as i32).to_string();
            info.element(ElementType::Title, 0, tr("loading.progress", &[&percent]))
        }
        None => info,
    }
}

/// `ReceivingLevelScreen`: `GameNarrator.NO_TITLE`, no widgets and no
/// navigation; nothing is narrated while it waits, and `onClose` says
/// `narrator.ready_to_play`.
pub(super) fn receiving_level() -> ScreenInfo {
    ScreenInfo::new("receiving_level", "")
        .without_widgets()
        .without_navigation()
}

/// `BookEditScreen`: `GameNarrator.NO_TITLE` and no narrated page text; the
/// page indicator is only drawn, never narrated.
pub(super) fn book_edit() -> ScreenInfo {
    ScreenInfo::new("book/edit", "")
}

/// `BookViewScreen` (and `LecternScreen`): `GameNarrator.NO_TITLE`, nothing
/// else narrated apart from its buttons.
pub(super) fn book_view() -> ScreenInfo {
    ScreenInfo::new("book/view", "")
}

/// An `AbstractContainerScreen` opens: its narration is its title, which
/// its drawer names with `name_container` once it knows the menu (the
/// creative inventory's is empty). Slots are never narrated.
pub(super) fn begin_container(id: &'static str) {
    horizon_client::widgets::begin_screen(|| ScreenInfo::new(id, ""));
}

/// The open container screen's title (`AbstractContainerScreen`'s `title`).
pub(super) fn name_container(title: impl FnOnce() -> String) {
    horizon_client::widgets::screen_mut(|s| s.title = title());
}

/// `ConfirmScreen.getNarrationMessage` (`PackConfirmScreen`,
/// `ConfirmLinkScreen`, `DialogScreen.WarningScreen`): the title and the
/// message.
pub(super) fn confirm(id: &str, title: &str, message: &str) -> ScreenInfo {
    ScreenInfo::new(id, join_for_narration(&[title, message]))
}

/// `PopupScreen.getNarrationMessage`: the title and the messages, a line each.
#[cfg(test)]
pub(super) fn popup(id: &str, title: &str, messages: &[&str]) -> ScreenInfo {
    ScreenInfo::new(id, join_for_narration(&[title, &join_lines(messages)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "key(arg, …)": which key and arguments the narration says.
    fn keys(key: &str, args: &[&str]) -> String {
        if args.is_empty() {
            key.to_owned()
        } else {
            format!("{key}({})", args.join(", "))
        }
    }

    #[test]
    fn the_chat_narrates_its_usage_and_the_message_typed_but_no_widget() {
        let empty = chat(false, "", false, &keys);
        assert_eq!(empty.id, "chat");
        assert_eq!(empty.title, "chat_screen.title");
        assert!(!empty.widgets && !empty.navigation);
        assert_eq!(
            empty.extra,
            [(ElementType::Usage, 0, vec!["chat_screen.usage".to_owned()])]
        );
        let typed = chat(true, "hello", true, &keys);
        assert_eq!(typed.id, "chat/in_bed");
        assert_eq!(
            typed.extra,
            [
                (
                    ElementType::Usage,
                    0,
                    vec!["chat_screen.usage. chat_screen.restricted.narration".to_owned()]
                ),
                (
                    ElementType::Title,
                    1,
                    vec!["chat_screen.message(hello)".to_owned()]
                ),
            ]
        );
    }

    #[test]
    fn level_loading_says_its_progress_in_the_title_place_every_two_seconds() {
        let waiting = level_loading(None, &keys);
        assert_eq!(waiting.title, "");
        assert!(waiting.extra.is_empty());
        assert!(!waiting.navigation);
        assert_eq!(waiting.repeat_ms, Some(2000));
        let loading = level_loading(Some(0.567), &keys);
        assert_eq!(
            loading.extra,
            [(
                ElementType::Title,
                0,
                vec!["loading.progress(56)".to_owned()]
            )]
        );
    }

    #[test]
    fn receiving_level_has_no_title_navigation_or_repeated_narration() {
        let info = receiving_level();
        assert_eq!(info.id, "receiving_level");
        assert_eq!(info.title, "", "GameNarrator.NO_TITLE");
        assert!(info.extra.is_empty());
        assert!(!info.widgets && !info.navigation);
        assert_eq!(info.repeat_ms, None);
    }

    #[test]
    fn books_have_no_title() {
        // BookEditScreen and BookViewScreen pass GameNarrator.NO_TITLE.
        assert_eq!(book_edit().title, "");
        assert_eq!(book_view().title, "");
    }

    #[test]
    fn confirm_and_popup_screens_join_their_title_and_message() {
        assert_eq!(
            confirm("link", "Open this?", "https://example.com").title,
            "Open this?. https://example.com"
        );
        assert_eq!(
            popup("lock", "Lock difficulty", &["Are you sure?", "Really?"]).title,
            "Lock difficulty. Are you sure?\nReally?"
        );
    }
}
