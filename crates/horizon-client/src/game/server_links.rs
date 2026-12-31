//! ServerLinksScreen (1.21.5): the pause menu's "Server Links..." button, when
//! a server sent ClientboundServerLinksPacket: a list of the server's links, each
//! asking ConfirmLinkScreen first (`confirmLink(this, link, false)`), and Back.
//! ConfirmLinkScreen lives here too.
use super::{Game, Screen, packs::open_uri};
use horizon_client::{Result, clipboard::Clipboard, hud::HudBatch, text::Text, ui};
use horizon_protocol::packets::configuration::{ServerLink, ServerLinkKind};

/// HeaderAndFooterLayout's header and footer heights.
const HEADER: f32 = 33.0;
const FOOTER: f32 = 33.0;
/// LinkList: 310 wide buttons in 25 pixel rows (DEFAULT_ITEM_HEIGHT).
const LINK_WIDTH: f32 = 310.0;
const ROW: f32 = 25.0;

/// The ServerLinks screen's state: ScrollableLayout's scroll and the link
/// ConfirmLinkScreen is asking about (`Screen::ConfirmLink`).
#[derive(Default)]
pub(super) struct LinksUi {
    pub scroll: f32,
    pub confirm: Option<String>,
    /// `ConfirmLinkScreen.trusted`: the pause menu's buttons ask with the
    /// trusted text and no warning; a server's link is untrusted.
    pub trusted: bool,
    /// The screen the confirmation returns to (its parent); Server Links when unset.
    pub back: Option<Screen>,
}

/// `Util.parseAndValidateUntrustedUri`: an absolute `http`/`https` URI
/// (java.net.URI's scheme then the allowlist; whitespace-free).
pub(super) fn valid_untrusted_uri(uri: &str) -> bool {
    let Some(colon) = uri.find(':') else {
        return false;
    };
    let scheme = &uri[..colon];
    let mut chars = scheme.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return false;
    }
    if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
        return false;
    }
    !uri.chars().any(|c| c.is_control() || c == ' ')
}
/// `ServerLinks.findKnownType`: the first entry whose kind is the requested
/// known link type; custom labels never match. 1.21.5 calls it with
/// `BUG_REPORT` when building disconnection details.
#[allow(dead_code)] // the disconnect screen does not show the server's bug-report link yet
pub(super) fn find_known_type(links: &[ServerLink], kind: i32) -> Option<&ServerLink> {
    links
        .iter()
        .find(|l| matches!(l.kind, ServerLinkKind::Known(id) if id == kind))
}

/// `ClientCommonPacketListenerImpl.handleServerLinks`: keep only the links
/// that validate, warning about the dropped ones.
pub(super) fn trusted(links: Vec<ServerLink>) -> Vec<ServerLink> {
    links
        .into_iter()
        .filter(|l| {
            let ok = valid_untrusted_uri(&l.link);
            if !ok {
                log::warn!("Horizon: server sent an invalid link: {}", l.link);
            }
            ok
        })
        .collect()
}
/// `ServerLinks.Entry.displayName`: `known_server_link.<name>` for a known
/// type (ByIdMap.ZERO reads unknown ids as `report_bug`), the component else.
fn link_label(link: &ServerLink) -> Text {
    const KNOWN: [&str; 10] = [
        "report_bug",
        "community_guidelines",
        "support",
        "status",
        "feedback",
        "community",
        "website",
        "forums",
        "news",
        "announcements",
    ];
    match &link.kind {
        ServerLinkKind::Known(id) => Text::translate(
            &format!(
                "known_server_link.{}",
                KNOWN.get(*id as usize).copied().unwrap_or(KNOWN[0])
            ),
            &[],
        ),
        ServerLinkKind::Custom(tag) => {
            horizon_client::scoreboard::comp_text(&horizon_client::scoreboard::tag_to_json(tag))
        }
    }
}

/// AbstractSelectionList.maxScrollAmount: the rows, 4 below the list's top.
fn scroll_limit(h: f32, n: usize) -> f32 {
    (n as f32 * ROW + 4.0 - (h - HEADER - FOOTER)).max(0.0)
}
/// The link buttons' corners: LinkList.updateSize puts them at `width / 2 - 155`,
/// each at its row's top (getRowTop: the list's top + 4 - scroll + 25 * i).
fn link_buttons(w: f32, scroll: f32, n: usize) -> Vec<(f32, f32)> {
    let x = (w / 2.0).floor() - 155.0;
    (0..n)
        .map(|i| (x, HEADER + 4.0 - scroll + i as f32 * ROW))
        .collect()
}
fn back_button(w: f32, h: f32) -> (f32, f32) {
    (
        ((w - 200.0) / 2.0).floor(),
        h - FOOTER + ((FOOTER - 20.0) / 2.0).floor(),
    )
}

impl Game<'_> {
    /// `connection.serverLinks()`: the links the open server sent (empty for
    /// a world without a connection or one that sent none).
    pub(super) fn server_links(&self) -> &[ServerLink] {
        self.remote
            .as_ref()
            .map_or(&[], |r| r.server_links.as_slice())
    }
    /// ServerLinksScreen: the title in the header, the LinkList, Back in the footer.
    pub(super) fn draw_server_links(&mut self, batch: &mut HudBatch) {
        horizon_client::widgets::begin_screen(|| {
            horizon_client::widgets::ScreenInfo::new(
                "server_links",
                super::screen_info::tr("menu.server_links.title", &[]),
            )
        });
        let atlas = &self.gui.atlas;
        let (w, h) = (batch.width, batch.height);
        ui::menu_background(batch, atlas, 0.0, 0.0, w, h, true);
        let links = self.server_links().to_vec();
        self.links_ui.scroll = self
            .links_ui
            .scroll
            .clamp(0.0, scroll_limit(h, links.len()));
        let scroll = self.links_ui.scroll.trunc();
        let title = Text::translate("menu.server_links.title", &[]);
        let tw = atlas.font.width_text(&title);
        batch.text_styled(
            atlas,
            &title,
            ((w - tw) / 2.0).floor(),
            12.0,
            u32::MAX,
            true,
        );
        ui::list_background(batch, atlas, HEADER, h - FOOTER, true);
        let first = batch.vertices.len();
        let inside = self.cursor.1 >= HEADER && self.cursor.1 < h - FOOTER;
        for (link, (x, y)) in links.iter().zip(link_buttons(w, scroll, links.len())) {
            let hover = inside && ui::hovered(self.cursor, x, y, LINK_WIDTH, 20.0);
            ui::button(
                batch,
                atlas,
                x,
                y,
                LINK_WIDTH,
                20.0,
                &link_label(link),
                true,
                hover,
            );
        }
        batch.clip_since(first, 0.0, HEADER, w, h - FOOTER);
        ui::separators(batch, atlas, HEADER, h - FOOTER, true);
        // getScrollbarPosition: the row's right (left 2 in from width / 2 - 155) + 8.
        ui::scrollbar(
            batch,
            atlas,
            (w / 2.0).floor() - 153.0 + LINK_WIDTH + 8.0,
            HEADER,
            h - FOOTER,
            links.len() as f32 * ROW + 4.0,
            scroll,
        );
        let (bx, by) = back_button(w, h);
        let hover = ui::hovered(self.cursor, bx, by, 200.0, 20.0);
        ui::action_button(
            batch,
            atlas,
            horizon_client::widgets::Action::Back,
            bx,
            by,
            200.0,
            20.0,
            &Text::translate("gui.back", &[]),
            true,
            hover,
        );
    }
    /// A click on `Screen::ServerLinks`: a link (ConfirmLinkScreen, untrusted) or Back.
    pub(super) fn server_links_click(&mut self) -> Result<()> {
        let (w, h) = self.gui_size();
        let links = self.server_links().to_vec();
        let scroll = self.links_ui.scroll.trunc();
        let inside = self.cursor.1 >= HEADER && self.cursor.1 < h - FOOTER;
        if inside
            && let Some(i) = link_buttons(w, scroll, links.len())
                .iter()
                .position(|(x, y)| ui::hovered(self.cursor, *x, *y, LINK_WIDTH, 20.0))
        {
            self.audio.play_button_click();
            // ConfirmLinkScreen.confirmLink(this, link, false): always asks.
            self.links_ui.confirm = Some(links[i].link.clone());
            self.links_ui.trusted = false;
            self.links_ui.back = None;
            self.screen = Screen::ConfirmLink;
            return Ok(());
        }
        let (bx, by) = back_button(w, h);
        if ui::hovered(self.cursor, bx, by, 200.0, 20.0) {
            self.audio.play_button_click();
            self.screen = Screen::Paused;
        }
        Ok(())
    }
    /// `ConfirmLinkScreen.confirmLinkNow(parent, uri, true)`: ask about a link
    /// Mojang's own button names, whatever the "Web Links" options say.
    pub(super) fn confirm_trusted_link(&mut self, url: &str, parent: Screen) {
        self.links_ui.confirm = Some(url.to_owned());
        self.links_ui.trusted = true;
        self.links_ui.back = Some(parent);
        self.screen = Screen::ConfirmLink;
    }
    /// The screen `ConfirmLinkScreen`'s callback returns to (`setScreen(parent)`).
    pub(super) fn confirm_link_back(&self) -> Screen {
        self.links_ui.back.unwrap_or(Screen::ServerLinks)
    }
    /// AbstractSelectionList.mouseScrolled: half a row a notch.
    pub(super) fn server_links_scroll(&mut self, delta: f32) {
        let (_, h) = self.gui_size();
        self.links_ui.scroll = (self.links_ui.scroll - delta * ROW / 2.0)
            .clamp(0.0, scroll_limit(h, self.server_links().len()));
    }
    /// `ConfirmLinkScreen` (untrusted): "Are you sure you want to open the
    /// following website?", the link, the red warning, and Yes / Copy Link to
    /// Clipboard / No.
    pub(super) fn draw_confirm_link(&mut self, batch: &mut HudBatch) {
        let atlas = &self.gui.atlas;
        let (w, h) = (batch.width, batch.height);
        ui::menu_background(batch, atlas, 0.0, 0.0, w, h, true);
        let url = self.links_ui.confirm.clone().unwrap_or_default();
        let trusted = self.links_ui.trusted;
        horizon_client::widgets::begin_screen(|| {
            let title = if trusted {
                "chat.link.confirmTrusted"
            } else {
                "chat.link.confirm"
            };
            super::screen_info::confirm(
                "server_links/confirm_link",
                &super::screen_info::tr(title, &[]),
                &url,
            )
        });
        let layout = confirm_link_layout(atlas, (w, h), &url, trusted);
        for (line, x, y) in &layout.lines {
            batch.text_styled(atlas, line, *x, *y, u32::MAX, true);
        }
        let labels = confirm_link_labels(self.links_ui.trusted);
        // Its third button answers no, as Escape does.
        if let Some(&(x, y)) = layout.buttons.get(2) {
            horizon_client::widgets::declare_action(
                horizon_client::widgets::Action::Cancel,
                [x, y, 100.0, 20.0],
                true,
            );
        }
        for ((x, y), key) in layout.buttons.iter().zip(labels) {
            let hover = ui::hovered(self.cursor, *x, *y, 100.0, 20.0);
            ui::button(
                batch,
                atlas,
                *x,
                *y,
                100.0,
                20.0,
                &Text::translate(key, &[]),
                true,
                hover,
            );
        }
    }
    /// ConfirmLinkScreen's answer: yes opens the browser, the middle button
    /// copies the link, no closes; all return to Server Links.
    pub(super) fn confirm_link_click(&mut self) {
        let (w, h) = self.gui_size();
        let url = self.links_ui.confirm.clone().unwrap_or_default();
        let layout = confirm_link_layout(&self.gui.atlas, (w, h), &url, self.links_ui.trusted);
        for (i, (x, y)) in layout.buttons.iter().enumerate() {
            if !ui::hovered(self.cursor, *x, *y, 100.0, 20.0) {
                continue;
            }
            self.audio.play_button_click();
            match i {
                0 => open_uri(&url),
                1 => {
                    self.clipboard.set(&url);
                }
                _ => {}
            }
            self.screen = self.confirm_link_back();
            return;
        }
    }
}

/// A confirm screen's laid-out text (title, message, extra warning lines) and
/// button corners; the whole column centred (ConfirmScreen.init).
struct ConfirmLayout {
    lines: Vec<(Text, f32, f32)>,
    buttons: Vec<(f32, f32)>,
}
/// `ConfirmScreen.init`: title, message wrapped to `width - 50` (15 rows at
/// most), the extra lines, then a button row `spacing` 4 with `paddingTop` 16.
fn confirm_layout(
    font: &horizon_client::font::Font,
    (w, h): (f32, f32),
    title: &Text,
    message: &Text,
    extra: &[Text],
    button_widths: &[f32],
) -> ConfirmLayout {
    let message: Vec<Text> = font
        .split_lines(message, w - 50.0)
        .into_iter()
        .take(15)
        .map(|(line, _)| line)
        .collect();
    // LinearLayout vertical spacing 8; the button row's children pad 16 on top.
    let extra_h = 17.0 * extra.len() as f32;
    let mh = 9.0 * message.len() as f32;
    let total = 9.0 + 8.0 + mh + extra_h + 8.0 + 16.0 + 20.0;
    let mut y = ((h - total) / 2.0).trunc();
    let mut lines = Vec::new();
    let mut push = |line: &Text, at: f32| {
        let lw = font.width_text(line);
        lines.push((line.clone(), ((w - lw) / 2.0).trunc(), at));
    };
    push(title, y);
    y += 17.0;
    for line in &message {
        push(line, y);
        y += 9.0;
    }
    for line in extra {
        y += 8.0;
        push(line, y);
        y += 9.0;
    }
    let row_w: f32 = button_widths.iter().sum::<f32>() + 4.0 * (button_widths.len() - 1) as f32;
    let by = y + 8.0 + 16.0;
    let mut bx = ((w - row_w) / 2.0).trunc();
    let buttons = button_widths
        .iter()
        .map(|bw| {
            let p = (bx, by);
            bx += bw + 4.0;
            p
        })
        .collect();
    ConfirmLayout { lines, buttons }
}
fn confirm_link_layout(
    atlas: &horizon_client::hud::HudAtlas,
    size: (f32, f32),
    url: &str,
    trusted: bool,
) -> ConfirmLayout {
    // ConfirmLinkScreen: `chat.link.confirm` (`confirmTrusted` when trusted),
    // the link as the message, and for an untrusted link `chat.link.warning`
    // in its red (0xFFCCCC).
    let warning = [Text::translate("chat.link.warning", &[]).with_color(0xFFCCCC)];
    confirm_layout(
        &atlas.font,
        size,
        &Text::translate(
            if trusted {
                "chat.link.confirmTrusted"
            } else {
                "chat.link.confirm"
            },
            &[],
        ),
        &Text::literal(url.to_owned()),
        if trusted { &[] } else { &warning },
        &[100.0; 3],
    )
}
/// `ConfirmLinkScreen`'s yes, copy and no labels: Open in Browser and Cancel
/// when trusted.
fn confirm_link_labels(trusted: bool) -> [&'static str; 3] {
    if trusted {
        ["chat.link.open", "gui.copy_link_to_clipboard", "gui.cancel"]
    } else {
        ["gui.yes", "gui.copy_link_to_clipboard", "gui.no"]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trusted_link_asks_with_open_in_browser_and_cancel() {
        // ConfirmLinkScreen: trusted swaps yes/no for chat.link.open / gui.cancel.
        assert_eq!(
            confirm_link_labels(true),
            ["chat.link.open", "gui.copy_link_to_clipboard", "gui.cancel"]
        );
        assert_eq!(
            confirm_link_labels(false),
            ["gui.yes", "gui.copy_link_to_clipboard", "gui.no"]
        );
    }

    #[test]
    fn find_known_type_returns_first_matching_known_link() {
        let links = vec![
            ServerLink {
                kind: ServerLinkKind::Custom(horizon_protocol::text::literal("Custom")),
                link: "https://custom.example".into(),
            },
            ServerLink {
                kind: ServerLinkKind::Known(1),
                link: "https://status.example".into(),
            },
            ServerLink {
                kind: ServerLinkKind::Known(1),
                link: "https://second.example".into(),
            },
            ServerLink {
                kind: ServerLinkKind::Known(0),
                link: "https://bugs.example".into(),
            },
        ];
        assert_eq!(
            find_known_type(&links, 1).map(|l| l.link.as_str()),
            Some("https://status.example")
        );
        assert_eq!(
            find_known_type(&links, 0).map(|l| l.link.as_str()),
            Some("https://bugs.example")
        );
        assert!(find_known_type(&links, 2).is_none());
    }

    #[test]
    fn untrusted_uris_are_http_or_https_with_a_scheme() {
        for ok in [
            "https://example.net/x",
            "http://example.net",
            "HTTPS://EXAMPLE.NET",
        ] {
            assert!(valid_untrusted_uri(ok), "{ok}");
        }
        for bad in [
            "example.net/no-scheme",
            "ftp://example.net",
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://exa mple.net",
            "://example.net",
            "",
        ] {
            assert!(!valid_untrusted_uri(bad), "{bad}");
        }
    }
}
