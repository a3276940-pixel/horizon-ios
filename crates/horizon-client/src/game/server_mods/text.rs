//! `horizon_server_mods::messenger::Message` as the game's `Text`.
use horizon_client::text::{ClickEvent, Style, Text};
use horizon_server_mods::messenger::{Click, Message};

pub(super) fn to_text(message: &Message) -> Text {
    let mut out = Text::empty();
    for piece in &message.0 {
        let style = Style {
            color: piece.style.color,
            bold: piece.style.bold.then_some(true),
            italic: piece.style.italic.then_some(true),
            underlined: piece.style.underlined.then_some(true),
            strikethrough: piece.style.strikethrough.then_some(true),
            obfuscated: piece.style.obfuscated.then_some(true),
            click: piece.click.as_ref().map(|c| match c {
                Click::Run(c) => ClickEvent::RunCommand(c.clone()),
                Click::Suggest(c) => ClickEvent::SuggestCommand(c.clone()),
                Click::Copy(c) => ClickEvent::CopyToClipboard(c.clone()),
                Click::Url(u) => ClickEvent::OpenUrl(u.clone()),
            }),
            hover: piece.hover.as_ref().map(|h| Box::new(to_text(h))),
            ..Style::default()
        };
        out.push(Text::styled(piece.text.clone(), style));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use horizon_server_mods::messenger::c;

    #[test]
    fn events_and_colours_carry_over() {
        let text = to_text(&c(["wb Title", "!/carpet x", "^g refresh"]));
        assert_eq!(text.plain(), "Title");
        let span = &text.spans[0];
        assert_eq!(span.style.color, Some(0xFFFFFF));
        assert_eq!(span.style.bold, Some(true));
        assert_eq!(
            span.style.click,
            Some(ClickEvent::RunCommand("/carpet x".into()))
        );
        assert_eq!(span.style.hover.as_ref().unwrap().plain(), "refresh");
    }
}
