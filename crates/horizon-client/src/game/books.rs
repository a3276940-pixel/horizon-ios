//! Books (`BookEditScreen`, `BookSignScreen`, `BookViewScreen`,
//! `LecternScreen`): writing pages of a book and quill (14 lines of 114
//! pixels, 1024 characters, 100 pages), signing it into a written book,
//! reading written books, and lecterns (placing a book, turning its pages
//! with a redstone pulse, the comparator output and taking the book).
use super::{Game, lan::LanHost, screen_info};
use horizon_client::{
    containers::{BlockEntity, Lectern},
    first_person::Hand,
    hud::{HudBatch, rgba},
    item_data::{StackData, WrittenBook},
    items::ItemStack,
    menu::{Kind, Menu},
    mobs::Who,
    text::Text,
    ui,
    widgets::{self, Narratable},
};
use horizon_client_input::events::KeyInput as KeyEvent;
use horizon_core::position::BlockPos;
use horizon_protocol::packets::play::{self, Clientbound as C, Serverbound as S};
use horizon_world::level::flags as level_flags;
use winit::{
    event::ElementState,
    keyboard::{KeyCode, PhysicalKey},
};

const BLACK: u32 = 0xFF00_0000;
const PAGE_CHARS: usize = 1024;
const MAX_PAGES: usize = 100;
const LINES: usize = 14;

/// `BookEditScreen.titleEdit`'s validator (`length() < 16`): at most 15 UTF-16 units.
const TITLE_UNITS: usize = 15;

/// `BookEditScreen.titleEdit.insertText` for one typed character: the title
/// takes it only while the result is still under 16 UTF-16 units.
fn title_with(title: &str, typed: char) -> Option<String> {
    let mut next = title.to_owned();
    next.push(typed);
    (next.encode_utf16().count() <= TITLE_UNITS).then_some(next)
}

/// `BookEditScreen.titleKeyPressed`'s backspace: `removeCharsFromCursor(-1)`
/// (the title's caret is always at its end).
fn title_backspaced(title: &str) -> String {
    let mut next = title.to_owned();
    next.pop();
    next
}

/// `BookEditScreen.updateButtonVisibility`: Sign and Close is active for a
/// title that is not blank (`StringUtil.isBlank`).
fn finalize_active(title: &str) -> bool {
    !title.trim().is_empty()
}

/// `BookEditScreen.titleKeyPressed`, Enter: signs for any non-empty title.
fn enter_signs(title: &str) -> bool {
    !title.is_empty()
}

/// `BookEditScreen.eraseEmptyTrailingPages`: every empty page at the end goes.
fn without_empty_trailing_pages(mut pages: Vec<String>) -> Vec<String> {
    while pages.last().is_some_and(String::is_empty) {
        pages.pop();
    }
    pages
}

/// `BookEditScreen.render`'s signing lines: x of a line centred in the
/// 114-pixel column (`left + 36 + (114 - width) / 2`, integer division).
fn centred_x(left: f32, width: f32) -> f32 {
    left + 36.0 + ((114.0 - width) / 2.0).trunc()
}
fn book_page_box() -> ui::EditBox {
    let mut edit = ui::EditBox::new(0.0, 0.0, 114.0, 9.0);
    edit.bordered = false;
    edit.multiline = true;
    edit.max_length = PAGE_CHARS;
    edit.text_color = BLACK;
    edit.focused = true;
    edit
}

pub(super) enum BookScreen {
    Edit {
        /// Inventory slot of the book (the selected hotbar slot).
        slot: usize,
        pages: Vec<String>,
        page: usize,
        signing: bool,
        title: String,
        /// `BookEditScreen.isModified`: `saveChanges` sends nothing without it.
        modified: bool,
        /// `BookEditScreen.frameTick`, for the signing cursor's blink.
        opened: std::time::Instant,
        /// BookEditScreen's page (`MultiLineEditBox`).
        page_edit: ui::EditBox,
    },
    View {
        pages: Vec<Text>,
        page: usize,
        lectern: Option<(i32, i32, i32)>,
    },
}
/// The pages a book screen reads: a written book's components (so their
/// click events stay), else a writable book's text.
fn view_pages(data: Option<&StackData>) -> Vec<Text> {
    let Some(data) = data else { return Vec::new() };
    let Some(w) = &data.written else {
        return data.writable_pages.iter().map(Text::literal).collect();
    };
    let tagged = w.page_tags.len() == w.pages.len();
    w.pages
        .iter()
        .enumerate()
        .map(|(i, page)| match tagged.then(|| &w.page_tags[i]) {
            // A component object, or a component list (`ComponentSerialization`
            // takes both; servers behind ViaVersion send the list form).
            Some(
                tag @ (horizon_world::nbt::Tag::Compound(_) | horizon_world::nbt::Tag::List(_)),
            ) => horizon_client::entity_nbt::name_text(tag),
            _ => Text::literal(page),
        })
        .collect()
}
impl Game<'_> {
    fn book_lines(&self, page: &str) -> Vec<Text> {
        self.page_lines(&Text::literal(page))
    }
    fn page_lines(&self, page: &Text) -> Vec<Text> {
        self.gui.atlas.font.split(page, 114.0)
    }
    /// `BookViewScreen.mouseClicked`: the click event of the text under the
    /// cursor on the page.
    fn book_link_at(&self, page: &Text, left: f32) -> Option<horizon_client::text::ClickEvent> {
        self.book_style_at(page, left)?.click
    }
    /// `ActiveTextCollector` over the page: the style of the character
    /// under the cursor, for its click and hover events.
    fn book_style_at(&self, page: &Text, left: f32) -> Option<horizon_client::text::Style> {
        let (mx, my) = self.cursor;
        let row = ((my - 32.0) / 9.0).floor();
        if row < 0.0 || row >= LINES as f32 {
            return None;
        }
        let lines = self.page_lines(page);
        let line = lines.get(row as usize)?.resolve_legacy();
        let mut x = mx - (left + 36.0);
        if x < 0.0 {
            return None;
        }
        for (c, style) in line.chars() {
            x -= self.gui.atlas.font.advance(c, style);
            if x < 0.0 {
                return Some(style.clone());
            }
        }
        None
    }
    /// `BookViewScreen.handleClickEvent`: a page link turns to its page
    /// (`forcePage`), a web link goes through the confirm-link flow.
    fn book_follow_link(
        &mut self,
        link: horizon_client::text::ClickEvent,
        count: usize,
        lectern: Option<(i32, i32, i32)>,
    ) {
        use horizon_client::text::ClickEvent;
        match link {
            ClickEvent::ChangePage(target) => {
                let target = (target - 1).clamp(0, count.saturating_sub(1) as i32);
                let Some(BookScreen::View { page, .. }) = self.book.as_mut() else {
                    return;
                };
                if let Some(key) = lectern {
                    // LecternScreen.forcePage: the menu's button 100 + page.
                    if target != *page as i32 {
                        self.lectern_button(key, 100 + target);
                    }
                } else if target != *page as i32 {
                    *page = target as usize;
                }
            }
            ClickEvent::OpenUrl(url) => self.click_url(url),
            // closeContainerOnServer, then clickCommandAction with no screen
            // after the command: the book closes and the command runs. A
            // lectern's screen goes with its menu.
            ClickEvent::RunCommand(command) => {
                self.close_book();
                self.click_command(&command);
            }
            // Screen.defaultHandleClickEvent: copied, the book stays open.
            ClickEvent::CopyToClipboard(value) => {
                use horizon_client::clipboard::Clipboard;
                self.clipboard.set(&value);
            }
            // Screen.defaultHandleGameClickEvent: custom actions retain the book.
            ClickEvent::Custom { id, payload } => {
                if let Some(remote) = &self.remote {
                    remote.session.send_custom_click(&id, payload);
                }
            }
            // SuggestCommand's insertText does nothing on a book; a server's
            // text never opens a file.
            ClickEvent::SuggestCommand(_) | ClickEvent::OpenFile(_) => {}
        }
    }
    /// `WritableBookItem.use` / `WrittenBookItem.use` (`Player.openItemGui`).
    /// A server's player writes in its own client's editor
    /// (`LocalPlayer.openItemGui`), and reads on its own client once told to
    /// (`ServerPlayer.openItemGui`'s ClientboundOpenBookPacket).
    pub(super) fn use_book(&mut self, stack: &ItemStack) -> bool {
        let written = match &*stack.item {
            "minecraft:writable_book" => false,
            "minecraft:written_book" => true,
            _ => return false,
        };
        let mut stack = stack.clone();
        if written
            && stack
                .data()
                .and_then(|d| d.written.as_ref())
                .is_some_and(|w| !w.resolved)
        {
            let source = self.player_source();
            self.resolve_written_book(&mut stack, source);
            let slot = self.held_slot();
            if let Some(held) = self.stack_in_mut(slot) {
                *held = stack.clone();
            }
        }
        if self.lan_acting.is_some() {
            if written {
                let hand = i32::from(self.hand == Hand::Off);
                self.guest_packets
                    .push(C::OpenBook(play::OpenBook { hand }));
            }
        } else if let Some(screen) = self.book_screen(&stack) {
            self.open_book(screen);
        }
        self.swing_arm();
        true
    }
    /// `WrittenBookContent.resolveForItem`: resolve a written book stack's
    /// pages for the given command source, in place.
    fn resolve_written_book(
        &mut self,
        stack: &mut ItemStack,
        source: super::commands::execute::Source,
    ) -> bool {
        let outer = self.command_source.replace(source);
        let resolved = WrittenBook::resolve_for_item(stack, &mut |tag| {
            let value = horizon_client::scoreboard::tag_to_json(tag);
            match self.resolve_component_value(&value) {
                Ok(text) => Ok(WrittenBook::component_tag(&text.component())),
                Err(_) => Err(()),
            }
        });
        self.command_source = outer;
        resolved
    }
    /// `LecternBlockEntity.createCommandSourceStack`: the lectern's centre,
    /// no entity.
    fn lectern_source(&self, pos: [i32; 3]) -> super::commands::execute::Source {
        let mut source = self.player_source();
        source.entity = None;
        source.pos = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ];
        source.rot = [0.0, 0.0];
        source
    }
    /// The screen a book in hand opens: `BookEditScreen` for a book and
    /// quill, `BookViewScreen` for a written book.
    fn book_screen(&self, stack: &ItemStack) -> Option<BookScreen> {
        Some(match &*stack.item {
            "minecraft:writable_book" => {
                let mut pages = stack
                    .data()
                    .map(|d| d.writable_pages.clone())
                    .unwrap_or_default();
                if pages.is_empty() {
                    pages.push(String::new());
                }
                let mut page_edit = book_page_box();
                page_edit.set_value(&pages[0]);
                BookScreen::Edit {
                    slot: self.held_slot(),
                    pages,
                    page: 0,
                    signing: false,
                    title: String::new(),
                    modified: false,
                    opened: std::time::Instant::now(),
                    page_edit,
                }
            }
            "minecraft:written_book" => BookScreen::View {
                pages: view_pages(stack.data()),
                page: 0,
                lectern: None,
            },
            _ => return None,
        })
    }
    /// `MultiPlayerGameMode.useItem`'s own use of a book and quill on a
    /// server's client: its editor opens here at once.
    pub(super) fn remote_use_book(&mut self, stack: &ItemStack) -> bool {
        if &*stack.item != "minecraft:writable_book" {
            return false;
        }
        if let Some(screen) = self.book_screen(stack) {
            self.open_book(screen);
        }
        true
    }
    /// `ClientPacketListener.handleOpenBook`: the written book in that hand.
    pub(super) fn remote_open_book(&mut self, hand: i32) {
        let hand = if hand == 1 { Hand::Off } else { Hand::Main };
        let screen = self.with_hand(hand, |g| {
            let mut stack = g
                .held()
                .filter(|s| &*s.item == "minecraft:written_book")?
                .clone();
            if stack
                .data()
                .and_then(|d| d.written.as_ref())
                .is_some_and(|w| !w.resolved)
            {
                let source = g.player_source();
                g.resolve_written_book(&mut stack, source);
            }
            g.book_screen(&stack)
        });
        if let Some(screen) = screen {
            self.open_book(screen);
        }
    }
    fn open_book(&mut self, screen: BookScreen) {
        self.book = Some(screen);
        self.keys.clear();
        self.right = false;
        self.capture(false);
    }
    pub(super) fn close_book(&mut self) {
        // A server's lectern: LecternScreen's menu closes (closeContainer).
        if matches!(
            self.book,
            Some(BookScreen::View {
                lectern: Some(_),
                ..
            })
        ) && self.remote.is_some()
        {
            self.remote_close_container();
        }
        self.book = None;
        self.capture(self.screen == super::Screen::Playing && !self.screen_over_playing());
    }
    /// `BookEditScreen.saveChanges`: only a modified book is saved; trailing
    /// empty pages dropped, the book in hand updated here and, on a server's
    /// client, sent (ServerboundEditBookPacket, with the trimmed title when
    /// signing).
    fn save_book(&mut self, sign: bool) {
        let Some(BookScreen::Edit {
            slot,
            pages,
            title,
            modified,
            ..
        }) = self.book.take()
        else {
            return;
        };
        if !modified {
            self.capture(true);
            return;
        }
        let pages = without_empty_trailing_pages(pages);
        let title = sign.then(|| title.trim().to_owned());
        if self.remote.is_some() {
            self.send(S::EditBook(play::EditBook {
                slot: slot as i32,
                pages: pages.clone(),
                title: title.clone(),
            }));
        }
        self.write_book(slot, pages, title);
        self.capture(true);
    }
    /// The book and quill at `slot` takes the pages, or with a title becomes
    /// the written book its writer signed.
    fn write_book(&mut self, slot: usize, pages: Vec<String>, title: Option<String>) {
        let author = self
            .lan_acting_name
            .clone()
            .unwrap_or_else(|| super::chat::PLAYER_NAME.to_owned());
        let Some(stack) = self
            .stack_in_mut(slot)
            .as_mut()
            .filter(|s| &*s.item == "minecraft:writable_book")
        else {
            return;
        };
        if let Some(title) = title {
            let mut written = ItemStack::new("minecraft:written_book", 1);
            written.data_mut().written = Some(WrittenBook {
                title,
                author,
                generation: 0,
                pages,
                page_tags: Vec::new(),
                resolved: false,
            });
            *stack = written;
        } else {
            stack.data_mut().writable_pages = if pages.iter().all(String::is_empty) {
                Vec::new()
            } else {
                pages
            };
            stack.tidy();
        }
    }
    /// `ServerGamePacketListenerImpl.handleEditBook`: a guest's book in a
    /// hotbar slot or its off hand (`updateBookContents`, `signBook`).
    pub(super) fn lan_edit_book(&mut self, host: &mut LanHost, conn: u32, p: play::EditBook) {
        if !((0..9).contains(&p.slot) || p.slot == super::shield::OFFHAND_SLOT as i32) {
            return;
        }
        if let Some(title) = &p.title
            && !self.chat_filter_text(
                host,
                conn,
                &[title],
                horizon_client::lan::hub::chat_filter::Place::Book,
            )
        {
            return;
        }
        let menu_slot = if p.slot == super::shield::OFFHAND_SLOT as i32 {
            45
        } else {
            36 + p.slot as usize
        };
        let cancelled = self.as_guest(host, conn, |g| {
            let mut cancel = false;
            let writable = g
                .stack_in(p.slot as usize)
                .is_some_and(|stack| &*stack.item == "minecraft:writable_book");
            if writable
                && let (Some(player), Some(name)) = (g.lan_acting_uuid, g.lan_acting_name.clone())
            {
                g.native_player_edit_book(
                    player,
                    &name,
                    p.pages.len() as i32,
                    p.title.is_some(),
                    &mut cancel,
                );
            }
            if cancel {
                return true;
            }
            g.write_book(p.slot as usize, p.pages, p.title);
            false
        });
        // A cancelled edit leaves the client's own copy of the book: forget
        // what was sent so the next broadcast resends the server's stack.
        if cancelled == Some(true)
            && let Some(g) = host.hub.guests.iter_mut().find(|g| g.conn == conn)
        {
            g.menu_sent[menu_slot] = None;
        }
    }
    pub(super) fn book_key(&mut self, event: &KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }
        if let Some(shortcut) = self.edit_shortcut(event) {
            self.book_shortcut(shortcut);
            return;
        }
        let key = match event.physical_key {
            PhysicalKey::Code(k) => Some(k),
            _ => None,
        };
        self.book_input(key, event.text.as_deref());
    }
    /// A key and the text it typed in the open book (the keyboard, or a
    /// controller's on-screen keyboard).
    pub(super) fn book_input(&mut self, key: Option<KeyCode>, text: Option<&str>) {
        match self.book.as_mut() {
            Some(BookScreen::View { .. }) => match key {
                Some(KeyCode::Escape) => self.close_book(),
                Some(KeyCode::PageUp) => self.turn_page(false),
                Some(KeyCode::PageDown) => self.turn_page(true),
                _ => {}
            },
            // Screen.keyPressed closes on Escape before anything else, in
            // both modes and without saving (BookEditScreen has no onClose).
            Some(BookScreen::Edit { .. }) if key == Some(KeyCode::Escape) => self.close_book(),
            Some(BookScreen::Edit { signing: true, .. }) => match key {
                Some(KeyCode::Enter | KeyCode::NumpadEnter) => {
                    let signs = self.book.as_ref().is_some_and(
                        |b| matches!(b, BookScreen::Edit { title, .. } if enter_signs(title)),
                    );
                    if signs {
                        self.save_book(true);
                    }
                }
                Some(KeyCode::Backspace) => self.book_title_backspace(),
                _ => {
                    if let Some(typed) = text {
                        self.book_title_insert(typed);
                    }
                }
            },
            Some(BookScreen::Edit { .. }) => match key {
                Some(KeyCode::PageUp) => self.turn_page(false),
                Some(KeyCode::PageDown) => self.turn_page(true),
                Some(KeyCode::ArrowUp) => self.book_move_line(-1),
                Some(KeyCode::ArrowDown) => self.book_move_line(1),
                // MultilineTextField.keyPressed: Home and End seek the caret's
                // line; with Ctrl they go to the page's start and end.
                Some(edge @ (KeyCode::Home | KeyCode::End)) if !self.has_control_down() => {
                    self.book_line_edge(edge == KeyCode::End)
                }
                Some(KeyCode::Enter | KeyCode::NumpadEnter) => self.page_insert("\n"),
                Some(key) if self.book_page_key(key) => {}
                _ => {
                    if let Some(typed) = text {
                        self.page_insert(typed);
                    }
                }
            },
            None => {}
        }
    }
    /// Typing for `horizon-ctl type` (`\n` is a line break).
    pub(super) fn book_type(&mut self, text: &str) {
        let text = text.replace("\\n", "\n");
        match self.book.as_mut() {
            Some(BookScreen::Edit { signing: true, .. }) => self.book_title_insert(&text),
            Some(BookScreen::Edit { .. }) => self.page_insert(&text),
            _ => {}
        }
    }
    /// `BookEditScreen.titleKeyPressed`'s backspace.
    fn book_title_backspace(&mut self) {
        if let Some(BookScreen::Edit {
            title, modified, ..
        }) = self.book.as_mut()
        {
            *title = title_backspaced(title);
            *modified = true;
        }
    }
    /// `BookEditScreen.charTyped` while signing: each allowed character is
    /// inserted (and marks the book modified) when the title stays short enough.
    fn book_title_insert(&mut self, text: &str) {
        let Some(BookScreen::Edit {
            title, modified, ..
        }) = self.book.as_mut()
        else {
            return;
        };
        for c in text.chars() {
            if !horizon_client::clipboard::is_allowed_chat_character(c) {
                continue;
            }
            *modified = true;
            if let Some(next) = title_with(title, c) {
                *title = next;
            }
        }
    }
    /// `BookEditScreen.keyPressed` on the page, apart from the line moves.
    fn book_page_key(&mut self, key: KeyCode) -> bool {
        let (ctrl, shift) = (self.has_control_down(), self.has_shift_down());
        let before = match self.book.as_ref() {
            Some(BookScreen::Edit { page_edit, .. }) => Some((
                page_edit.value.clone(),
                page_edit.cursor,
                page_edit.highlight,
            )),
            _ => return false,
        };
        let handled = if let Some(BookScreen::Edit { page_edit, .. }) = self.book.as_mut() {
            page_edit.key(key, ctrl, shift)
        } else {
            false
        };
        if handled {
            self.page_keep(before);
        }
        handled
    }
    /// One character at a time, so a page stops at the last character that fits.
    fn page_insert(&mut self, text: &str) {
        for c in text.chars() {
            self.page_change(|edit| edit.insert_text(&c.to_string()));
        }
    }
    /// Ctrl+A/C/V/X: the page only (`titleKeyPressed` has no shortcuts).
    pub(super) fn book_shortcut(&mut self, shortcut: horizon_client::clipboard::EditShortcut) {
        if matches!(self.book, Some(BookScreen::Edit { signing: true, .. })) {
            return;
        }
        let before = match self.book.as_ref() {
            Some(BookScreen::Edit { page_edit, .. }) => Some((
                page_edit.value.clone(),
                page_edit.cursor,
                page_edit.highlight,
            )),
            _ => None,
        };
        if let Some(BookScreen::Edit { page_edit, .. }) = self.book.as_mut() {
            page_edit.shortcut(shortcut, &mut self.clipboard);
        }
        self.page_keep(before);
    }
    /// Edit the page box, then keep it only within 14 lines and 1024 characters.
    fn page_change(&mut self, f: impl FnOnce(&mut ui::EditBox)) -> bool {
        let before = match self.book.as_ref() {
            Some(BookScreen::Edit { page_edit, .. }) => Some((
                page_edit.value.clone(),
                page_edit.cursor,
                page_edit.highlight,
            )),
            _ => return false,
        };
        let ran = if let Some(BookScreen::Edit { page_edit, .. }) = self.book.as_mut() {
            f(page_edit);
            true
        } else {
            false
        };
        ran && self.page_keep(before)
    }
    /// Write the page, or put the previous text back when it no longer fits.
    fn page_keep(&mut self, before: Option<(String, usize, usize)>) -> bool {
        let next = match self.book.as_ref() {
            Some(BookScreen::Edit { page_edit, .. }) => page_edit.value.clone(),
            _ => return false,
        };
        let ok = next.chars().count() <= PAGE_CHARS && self.book_lines(&next).len() <= LINES;
        let Some(BookScreen::Edit {
            pages,
            page,
            page_edit,
            modified,
            ..
        }) = self.book.as_mut()
        else {
            return false;
        };
        if ok {
            // `setCurrentPageText` marks the book modified when the text is set.
            if pages[*page] != page_edit.value {
                *modified = true;
            }
            pages[*page].clone_from(&page_edit.value);
        } else if let Some((value, cursor, highlight)) = before {
            page_edit.value = value;
            page_edit.cursor = cursor;
            page_edit.highlight = highlight;
        }
        ok
    }
    /// ArrowUp and ArrowDown move a visual line, keeping the column.
    fn book_move_line(&mut self, dir: isize) {
        let shift = self.has_shift_down();
        let (text, cursor) = match self.book.as_ref() {
            Some(BookScreen::Edit {
                pages,
                page,
                page_edit,
                ..
            }) => (pages[*page].clone(), page_edit.cursor),
            _ => return,
        };
        let rows = self.page_rows(&text);
        let (x, line) = self.caret_on(&text, &rows, cursor);
        let next = (line as isize + dir).clamp(0, rows.len() as isize - 1) as usize;
        let (start, end) = rows[next];
        let chars: Vec<char> = text.chars().collect();
        let slice: String = chars[start..end].iter().collect();
        // MultilineTextField.LINE_SEEK_PIXEL_BIAS: vanilla biases this seek, not the drawn caret.
        let pos = start + self.gui.atlas.font.fit(&slice, x + 2.0);
        if let Some(BookScreen::Edit { page_edit, .. }) = self.book.as_mut() {
            page_edit.set_cursor(pos, shift);
        }
    }
    /// Home and End: the start or end of the visual line holding the caret
    /// (`getCursorLineView`'s beginIndex and endIndex).
    fn book_line_edge(&mut self, end: bool) {
        let shift = self.has_shift_down();
        let (text, cursor) = match self.book.as_ref() {
            Some(BookScreen::Edit {
                pages,
                page,
                page_edit,
                ..
            }) => (pages[*page].clone(), page_edit.cursor),
            _ => return,
        };
        let rows = self.page_rows(&text);
        let (_, line) = self.caret_on(&text, &rows, cursor);
        let (start, stop) = rows[line];
        if let Some(BookScreen::Edit { page_edit, .. }) = self.book.as_mut() {
            page_edit.set_cursor(if end { stop } else { start }, shift);
        }
    }
    /// Wrapped rows of a page as character ranges, the same breaks as `font.split`.
    fn page_rows(&self, page: &str) -> Vec<(usize, usize)> {
        let font = &self.gui.atlas.font;
        let chars: Vec<char> = page.chars().collect();
        let mut rows = Vec::new();
        let mut start = 0;
        while start < chars.len() {
            let mut end = chars.len();
            let mut next = chars.len();
            let mut last_space = None;
            for i in start..chars.len() {
                if chars[i] == '\n' {
                    end = i;
                    next = i + 1;
                    break;
                }
                if chars[i] == ' ' {
                    last_space = Some(i);
                }
                let slice: String = chars[start..=i].iter().collect();
                if font.width(&slice) > 114.0 {
                    match last_space {
                        Some(s) if s > start => {
                            end = s;
                            next = s + 1;
                        }
                        _ => {
                            end = i.max(start + 1);
                            next = end;
                        }
                    }
                    break;
                }
            }
            rows.push((start, end));
            start = next;
            if start == chars.len() && chars.last() == Some(&'\n') {
                rows.push((chars.len(), chars.len()));
            }
        }
        if rows.is_empty() {
            rows.push((0, 0));
        }
        rows
    }
    /// GUI x of the caret and the row it sits on.
    fn caret_on(&self, page: &str, rows: &[(usize, usize)], cursor: usize) -> (f32, usize) {
        let chars: Vec<char> = page.chars().collect();
        for (i, &(start, end)) in rows.iter().enumerate() {
            if cursor <= end || i + 1 == rows.len() {
                let take = cursor.saturating_sub(start).min(end.saturating_sub(start));
                let prefix: String = chars.iter().skip(start).take(take).collect();
                return (self.gui.atlas.font.width(&prefix), i);
            }
        }
        (0.0, 0)
    }
    fn page_index_at(&self, page: &str, local_x: f32, local_y: f32) -> usize {
        let rows = self.page_rows(page);
        let line = (local_y / 9.0).floor().max(0.0) as usize;
        let line = line.min(rows.len().saturating_sub(1));
        let (start, end) = rows[line];
        let chars: Vec<char> = page.chars().collect();
        let slice: String = chars[start..end].iter().collect();
        start + self.gui.atlas.font.fit(&slice, local_x.max(0.0))
    }
    /// A click on the open page (`MultiLineEditBox.onClick`): a double click
    /// selects the word before the cursor and leaves the cursor where it is.
    fn book_page_click(&mut self, origin_x: f32, origin_y: f32, mx: f32, my: f32, double: bool) {
        if double {
            if let Some(BookScreen::Edit { page_edit, .. }) = self.book.as_mut() {
                page_edit.select_word_at_cursor();
            }
            return;
        }
        let shift = self.has_shift_down();
        let text = match self.book.as_ref() {
            Some(BookScreen::Edit { pages, page, .. }) => pages[*page].clone(),
            _ => return,
        };
        let pos = self.page_index_at(&text, mx - origin_x, my - origin_y);
        if let Some(BookScreen::Edit { page_edit, .. }) = self.book.as_mut() {
            page_edit.set_cursor(pos, shift);
        }
    }
    /// The page buttons (`pageForward` adds a page while editing).
    fn turn_page(&mut self, forward: bool) {
        let mut lectern_page = None;
        match self.book.as_mut() {
            Some(BookScreen::Edit {
                pages,
                page,
                page_edit,
                modified,
                ..
            }) => {
                let before = *page;
                if forward {
                    if *page + 1 >= pages.len() && pages.len() < MAX_PAGES {
                        pages.push(String::new());
                        *modified = true;
                    }
                    if *page + 1 < pages.len() {
                        *page += 1;
                    }
                } else if *page > 0 {
                    *page -= 1;
                }
                if *page != before {
                    let text = pages[*page].clone();
                    page_edit.set_value(&text);
                }
            }
            Some(BookScreen::View {
                lectern: Some(key), ..
            }) => lectern_page = Some(*key),
            Some(BookScreen::View { pages, page, .. }) => {
                if forward && *page + 1 < pages.len() {
                    *page += 1;
                } else if !forward && *page > 0 {
                    *page -= 1;
                }
            }
            None => return,
        }
        // LecternScreen's page buttons click the menu's (1 back, 2 forward);
        // the page turns with the server's data slot and level event 1043.
        if let Some(key) = lectern_page {
            self.lectern_button(key, if forward { 2 } else { 1 });
            return;
        }
        self.audio
            .play("minecraft:item.book.page_turn", None, 1.0, 1.0);
    }
    fn set_lectern_powered(&mut self, key: (i32, i32, i32), powered: bool) {
        self.set_lectern_property(key, "powered", powered);
        let p = BlockPos::new(key.0, key.1, key.2);
        let state = self.world.block(key.0, key.1, key.2);
        self.with_level(|b, level, ticks| {
            b.lectern_update_below(level, ticks, p, state);
        });
    }
    /// `LecternBlock.resetBookState`: `POWERED=false` and `HAS_BOOK` in one
    /// `setBlockAndUpdate`, the `block_change` post, then `updateBelow` on
    /// the block below with its orientation. A book placed on a lectern a
    /// command left powered (`LecternBlock.placeBook` calls this too) loses
    /// the signal, as a book taken off does.
    fn reset_lectern_book_state(&mut self, key: (i32, i32, i32), has_book: bool, who: Option<Who>) {
        let state = self.world.block(key.0, key.1, key.2);
        let registry = self.pack.assets.registry;
        if let Some(mut s) = registry.state(state).cloned()
            && s.properties.contains_key("has_book")
        {
            s.properties.insert("powered".into(), "false".into());
            s.properties.insert("has_book".into(), has_book.to_string());
            if let Some(new) = registry.id(&s) {
                let p = BlockPos::new(key.0, key.1, key.2);
                self.with_level(|b, level, ticks| {
                    b.set_block(level, ticks, p, new, level_flags::UPDATE_ALL)
                });
            }
        }
        let after = self.world.block(key.0, key.1, key.2);
        self.post_block_game_event(
            "minecraft:block_change",
            [key.0, key.1, key.2],
            who,
            Some(after),
        );
        let p = BlockPos::new(key.0, key.1, key.2);
        self.with_level(|b, level, ticks| {
            b.lectern_update_below(level, ticks, p, state);
        });
    }
    fn set_lectern_property(&mut self, key: (i32, i32, i32), name: &str, value: bool) {
        let state = self.world.block(key.0, key.1, key.2);
        let registry = self.pack.assets.registry;
        let Some(mut s) = registry.state(state).cloned() else {
            return;
        };
        if !s.properties.contains_key(name) {
            return;
        }
        s.properties.insert(name.into(), value.to_string());
        if let Some(new) = registry.id(&s) {
            let p = BlockPos::new(key.0, key.1, key.2);
            self.with_level(|b, level, ticks| {
                b.set_block(level, ticks, p, new, level_flags::UPDATE_ALL)
            });
        }
    }
    /// The 2-tick pulses of turned lecterns.
    pub(super) fn tick_lecterns(&mut self) {
        self.follow_lectern();
        let mut done = Vec::new();
        for (key, left) in &mut self.lectern_pulses {
            *left -= 1;
            if *left <= 0 {
                done.push(*key);
            }
        }
        self.lectern_pulses.retain(|(_, left)| *left > 0);
        for key in done {
            self.set_lectern_powered(key, false);
        }
    }
    /// `LecternBlock.useItemOn`: a book goes onto an empty lectern.
    pub(super) fn use_lectern(&mut self, pos: [i32; 3], held: Option<&ItemStack>) -> bool {
        let key = (pos[0], pos[1], pos[2]);
        if &*self
            .res
            .facts()
            .get(self.world.block(pos[0], pos[1], pos[2]))
            .name
            != "minecraft:lectern"
        {
            return false;
        }
        let has_book = matches!(self.world.block_entities.get(&key), Some(BlockEntity::Lectern(l)) if l.book.is_some());
        let Some(book) = held.filter(|h| {
            matches!(
                &*h.item,
                "minecraft:writable_book" | "minecraft:written_book"
            )
        }) else {
            return false;
        };
        if has_book {
            return false;
        }
        let mut one = book.clone();
        one.count = 1;
        let source = self.lectern_source(pos);
        self.resolve_written_book(&mut one, source);
        self.world.block_entities.insert(
            key,
            BlockEntity::Lectern(Lectern {
                book: Some(one),
                page: 0,
            }),
        );
        self.reset_lectern_book_state(key, true, self.remote.is_none().then_some(Who::Player));
        if !self.creative {
            self.consume_held();
        }
        let at = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ];
        self.audio
            .play("minecraft:item.book.put", Some(at), 1.0, 1.0);
        self.container_changed(key);
        if let (Some(player), Some(name)) = (self.lan_acting_uuid, self.lan_acting_name.clone()) {
            self.native_player_insert_lectern_book(player, &name, pos, &book.item);
        }
        true
    }
    /// `LecternBlock.openScreen`: reading the lectern's book.
    pub(super) fn open_lectern(&mut self, pos: [i32; 3]) -> bool {
        let key = (pos[0], pos[1], pos[2]);
        let Some(BlockEntity::Lectern(l)) = self.world.block_entities.get(&key) else {
            return false;
        };
        let Some(mut book) = l.book.clone() else {
            return false;
        };
        let before = book.clone();
        if book
            .data()
            .and_then(|d| d.written.as_ref())
            .is_some_and(|w| !w.resolved)
        {
            let source = self.lectern_source(pos);
            self.resolve_written_book(&mut book, source);
            if book != before
                && let Some(BlockEntity::Lectern(l)) = self.world.block_entities.get_mut(&key)
            {
                l.book = Some(book.clone());
            }
        }
        let page = match self.world.block_entities.get(&key) {
            Some(BlockEntity::Lectern(l)) => l.page,
            _ => 0,
        };
        let pages = view_pages(book.data());
        let page = (page.max(0) as usize).min(pages.len().saturating_sub(1));
        self.award_custom_stat("interact_with_lectern", 1);
        self.open_book(BookScreen::View {
            pages,
            page,
            lectern: Some(key),
        });
        true
    }
    /// A `LecternMenu` button of the open lectern screen: on a server it is
    /// sent (`handleInventoryButtonClick`); here the lectern's menu takes it
    /// with the player's inventory, and the screen follows the block entity.
    fn lectern_button(&mut self, key: (i32, i32, i32), id: i32) {
        if self.remote.is_some() {
            if let Some((container, _)) = self.remote.as_ref().and_then(|r| r.menu.as_ref()) {
                self.send(
                    horizon_protocol::packets::play::Serverbound::ContainerButtonClick(
                        horizon_protocol::packets::play::ContainerButtonClick {
                            container: *container,
                            button: id,
                        },
                    ),
                );
            }
            return;
        }
        let Some(mut menu) = self.lectern_menu(key) else {
            return;
        };
        for i in 0..36 {
            menu.set_player_item(i, self.inventory[i].clone());
        }
        menu.set_player_item(40, self.offhand.clone());
        menu.creative = self.creative;
        menu.selected = self.selected;
        menu.may_build = self.may_build();
        if !menu.button(&self.menu_env(), id) {
            return;
        }
        for i in 0..36 {
            self.inventory[i] = menu.player_item(i).cloned();
        }
        self.offhand = menu.player_item(40).cloned();
        for stack in std::mem::take(&mut menu.dropped) {
            self.player_drop(stack);
        }
        self.lectern_menu_done(key, &menu);
        self.follow_lectern();
    }
    /// LecternScreen's Take Book: the menu's button 3. The book leaves the
    /// lectern, so the screen closes (the server closes the menu once the
    /// book is gone; a server's client closes at once rather than wait).
    fn take_lectern_book(&mut self, key: (i32, i32, i32)) {
        let before = match self.world.block_entities.get(&key) {
            Some(BlockEntity::Lectern(l)) => l.book.clone(),
            _ => None,
        };
        self.lectern_button(key, 3);
        if let (Some(book), Some(player), Some(name)) = (
            before.filter(|_| {
                matches!(self.world.block_entities.get(&key),
                Some(BlockEntity::Lectern(l)) if l.book.is_none())
            }),
            self.lan_acting_uuid,
            self.lan_acting_name.clone(),
        ) {
            self.native_player_take_lectern_book(player, &name, [key.0, key.1, key.2], &book.item);
        }
        if self.may_build()
            && matches!(
                self.book,
                Some(BookScreen::View {
                    lectern: Some(_),
                    ..
                })
            )
        {
            self.close_book();
        }
    }
    /// The `book` control command: a button of the open book or lectern
    /// screen (the page arrows, Take Book, Done), then its page.
    pub(super) fn book_control(
        &mut self,
        action: Option<&str>,
    ) -> horizon_client::Result<serde_json::Value> {
        let lectern = match &self.book {
            Some(BookScreen::View { lectern, .. }) => *lectern,
            Some(BookScreen::Edit { .. }) => None,
            None => return Err("no book is open".into()),
        };
        match action {
            None => {}
            Some("next") => self.turn_page(true),
            Some("back") => self.turn_page(false),
            Some("take") => match lectern {
                Some(key) => self.take_lectern_book(key),
                None => return Err("not a lectern".into()),
            },
            // The book and quill's buttons: Sign, then Sign and Close; Done
            // (which saves), then Cancel.
            Some("sign") => match self.book.as_mut() {
                Some(BookScreen::Edit {
                    signing: true,
                    title,
                    ..
                }) if !title.trim().is_empty() => self.save_book(true),
                Some(BookScreen::Edit { signing, .. }) => *signing = true,
                _ => return Err("not a book and quill".into()),
            },
            Some("done") => match self.book.as_mut() {
                Some(BookScreen::Edit { signing: true, .. }) => {
                    if let Some(BookScreen::Edit { signing, .. }) = self.book.as_mut() {
                        *signing = false;
                    }
                }
                Some(BookScreen::Edit { .. }) => self.save_book(false),
                _ => self.close_book(),
            },
            Some(other) => return Err(format!("unknown book button {other}").into()),
        }
        Ok(match &self.book {
            Some(BookScreen::View {
                pages,
                page,
                lectern,
            }) => serde_json::json!({
                "page": page, "pages": pages.len(), "lectern": lectern.map(|k| [k.0, k.1, k.2]),
            }),
            Some(BookScreen::Edit { pages, page, .. }) => {
                serde_json::json!({ "page": page, "pages": pages.len(), "lectern": null })
            }
            None => serde_json::json!({ "closed": true }),
        })
    }
    /// A server's `minecraft:lectern` menu: LecternScreen, its book and
    /// page to come (`remote_lectern_book`, `remote_lectern_page`).
    pub(super) fn remote_open_lectern(&mut self, key: (i32, i32, i32)) {
        self.open_book(BookScreen::View {
            pages: Vec::new(),
            page: 0,
            lectern: Some(key),
        });
    }
    /// `LecternScreen.bookChanged`: the menu's book slot.
    pub(super) fn remote_lectern_book(&mut self, book: Option<ItemStack>) {
        if let Some(BookScreen::View {
            lectern: Some(_),
            pages,
            page,
        }) = self.book.as_mut()
        {
            *pages = view_pages(book.as_ref().and_then(ItemStack::data));
            *page = (*page).min(pages.len().saturating_sub(1));
        }
    }
    /// `LecternScreen.pageChanged`: the menu's page data slot.
    pub(super) fn remote_lectern_page(&mut self, value: i32) {
        if let Some(BookScreen::View {
            lectern: Some(_),
            pages,
            page,
        }) = self.book.as_mut()
        {
            *page = (value.max(0) as usize).min(pages.len().saturating_sub(1));
        }
    }
    /// The server closed its lectern menu; false when none is open.
    pub(super) fn remote_lectern_closed(&mut self) -> bool {
        if !matches!(
            self.book,
            Some(BookScreen::View {
                lectern: Some(_),
                ..
            })
        ) {
            return false;
        }
        if let Some(r) = self.remote.as_mut() {
            r.menu = None;
            r.menu_title = None;
        }
        self.book = None;
        self.capture(true);
        true
    }
    /// `LecternMenu` over the lectern at `key` (the menu engine, for the
    /// local player and LAN guests alike): its book and page.
    pub(super) fn lectern_menu(&self, key: (i32, i32, i32)) -> Option<Menu> {
        let Some(BlockEntity::Lectern(l)) = self.world.block_entities.get(&key) else {
            return None;
        };
        let mut menu = Menu::new(Kind::Lectern);
        menu.set_slot(&self.menu_env(), 0, l.book.clone());
        menu.data[0] = l.page;
        Some(menu)
    }
    /// The lectern menu's book and page back in the block entity: a new page
    /// is `LecternBlock.signalPageChange` (the 2-tick pulse, level event
    /// 1043), a book gone `onBookItemRemove` (`resetBookState`).
    pub(super) fn lectern_menu_done(&mut self, key: (i32, i32, i32), menu: &Menu) {
        let Some(BlockEntity::Lectern(l)) = self.world.block_entities.get_mut(&key) else {
            return;
        };
        let (had, before) = (l.book.is_some(), l.page);
        l.book = menu.slot(0).cloned();
        l.page = menu.data[0];
        if had && l.book.is_none() {
            self.reset_lectern_book_state(key, false, None);
            self.container_changed(key);
        } else if menu.data[0] != before {
            self.set_lectern_powered(key, true);
            self.lectern_pulses.push((key, 2));
            self.level_event_at(1043, [key.0, key.1, key.2], 0);
            self.container_changed(key);
            if let (Some(player), Some(name)) = (self.lan_acting_uuid, self.lan_acting_name.clone())
            {
                self.native_player_lectern_page_change(
                    player,
                    &name,
                    [key.0, key.1, key.2],
                    menu.data[0],
                );
            }
        }
    }
    /// The open lectern screen follows its block entity (`LecternScreen`'s
    /// menu listener): the page, and closing once the book is gone.
    pub(super) fn follow_lectern(&mut self) {
        let Some(BookScreen::View {
            lectern: Some(key),
            page,
            pages,
        }) = self.book.as_mut()
        else {
            return;
        };
        if self.remote.is_some() {
            return;
        }
        match self.world.block_entities.get(key) {
            Some(BlockEntity::Lectern(l)) if l.book.is_some() => {
                *page = (l.page.max(0) as usize).min(pages.len().saturating_sub(1));
            }
            _ => self.close_book(),
        }
    }
    pub(super) fn book_click(&mut self, size: [u32; 2]) {
        let b = HudBatch::new(size);
        let (w, left) = (b.width, ((b.width - 192.0) / 2.0).floor());
        let (mx, my) = self.cursor;
        // MouseHandler: a click within 250 ms of the last one on this screen is a double click.
        let now = std::time::Instant::now();
        let double = self
            .book_last_click
            .is_some_and(|at| now.duration_since(at).as_millis() < 250);
        self.book_last_click = Some(now);
        let inside =
            |x: f32, y: f32, bw: f32, bh: f32| mx >= x && my >= y && mx < x + bw && my < y + bh;
        let click = |game: &mut Self| {
            game.audio
                .play("minecraft:ui.button.click", None, 0.25, 1.0)
        };
        match &self.book {
            Some(BookScreen::Edit {
                signing: true,
                title,
                ..
            }) => {
                if inside(w / 2.0 - 100.0, 196.0, 98.0, 20.0) && finalize_active(title) {
                    click(self);
                    self.save_book(true);
                } else if inside(w / 2.0 + 2.0, 196.0, 98.0, 20.0) {
                    click(self);
                    if let Some(BookScreen::Edit { signing, .. }) = self.book.as_mut() {
                        *signing = false;
                    }
                }
            }
            Some(BookScreen::Edit { page, .. }) => {
                let page = *page;
                if inside(left + 116.0, 159.0, 23.0, 13.0) {
                    self.turn_page(true);
                } else if page > 0 && inside(left + 43.0, 159.0, 23.0, 13.0) {
                    self.turn_page(false);
                } else if inside(w / 2.0 - 100.0, 196.0, 98.0, 20.0) {
                    click(self);
                    if let Some(BookScreen::Edit { signing, .. }) = self.book.as_mut() {
                        *signing = true;
                    }
                } else if inside(w / 2.0 + 2.0, 196.0, 98.0, 20.0) {
                    click(self);
                    self.save_book(false);
                } else if inside(left + 36.0, 32.0, 114.0, 14.0 * 9.0) {
                    self.book_page_click(left + 36.0, 32.0, mx, my, double);
                }
            }
            Some(BookScreen::View {
                pages,
                page,
                lectern,
            }) => {
                let (page, count, lectern) = (*page, pages.len(), *lectern);
                // The text's click event first, then the buttons.
                if let Some(link) = pages.get(page).and_then(|t| self.book_link_at(t, left)) {
                    self.book_follow_link(link, count, lectern);
                } else if page + 1 < count && inside(left + 116.0, 159.0, 23.0, 13.0) {
                    self.turn_page(true);
                } else if page > 0 && inside(left + 43.0, 159.0, 23.0, 13.0) {
                    self.turn_page(false);
                } else if let Some(key) = lectern.filter(|_| self.may_build()) {
                    if inside(w / 2.0 - 100.0, 196.0, 98.0, 20.0) {
                        click(self);
                        self.close_book();
                    } else if inside(w / 2.0 + 2.0, 196.0, 98.0, 20.0) {
                        click(self);
                        self.take_lectern_book(key);
                    }
                } else if inside((w - 200.0) / 2.0, 196.0, 200.0, 20.0) {
                    click(self);
                    self.close_book();
                }
            }
            None => {}
        }
    }
    pub(super) fn draw_book(&self, batch: &mut HudBatch) {
        let Some(book) = &self.book else { return };
        let atlas = &self.gui.atlas;
        let (w, h) = (batch.width, batch.height);
        let (mx, my) = self.cursor;
        let hover =
            |x: f32, y: f32, bw: f32, bh: f32| mx >= x && my >= y && mx < x + bw && my < y + bh;
        batch.fill(atlas, 0.0, 0.0, w, h, rgba(16, 16, 16, 160));
        let left = ((w - 192.0) / 2.0).floor();
        let top = 2.0;
        if let Some(mut r) = atlas.sprites.get("gui/book").copied() {
            let (du, dv) = ((r.u1 - r.u0) / r.w as f32, (r.v1 - r.v0) / r.h as f32);
            r.u1 = r.u0 + 192.0 * du;
            r.v1 = r.v0 + 192.0 * dv;
            batch.rect_uv(left, top, 192.0, 192.0, r, u32::MAX);
        }
        let tr = |key: &str, fallback: &str| self.translate(key, fallback);
        let page_buttons = |batch: &mut HudBatch, back: bool, forward: bool| {
            for (show, x, name) in [
                (forward, 116.0, "page_forward"),
                (back, 43.0, "page_backward"),
            ] {
                if show {
                    let sprite = if hover(left + x, top + 157.0, 23.0, 13.0) {
                        format!("gui/sprites/widget/{name}_highlighted")
                    } else {
                        format!("gui/sprites/widget/{name}")
                    };
                    batch.sprite(atlas, &sprite, left + x, top + 157.0);
                }
            }
        };
        let indicator = |batch: &mut HudBatch, page: usize, count: usize| {
            // BookViewScreen.getPageNumberMessage: 26.3's en_us template is
            // positional ("Page %1$s of %2$s").
            let text = horizon_protocol::text::format_java(
                &tr("book.pageIndicator", "Page %1$s of %2$s"),
                &[(page + 1).to_string(), count.max(1).to_string()],
            );
            let tw = HudBatch::text_width(atlas, &text);
            batch.text(atlas, &text, left + 148.0 - tw, top + 16.0, BLACK, false);
        };
        // PageButton (`CommonComponents.EMPTY` message): a button with no
        // name, there while it can turn; both screens add the forward one
        // first, after their menu buttons.
        let page_narratables = |back: bool, forward: bool| {
            for (show, x) in [(forward, 116.0), (back, 43.0)] {
                if show {
                    widgets::narratable(|| {
                        let rect = [left + x, top + 157.0, 23.0, 13.0];
                        Narratable::button("", rect, true)
                            .hovered(hover(rect[0], rect[1], rect[2], rect[3]))
                            .order(1)
                    });
                }
            }
        };
        let button = |batch: &mut HudBatch, x: f32, bw: f32, label: &str, active: bool| {
            ui::button(
                batch,
                atlas,
                x,
                196.0,
                bw,
                20.0,
                &Text::literal(label),
                active,
                hover(x, 196.0, bw, 20.0),
            );
        };
        let action_button = |batch: &mut HudBatch, action, x: f32, bw: f32, label: &str| {
            ui::action_button(
                batch,
                atlas,
                action,
                x,
                196.0,
                bw,
                20.0,
                &Text::literal(label),
                true,
                hover(x, 196.0, bw, 20.0),
            );
        };
        match book {
            BookScreen::Edit {
                signing: true,
                title,
                opened,
                ..
            } => {
                // BookEditScreen while isSigning: the same screen, no title.
                widgets::begin_screen(screen_info::book_edit);
                // The Enter Book Title label, the title with its blinking
                // "_" (black, else gray, every 6 ticks), "by <name>" in dark
                // gray and the finalize warning, wrapped to 114 pixels.
                let edit = tr("book.editTitle", "Enter Book Title:");
                let tw = HudBatch::text_width(atlas, &edit);
                batch.text(atlas, &edit, centred_x(left, tw), 34.0, BLACK, false);
                let on = (opened.elapsed().as_millis() / 300).is_multiple_of(2);
                let tw = HudBatch::text_width(atlas, &format!("{title}_"));
                let tx = centred_x(left, tw);
                batch.text(atlas, title, tx, 50.0, BLACK, false);
                batch.text(
                    atlas,
                    "_",
                    tx + HudBatch::text_width(atlas, title),
                    50.0,
                    if on { BLACK } else { rgba(170, 170, 170, 255) },
                    false,
                );
                // `owner.getName()`, the account's name on a server.
                let owner = self
                    .remote
                    .as_ref()
                    .map_or(super::chat::PLAYER_NAME, |r| r.profile_name.as_str());
                let by = tr("book.byAuthor", "by %1$s").replace("%1$s", owner);
                let tw = HudBatch::text_width(atlas, &by);
                batch.text(
                    atlas,
                    &by,
                    centred_x(left, tw),
                    60.0,
                    rgba(85, 85, 85, 255),
                    false,
                );
                let warning = tr(
                    "book.finalizeWarning",
                    "Note! When you sign the book, it will no longer be editable.",
                );
                for (i, line) in atlas
                    .font
                    .split(&Text::literal(&warning), 114.0)
                    .iter()
                    .enumerate()
                {
                    batch.text_styled(
                        atlas,
                        line,
                        left + 36.0,
                        82.0 + i as f32 * 9.0,
                        BLACK,
                        false,
                    );
                }
                button(
                    batch,
                    w / 2.0 - 100.0,
                    98.0,
                    &tr("book.finalizeButton", "Sign and Close"),
                    finalize_active(title),
                );
                action_button(
                    batch,
                    widgets::Action::Cancel,
                    w / 2.0 + 2.0,
                    98.0,
                    &tr("gui.cancel", "Cancel"),
                );
            }
            BookScreen::Edit {
                pages,
                page,
                page_edit,
                ..
            } => {
                widgets::begin_screen(screen_info::book_edit);
                page_narratables(*page > 0, true);
                indicator(batch, *page, pages.len());
                let text = &pages[*page];
                let lines = self.book_lines(text);
                for (i, line) in lines.iter().take(LINES).enumerate() {
                    batch.text_styled(
                        atlas,
                        line,
                        left + 36.0,
                        top + 30.0 + i as f32 * 9.0,
                        BLACK,
                        false,
                    );
                }
                let rows = self.page_rows(text);
                let (sel_a, sel_b) = (
                    page_edit.cursor.min(page_edit.highlight),
                    page_edit.cursor.max(page_edit.highlight),
                );
                if sel_a != sel_b {
                    let chars: Vec<char> = text.chars().collect();
                    for (i, &(start, end)) in rows.iter().enumerate().take(LINES) {
                        let from = sel_a.max(start);
                        let to = sel_b.min(end);
                        if from >= to {
                            continue;
                        }
                        let pre: String = chars[start..from].iter().collect();
                        let sel: String = chars[from..to].iter().collect();
                        batch.text_highlight(
                            atlas,
                            (
                                left + 36.0 + atlas.font.width(&pre),
                                top + 29.0 + i as f32 * 9.0,
                                atlas.font.width(&sel),
                                9.0,
                            ),
                            true,
                        );
                    }
                }
                if page_edit.cursor_visible() {
                    let (x, row) = self.caret_on(text, &rows, page_edit.cursor);
                    batch.fill(
                        atlas,
                        left + 36.0 + x,
                        top + 29.0 + row as f32 * 9.0,
                        1.0,
                        9.0,
                        BLACK,
                    );
                }
                page_buttons(batch, *page > 0, true);
                button(
                    batch,
                    w / 2.0 - 100.0,
                    98.0,
                    &tr("book.signButton", "Sign"),
                    true,
                );
                action_button(
                    batch,
                    widgets::Action::Done,
                    w / 2.0 + 2.0,
                    98.0,
                    &tr("gui.done", "Done"),
                );
            }
            BookScreen::View {
                pages,
                page,
                lectern,
            } => {
                widgets::begin_screen(screen_info::book_view);
                // createMenuControls comes before createPageControlButtons
                // (forward, then back).
                page_narratables(*page > 0, *page + 1 < pages.len());
                indicator(batch, *page, pages.len());
                if let Some(text) = pages.get(*page) {
                    for (i, line) in self.page_lines(text).iter().take(LINES).enumerate() {
                        batch.text_styled(
                            atlas,
                            line,
                            left + 36.0,
                            top + 30.0 + i as f32 * 9.0,
                            BLACK,
                            false,
                        );
                    }
                }
                page_buttons(batch, *page > 0, *page + 1 < pages.len());
                // LecternScreen.createMenuControls: Done and Take Book only with
                // build permission, else BookViewScreen's wide Done.
                if lectern.is_some() && self.may_build() {
                    action_button(
                        batch,
                        widgets::Action::Done,
                        w / 2.0 - 100.0,
                        98.0,
                        &tr("gui.done", "Done"),
                    );
                    button(
                        batch,
                        w / 2.0 + 2.0,
                        98.0,
                        &tr("lectern.take_book", "Take Book"),
                        true,
                    );
                } else {
                    action_button(
                        batch,
                        widgets::Action::Done,
                        (w - 200.0) / 2.0,
                        200.0,
                        &tr("gui.done", "Done"),
                    );
                }
                // HoveredTextEffects.TOOLTIP_AND_CURSOR: the hovered words'
                // show_text hover event, as the chat shows it.
                if let Some(hover) = pages
                    .get(*page)
                    .and_then(|t| self.book_style_at(t, left))
                    .and_then(|s| s.hover)
                {
                    let lines = self.wrapped_rows(&hover, (w as i32 / 2).max(200));
                    self.draw_tooltip_lines(batch, &lines, mx, my);
                }
            }
        }
    }
}
/// `LecternBlockEntity.getRedstoneSignal`.
pub(super) fn lectern_signal(world: &horizon_client::world::World, pos: BlockPos) -> Option<i32> {
    match world.block_entities.get(&(pos.x, pos.y, pos.z)) {
        Some(BlockEntity::Lectern(l)) => Some(l.book.as_ref().map_or(0, |b| {
            let data = b.data();
            let count = data
                .and_then(|d| d.written.as_ref().map(|w| w.pages.len()))
                .or_else(|| data.map(|d| d.writable_pages.len()))
                .unwrap_or(0)
                .max(1);
            let f = if count > 1 {
                l.page as f32 / (count - 1) as f32
            } else {
                1.0
            };
            (f * 14.0).floor() as i32 + 1
        })),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title_takes_fifteen_units() {
        let mut title = String::new();
        for _ in 0..20 {
            if let Some(next) = title_with(&title, 'a') {
                title = next;
            }
        }
        assert_eq!(title.len(), 15);
        // A pair of UTF-16 units that does not fit is refused whole.
        assert_eq!(title_with("aaaaaaaaaaaaaa", '\u{1F600}'), None);
    }

    #[test]
    fn backspace_removes_the_last_character() {
        assert_eq!(title_backspaced("ab"), "a");
        assert_eq!(title_backspaced(""), "");
    }

    #[test]
    fn finalize_needs_a_non_blank_title_but_enter_only_a_non_empty_one() {
        assert!(!finalize_active("   "));
        assert!(finalize_active(" a "));
        assert!(enter_signs("   "));
        assert!(!enter_signs(""));
    }

    #[test]
    fn every_empty_trailing_page_is_erased() {
        let pages = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        assert_eq!(without_empty_trailing_pages(pages(&["a", "", ""])), ["a"]);
        assert!(without_empty_trailing_pages(pages(&["", ""])).is_empty());
        assert_eq!(without_empty_trailing_pages(pages(&["", "b"])), ["", "b"]);
    }

    #[test]
    fn signing_lines_centre_with_integer_division() {
        assert_eq!(centred_x(100.0, 45.0), 100.0 + 36.0 + 34.0);
        assert_eq!(centred_x(100.0, 114.0), 136.0);
    }

    /// `LecternBlock.placeBook` -> `resetBookState(true)`: a book onto a lectern
    /// a command left `powered=true, has_book=false` clears `POWERED` in the
    /// same state write as `HAS_BOOK`, and the block below is updated from the
    /// lectern, so the powered copper bulb under it drops its power at once.
    #[test]
    fn placing_a_book_clears_powered_and_the_bulb_below() {
        if std::env::var_os("HORIZON_TEST_RESOURCES").is_none() {
            return;
        }
        let mut game = crate::game::native_machines::tests::server_game();
        let pos = [8, 64, 8];
        let below = [8, 63, 8];
        let registry = game.pack.assets.registry;
        let default = registry.default_state("minecraft:lectern").unwrap();
        let mut state = registry.state(default).unwrap().clone();
        state.properties.insert("powered".into(), "true".into());
        state.properties.insert("has_book".into(), "false".into());
        let powered = registry.id(&state).unwrap();
        game.world.set(pos[0], pos[1], pos[2], powered).unwrap();
        game.world.block_entities.insert(
            (pos[0], pos[1], pos[2]),
            BlockEntity::Lectern(Lectern {
                book: None,
                page: 0,
            }),
        );
        let bulb_default = registry.default_state("minecraft:copper_bulb").unwrap();
        let mut bulb = registry.state(bulb_default).unwrap().clone();
        bulb.properties.insert("powered".into(), "true".into());
        bulb.properties.insert("lit".into(), "true".into());
        let powered_bulb = registry.id(&bulb).unwrap();
        game.world
            .set(below[0], below[1], below[2], powered_bulb)
            .unwrap();

        let book = ItemStack::new("minecraft:written_book", 1);
        assert!(game.use_lectern(pos, Some(&book)), "the book goes on");

        let state = game.world.block(pos[0], pos[1], pos[2]);
        let props = &registry.state(state).unwrap().properties;
        assert_eq!(props.get("powered").map(String::as_str), Some("false"));
        assert_eq!(props.get("has_book").map(String::as_str), Some("true"));

        let bulb_state = game.world.block(below[0], below[1], below[2]);
        let bulb_props = &registry.state(bulb_state).unwrap().properties;
        assert_eq!(
            bulb_props.get("powered").map(String::as_str),
            Some("false"),
            "the bulb below heard the lectern stop signalling"
        );
    }
}
