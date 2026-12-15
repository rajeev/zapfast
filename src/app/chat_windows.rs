//! Chats opened in windows of their own, beside the main one, so that a
//! conversation can be moved to another desktop or screen while the main
//! window stays where it is.
//!
//! The views and `App::apply` read the open chat and its composer, reply,
//! selection, search and the rest from `App` and the active `Account`. Each
//! window keeps its own copy of that state in a [`ChatView`]; while the window
//! is drawn, and while its actions are applied, its copy is swapped in for the
//! main window's, as `App::apply_actions` swaps in another account for that
//! account's deferred actions. A chat may be open in the main window and in
//! its own at once; each has its own composer, and the one left last leaves
//! the chat's draft.
//!
//! The locked chats can have a window of their own too: the locked folder's
//! list beside its conversation. That window keeps its own copy of the chat
//! list's state as well (a [`ListView`]). Its title never names a chat, since
//! the system shows window titles outside ZapFast, and it closes once the
//! lock's authentication ends: the code changed, the app locked, or the main
//! window went away.

use super::*;

/// The fields the conversation view reads for "the open chat", each with the
/// value a window starts with. `$app` names the main window's `App` for the
/// starting values that copy it.
macro_rules! chat_view {
    ($app:ident; $($field:ident: $ty:ty = $init:expr,)*) => {
        /// One window's copy of the open chat's view state.
        pub(crate) struct ChatView {
            $($field: $ty,)*
            open_chat: Option<ChatId>,
            open_draft_priority: bool,
            reply_when_loaded: Option<(ChatId, String)>,
        }

        impl ChatView {
            /// The state of a window with no chat open yet.
            fn fresh($app: &App) -> Self {
                Self {
                    $($field: $init,)*
                    open_chat: None,
                    open_draft_priority: false,
                    reply_when_loaded: None,
                }
            }

            /// Trades this window's state for the one in `app`.
            fn swap(&mut self, $app: &mut App) {
                $(std::mem::swap(&mut self.$field, &mut $app.$field);)*
                let account = $app.account_mut();
                std::mem::swap(&mut self.open_chat, &mut account.open_chat);
                std::mem::swap(
                    &mut self.open_draft_priority,
                    &mut account.open_draft_priority,
                );
                std::mem::swap(&mut self.reply_when_loaded, &mut account.reply_when_loaded);
            }
        }
    };
}

chat_view! { app;
    page: Page = Page::Chats,
    composer: String = String::new(),
    composer_mentions: Vec<ComposerMention> = Vec::new(),
    composer_preview: Option<ComposerPreview> = None,
    preview_typed_at: Option<f64> = None,
    preview_seen: Option<(AccountId, Option<ChatId>, String)> = None,
    preview_staged: bool = false,
    emoji_start: Option<usize> = None,
    emoji_selected: usize = 0,
    mention_start: Option<usize> = None,
    mention_selected: usize = 0,
    reply_to: Option<crate::model::ReplyTarget> = None,
    editing: Option<String> = None,
    composing: bool = false,
    last_keystroke: Option<Instant> = None,
    prefilled: Option<(ChatId, String)> = None,
    chat_search_open: bool = false,
    chat_search: String = String::new(),
    chat_search_hits: Vec<Message> = Vec::new(),
    chat_search_truncated: bool = false,
    chat_search_pending: bool = false,
    chat_search_selected: Option<usize> = None,
    chat_search_day: Option<jiff::civil::Date> = None,
    chat_search_month: jiff::civil::Date = app.chat_search_month,
    chat_search_calendar: bool = false,
    focus_chat_search: bool = false,
    info: Option<InfoPanel> = None,
    info_focus: Option<InfoFocus> = None,
    unread_divider: Option<UnreadDivider> = None,
    selection: Option<(ChatId, Vec<String>)> = None,
    selection_anchor: Option<String> = None,
    sweep: Option<Sweep> = None,
    picker: Option<PickerTab> = None,
    picker_anchor: Option<egui::Rect> = None,
    picker_search: String = String::new(),
    picker_focus: bool = false,
    reaction_target: Option<(ChatId, String)> = None,
    reaction_anchor: Option<egui::Rect> = None,
    reaction_beside_menu: bool = false,
    open_message_menu: Option<(ChatId, String)> = None,
    reaction_from_list: bool = false,
    emoji_jump: Option<&'static str> = None,
    pending: Vec<Staged> = Vec::new(),
    pending_view_once: bool = false,
    composer_tools_open: bool = false,
    pending_follow: Option<PendingFollow> = None,
    voice_chat: Option<ChatId> = None,
    voice_wanted: Option<(ChatId, String, Instant)> = None,
    image_preview: Option<PreviewState> = None,
    dialog: Option<Dialog> = None,
    forward_search: String = String::new(),
    forward_recipients: Vec<ChatId> = Vec::new(),
    forward_reviewing: bool = false,
    receipts_watch: Option<(ChatId, String)> = None,
    message_receipts: Option<crate::model::MessageReceipts> = None,
    group_name_edit: Option<String> = None,
    group_description_edit: Option<String> = None,
    scroll_to_bottom: bool = true,
    scroll_to_bottom_forced: bool = false,
    scroll_page: Option<Scroll> = None,
    at_bottom: bool = true,
    scroll_anchor: Option<String> = None,
    jump_highlight: Option<JumpHighlight> = None,
    cursor_followed: Option<(ChatId, String)> = None,
    reveal_cursor: bool = false,
    messages_focused: bool = false,
    focus_messages: bool = false,
    focus_composer: bool = true,
    window_focused: bool = false,
    dropping: bool = false,
    paste_keys: PasteKeys = PasteKeys::default(),
}

/// The chat list's state, for the locked chats' window.
pub(crate) struct ListView {
    locked_folder: bool,
    sidebar_visible: bool,
    scroll_chats_to_top: bool,
    focus_search: bool,
    label_filter: Option<String>,
    search: String,
    search_selected: Option<ChatId>,
    search_hits: Vec<Message>,
    search_due: Option<Instant>,
    chat_filter: ChatFilter,
    show_archived: bool,
    show_starred: bool,
    scroll_chat_into_view: Option<ChatId>,
}

impl ListView {
    fn fresh() -> Self {
        Self {
            locked_folder: false,
            sidebar_visible: true,
            scroll_chats_to_top: false,
            focus_search: false,
            label_filter: None,
            search: String::new(),
            search_selected: None,
            search_hits: Vec::new(),
            search_due: None,
            chat_filter: ChatFilter::All,
            show_archived: false,
            show_starred: false,
            scroll_chat_into_view: None,
        }
    }

    /// Trades this window's list for the one in `app`.
    fn swap(&mut self, app: &mut App) {
        std::mem::swap(&mut self.locked_folder, &mut app.locked_folder);
        std::mem::swap(&mut self.sidebar_visible, &mut app.sidebar_visible);
        std::mem::swap(&mut self.scroll_chats_to_top, &mut app.scroll_chats_to_top);
        std::mem::swap(&mut self.focus_search, &mut app.focus_search);
        std::mem::swap(&mut self.label_filter, &mut app.label_filter);
        let account = app.account_mut();
        std::mem::swap(&mut self.search, &mut account.search);
        std::mem::swap(&mut self.search_selected, &mut account.search_selected);
        std::mem::swap(&mut self.search_hits, &mut account.search_hits);
        std::mem::swap(&mut self.search_due, &mut account.search_due);
        std::mem::swap(&mut self.chat_filter, &mut account.chat_filter);
        std::mem::swap(&mut self.show_archived, &mut account.show_archived);
        std::mem::swap(&mut self.show_starred, &mut account.show_starred);
        std::mem::swap(
            &mut self.scroll_chat_into_view,
            &mut account.scroll_chat_into_view,
        );
    }
}

/// A chat in a window of its own, or the locked chats in theirs.
pub(crate) struct ChatWindow {
    pub(crate) account: AccountId,
    /// The chat on screen in the window; empty while the locked chats'
    /// window has none open.
    pub(crate) chat: ChatId,
    view: ChatView,
    /// The chat list's state, for the locked chats' window only.
    list: Option<ListView>,
    /// Actions for this window, applied with its state swapped in: the
    /// chat's opening, and a notification's message, for one.
    queued: Vec<Action>,
    /// Whether the window has the keyboard focus, so its chat is being read.
    pub(crate) focused: bool,
    /// The window's title, which follows the chat's name.
    title: String,
    /// Its composer's cursor and undo history. egui keeps a text field's
    /// state by id, for every window alike, and the composer's id is fixed.
    composer_state: Option<egui::text_edit::TextEditState>,
    /// Whether to bring the window forward on its next frame.
    raise: bool,
}

/// The size a chat window opens at, in points: wide enough that the
/// conversation keeps its wide header.
const WINDOW_SIZE: [f32; 2] = [680.0, 760.0];
const WINDOW_MIN: [f32; 2] = [360.0, 300.0];
/// The locked chats' window holds the list beside the conversation.
const LOCKED_WINDOW_SIZE: [f32; 2] = [1000.0, 760.0];
const LOCKED_WINDOW_MIN: [f32; 2] = [640.0, 400.0];

impl ChatWindow {
    pub(crate) fn viewport_id(&self) -> egui::ViewportId {
        if self.is_locked() {
            egui::ViewportId::from_hash_of(("locked-window", &self.account))
        } else {
            egui::ViewportId::from_hash_of(("chat-window", &self.account, &self.chat))
        }
    }

    /// Whether this is the locked chats' window.
    pub(crate) fn is_locked(&self) -> bool {
        self.list.is_some()
    }
}

impl App {
    /// Whether the views are being drawn, or their actions applied, for a
    /// chat window rather than the main one.
    pub fn in_chat_window(&self) -> bool {
        self.chat_window_pass
    }

    /// Whether the open chat is a locked one, whether or not the locked
    /// folder is open.
    fn open_chat_locked(&self) -> bool {
        self.open_chat
            .as_deref()
            .and_then(|id| self.chat(id))
            .is_some_and(|chat| chat.locked)
    }

    /// Whether the views are being drawn for the locked chats' window.
    pub fn in_locked_window(&self) -> bool {
        self.chat_window_pass && self.locked_window_pass
    }

    /// The window showing the chat in the account on screen, its own or the
    /// locked chats' window.
    pub(crate) fn chat_window_index(&self, chat: &str) -> Option<usize> {
        let account = &self.account().id;
        self.chat_windows.iter().position(|window| {
            &window.account == account && !window.chat.is_empty() && window.chat == chat
        })
    }

    /// Whether the lock's authentication is still wanted by a view other than
    /// the one leaving the locked folder: the locked chats' window, or the
    /// main window's folder while that window leaves it.
    pub(crate) fn chat_lock_held_elsewhere(&self) -> bool {
        if self.in_chat_window() {
            self.locked_window_pass && self.main_locked_folder
        } else {
            self.chat_windows.iter().any(ChatWindow::is_locked)
        }
    }

    /// Opens the account's locked chats in a window of their own, or brings
    /// that window forward. The folder asks for its code there if it must.
    pub(crate) fn open_locked_window(&mut self, ctx: &egui::Context) {
        let account = self.account().id.clone();
        if let Some(window) = self
            .chat_windows
            .iter_mut()
            .find(|window| window.is_locked() && window.account == account)
        {
            window.raise = true;
            ctx.request_repaint();
            return;
        }
        if self.in_chat_window() || self.locked_count() == 0 {
            return;
        }
        let title = crate::i18n::gettext(self.locale, "Locked chats").into_owned();
        let view = ChatView::fresh(self);
        self.chat_windows.push(ChatWindow {
            account,
            chat: ChatId::new(),
            view,
            list: Some(ListView::fresh()),
            queued: vec![Action::OpenLockedFolder],
            focused: false,
            title,
            composer_state: None,
            raise: false,
        });
        ctx.request_repaint();
    }

    /// Whether the reader is looking at the chat in a window of its own.
    pub(crate) fn reading_in_chat_window(&self, chat: &str) -> bool {
        !self.window_hidden
            && self
                .chat_window_index(chat)
                .is_some_and(|index| self.chat_windows[index].focused)
    }

    /// Whether any chat window has the keyboard focus.
    pub(crate) fn chat_window_focused(&self) -> bool {
        self.chat_windows.iter().any(|window| window.focused)
    }

    /// Moves `chat` into a window of its own, or brings its window forward.
    /// A locked chat never gets one: it is read in the locked chats' window.
    pub(crate) fn open_chat_window(&mut self, chat: ChatId, ctx: &egui::Context) {
        if self.chat(&chat).is_none_or(|chat| chat.locked) {
            return;
        }
        let account = self.account().id.clone();
        if let Some(window) = self
            .chat_windows
            .iter_mut()
            .find(|window| !window.is_locked() && window.account == account && window.chat == chat)
        {
            window.raise = true;
            ctx.request_repaint();
            return;
        }
        if self.in_chat_window() {
            return;
        }
        let title = self.display_name(&chat);
        let view = ChatView::fresh(self);
        self.chat_windows.push(ChatWindow {
            account: self.account().id.clone(),
            queued: vec![Action::OpenChat(chat.clone())],
            chat,
            view,
            list: None,
            focused: false,
            title,
            composer_state: None,
            raise: false,
        });
    }

    /// Hands an action that names a chat with a window of its own to that
    /// window, and brings it forward. Returns whether it was handed over.
    pub(crate) fn route_to_chat_window(&mut self, chat: &str, action: Action) -> bool {
        if self.in_chat_window() {
            return false;
        }
        let Some(index) = self.chat_window_index(chat) else {
            return false;
        };
        let window = &mut self.chat_windows[index];
        window.queued.push(action);
        window.raise = true;
        true
    }

    /// Draws every chat window and applies what was done in it. Called from
    /// the main window's frame, after its own actions.
    pub(crate) fn show_chat_windows(&mut self, ctx: &egui::Context) {
        if self.chat_windows.is_empty() {
            return;
        }
        let mut windows = std::mem::take(&mut self.chat_windows);
        let mut kept = Vec::with_capacity(windows.len());
        for mut window in windows.drain(..) {
            let Some(index) = self
                .accounts
                .iter()
                .position(|account| account.id == window.account)
            else {
                // The account was removed, and its chats with it.
                continue;
            };
            if self.show_chat_window(ctx, index, &mut window) {
                kept.push(window);
            }
        }
        // A window opened from a chat window's actions joins the rest.
        kept.append(&mut self.chat_windows);
        self.chat_windows = kept;
    }

    /// Draws one chat window of the account at `index`. Returns whether the
    /// window stays open.
    fn show_chat_window(
        &mut self,
        ctx: &egui::Context,
        index: usize,
        window: &mut ChatWindow,
    ) -> bool {
        let previous = self.active;
        self.active = index;
        let locked = window.is_locked();
        window.view.swap(self);
        if let Some(list) = window.list.as_mut() {
            list.swap(self);
        }
        // The main window's folder, now in the window's copy.
        self.main_locked_folder = window.list.as_ref().is_some_and(|list| list.locked_folder);
        let composer = crate::ui::conversation::composer_id();
        let main_composer = swap_text_state(ctx, composer, window.composer_state.take());
        self.chat_window_pass = true;
        self.locked_window_pass = locked;
        for action in std::mem::take(&mut window.queued) {
            self.apply(action, ctx);
        }
        // A chat locked while in a window of its own leaves it before its
        // name or messages are drawn again: it belongs to the locked chats.
        let mut closed = !locked && self.open_chat_locked();
        if !locked && let Some(chat) = self.open_chat.clone() {
            window.title = self.display_name(&chat);
        }
        let (size, min) = if locked {
            (LOCKED_WINDOW_SIZE, LOCKED_WINDOW_MIN)
        } else {
            (WINDOW_SIZE, WINDOW_MIN)
        };
        let builder = egui::ViewportBuilder::default()
            .with_title(window.title.clone())
            .with_app_id(fastframe_desktop::desktop_entry("zapfast"))
            .with_inner_size(size)
            .with_min_inner_size(min)
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            .with_decorations(!fastframe_titlebar::enabled());
        let shown = !closed;
        if shown {
            ctx.show_viewport_immediate(window.viewport_id(), builder, |ui, _class| {
                let child = ui.ctx().clone();
                if std::mem::take(&mut window.raise) {
                    child.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                let (close, focused) = child.input(|input| {
                    let viewport = input.viewport();
                    (
                        viewport.close_requested(),
                        viewport.focused.unwrap_or(false),
                    )
                });
                closed |= close;
                let focused = focused && !self.app_lock.is_locked();
                let regained = focused && !self.window_focused;
                self.window_focused = focused;
                window.focused = focused;
                if focused
                    && let Some(open) = self.open_chat.clone()
                    && self.chat(&open).is_some_and(|chat| chat.unread > 0)
                {
                    self.mark_read(&open);
                }
                if regained && child.memory(|memory| memory.focused()).is_none() {
                    self.focus_composer = true;
                }
                if !self.app_lock.is_locked() {
                    // Files dropped on the window, and pictures or files
                    // pasted into it, go to its own chat.
                    Self::paste_shift_insert(&child);
                    self.take_drops_and_pastes(&child);
                } else {
                    self.dropping = false;
                }
                if locked {
                    crate::ui::show_locked_window(self, ui);
                } else {
                    crate::ui::show_chat_window(self, ui);
                }
                // Its actions are applied in this window's pass, so a viewport
                // command they send reaches this window.
                self.apply_chat_window_actions(&child);
            });
        }
        if locked {
            // The folder was left, its code dismissed, or the lock's
            // authentication ended (a changed code, the app locked).
            if !self.locked_folder_open() && self.dialog != Some(Dialog::UnlockLockedChats) {
                closed = true;
            }
        } else if self.open_chat.is_none() || self.open_chat_locked() {
            // The chat left the window: closed from its header, gone, or
            // locked from inside it.
            closed = true;
        }
        if closed && self.open_chat.is_some() {
            self.apply(Action::CloseChat, ctx);
        }
        if locked {
            window.chat = self.open_chat.clone().unwrap_or_default();
        } else if let Some(chat) = self.open_chat.clone() {
            window.chat = chat;
        }
        self.chat_window_pass = false;
        self.locked_window_pass = false;
        window.composer_state = swap_text_state(ctx, composer, main_composer);
        if let Some(list) = window.list.as_mut() {
            list.swap(self);
        }
        window.view.swap(self);
        self.active = previous;
        if closed && locked && !self.locked_folder {
            // Nothing shows the locked chats any more.
            self.end_chat_lock_session();
        }
        if closed {
            window.focused = false;
        }
        !closed
    }

    /// `apply_actions` for a chat window: no history is kept, since Back and
    /// Forward belong to the main window.
    fn apply_chat_window_actions(&mut self, ctx: &egui::Context) {
        let mut actions = std::mem::take(&mut self.actions);
        while !actions.is_empty() {
            for action in actions.drain(..) {
                self.apply(action, ctx);
            }
            actions = std::mem::take(&mut self.actions);
        }
    }
}

/// Puts `state` in egui's memory for the text field `id`, and returns what
/// was there.
fn swap_text_state(
    ctx: &egui::Context,
    id: egui::Id,
    state: Option<egui::text_edit::TextEditState>,
) -> Option<egui::text_edit::TextEditState> {
    let previous = egui::text_edit::TextEditState::load(ctx, id);
    match state {
        Some(state) => state.store(ctx, id),
        None => ctx.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(id)),
    }
    previous
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app() -> App {
        let root = std::env::temp_dir().join(format!("zapfast-windows-{}", std::process::id()));
        let (mut app, _events) = App::headless(AppDirs::under(&root), Settings::default());
        app.chats.push(Chat::new(ADA.into(), "Ada".into()));
        app.chats.push(Chat::new(BOB.into(), "Bob".into()));
        app
    }

    const ADA: &str = "1@s.whatsapp.net";
    const BOB: &str = "2@s.whatsapp.net";

    /// A frame of the chat windows alone: tests embed every viewport in the
    /// main one, where two composers would share an id in one pass.
    fn frame(app: &mut App, ctx: &egui::Context) {
        frame_with(app, ctx, Vec::new());
    }

    fn frame_with(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            app.apply_actions(ui.ctx());
            app.show_chat_windows(ui.ctx());
        });
        output.textures_delta.clear();
    }

    #[test]
    fn a_chat_window_keeps_its_own_composer_and_leaves_its_draft() {
        let mut app = app();
        let ctx = egui::Context::default();
        app.attach(&ctx);
        app.apply(Action::OpenChat(ADA.into()), &ctx);
        app.composer = "to Ada".into();
        app.apply(Action::OpenChatWindow(BOB.into()), &ctx);
        frame(&mut app, &ctx);
        assert_eq!(app.chat_windows.len(), 1);
        assert_eq!(app.chat_windows[0].chat, BOB);
        assert_eq!(app.chat_windows[0].view.open_chat.as_deref(), Some(BOB));
        assert_eq!(
            app.open_chat.as_deref(),
            Some(ADA),
            "the main window keeps its chat"
        );
        assert_eq!(app.composer, "to Ada");

        app.chat_windows[0].view.composer = "to Bob".into();
        frame(&mut app, &ctx);
        assert_eq!(app.composer, "to Ada", "each window has its own composer");
        assert_eq!(app.chat_windows[0].view.composer, "to Bob");

        app.chat_windows[0].queued.push(Action::CloseChat);
        frame(&mut app, &ctx);
        assert!(
            app.chat_windows.is_empty(),
            "closing the chat closes its window"
        );
        assert_eq!(app.drafts.get(BOB).map(String::as_str), Some("to Bob"));
        assert_eq!(app.open_chat.as_deref(), Some(ADA));
    }

    #[test]
    fn the_open_chat_stays_in_the_main_window_beside_its_own() {
        let mut app = app();
        let ctx = egui::Context::default();
        app.attach(&ctx);
        app.apply(Action::OpenChat(ADA.into()), &ctx);
        app.composer = "half written".into();
        app.apply(Action::OpenChatWindow(ADA.into()), &ctx);
        frame(&mut app, &ctx);
        assert_eq!(
            app.open_chat.as_deref(),
            Some(ADA),
            "the main window keeps it"
        );
        assert_eq!(app.composer, "half written", "with its composer");
        assert_eq!(app.chat_windows[0].view.open_chat.as_deref(), Some(ADA));
        assert!(
            app.chat_windows[0].view.composer.is_empty(),
            "the window has its own"
        );

        // Asking again brings the one window forward rather than a second.
        app.apply(Action::OpenChatWindow(ADA.into()), &ctx);
        frame(&mut app, &ctx);
        assert_eq!(app.chat_windows.len(), 1);
        assert_eq!(app.open_chat.as_deref(), Some(ADA));
    }

    /// The app with Ada's chat locked behind a code.
    fn locked_app() -> App {
        let mut app = app();
        app.chats[0].locked = true;
        app.settings.set_chat_lock_code(Some("test-code"));
        app
    }

    fn locked_window(app: &App) -> Option<&ChatWindow> {
        app.chat_windows.iter().find(|window| window.is_locked())
    }

    #[test]
    fn the_locked_chats_open_in_a_window_of_their_own_behind_their_code() {
        let mut app = locked_app();
        let ctx = egui::Context::default();
        app.attach(&ctx);
        app.apply(Action::OpenChat(BOB.into()), &ctx);
        app.apply(Action::OpenLockedWindow, &ctx);
        frame(&mut app, &ctx);
        let window = locked_window(&app).expect("the locked chats' window");
        assert_eq!(
            window.view.dialog,
            Some(Dialog::UnlockLockedChats),
            "the window asks for the code"
        );
        assert!(app.dialog.is_none(), "the main window does not");

        app.chat_windows[0]
            .queued
            .push(Action::UnlockLockedFolder("test-code".into()));
        app.chat_windows[0]
            .queued
            .push(Action::OpenChat(ADA.into()));
        frame(&mut app, &ctx);
        let window = locked_window(&app).expect("still open");
        assert!(window.list.as_ref().unwrap().locked_folder);
        assert_eq!(window.chat, ADA);
        assert_eq!(window.title, "Locked chats", "the title names no chat");
        assert!(!app.locked_folder, "the main window keeps its list");
        assert_eq!(app.open_chat.as_deref(), Some(BOB));
        assert!(
            app.visible_chats().iter().all(|chat| !chat.locked),
            "the main list still hides the locked chats"
        );

        // Asking again brings the one window forward.
        app.apply(Action::OpenLockedWindow, &ctx);
        frame(&mut app, &ctx);
        assert_eq!(app.chat_windows.len(), 1);
    }

    #[test]
    fn dismissing_the_code_closes_the_locked_window() {
        let mut app = locked_app();
        let ctx = egui::Context::default();
        app.attach(&ctx);
        app.apply(Action::OpenLockedWindow, &ctx);
        frame(&mut app, &ctx);
        app.chat_windows[0].queued.push(Action::CloseDialog);
        frame(&mut app, &ctx);
        assert!(app.chat_windows.is_empty());
    }

    #[test]
    fn the_main_window_leaving_its_folder_leaves_the_locked_window_open() {
        let mut app = locked_app();
        let ctx = egui::Context::default();
        app.attach(&ctx);
        app.apply(Action::OpenLockedWindow, &ctx);
        frame(&mut app, &ctx);
        app.chat_windows[0]
            .queued
            .push(Action::UnlockLockedFolder("test-code".into()));
        frame(&mut app, &ctx);

        // The main window asks for the code of its own, opens the folder and
        // leaves it.
        app.apply(Action::OpenLockedFolder, &ctx);
        assert_eq!(app.dialog, Some(Dialog::UnlockLockedChats));
        app.apply(Action::UnlockLockedFolder("test-code".into()), &ctx);
        assert!(app.locked_folder_open());
        app.apply(Action::CloseLockedFolder, &ctx);
        assert!(!app.locked_folder_open());
        frame(&mut app, &ctx);
        assert!(locked_window(&app).is_some(), "the window stays unlocked");

        // Leaving the folder in the window closes it, and the lock with it.
        app.chat_windows[0].queued.push(Action::CloseLockedFolder);
        frame(&mut app, &ctx);
        assert!(app.chat_windows.is_empty());
        assert!(app.chat_lock_session.is_none());
        app.apply(Action::OpenLockedFolder, &ctx);
        assert_eq!(app.dialog, Some(Dialog::UnlockLockedChats));
    }

    #[test]
    fn the_locked_window_closes_when_the_lock_ends() {
        let mut app = locked_app();
        let ctx = egui::Context::default();
        app.attach(&ctx);
        app.apply(Action::OpenLockedWindow, &ctx);
        frame(&mut app, &ctx);
        app.chat_windows[0]
            .queued
            .push(Action::UnlockLockedFolder("test-code".into()));
        app.chat_windows[0]
            .queued
            .push(Action::OpenChat(ADA.into()));
        frame(&mut app, &ctx);
        app.chat_windows[0].view.composer = "unsent".into();

        app.window_gone();
        frame(&mut app, &ctx);
        assert!(app.chat_windows.is_empty());
        assert_eq!(
            app.drafts.get(ADA).map(String::as_str),
            Some("unsent"),
            "its unsent message stays as the draft"
        );
    }

    #[test]
    fn a_chat_locked_in_its_own_window_leaves_it() {
        let mut app = app();
        let ctx = egui::Context::default();
        app.attach(&ctx);
        app.apply(Action::OpenChatWindow(ADA.into()), &ctx);
        frame(&mut app, &ctx);
        app.chat_windows[0].view.composer = "unsent".into();
        app.chats[0].locked = true;
        frame(&mut app, &ctx);
        assert!(app.chat_windows.is_empty(), "the window closes");
        assert_eq!(app.drafts.get(ADA).map(String::as_str), Some("unsent"));

        // And a locked chat is never given one.
        app.apply(Action::OpenChatWindow(ADA.into()), &ctx);
        frame(&mut app, &ctx);
        assert!(app.chat_windows.is_empty());
    }

    #[test]
    fn a_picture_pasted_in_a_chat_window_goes_to_its_chat() {
        let mut app = app();
        let ctx = egui::Context::default();
        app.attach(&ctx);
        app.apply(Action::OpenChat(ADA.into()), &ctx);
        app.apply(Action::OpenChatWindow(BOB.into()), &ctx);
        frame(&mut app, &ctx);
        ctx.data_mut(|data| {
            data.insert_temp(
                egui::Id::unique("fixture-clipboard-image"),
                (2_usize, 2_usize, vec![200_u8; 16]),
            );
        });
        frame_with(&mut app, &ctx, vec![egui::Event::Paste(String::new())]);
        assert_eq!(
            app.chat_windows[0].view.pending.len(),
            1,
            "staged in the window"
        );
        assert!(app.pending.is_empty(), "not in the main window's chat");
    }
}
