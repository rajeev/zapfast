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
}

/// A chat in a window of its own.
pub(crate) struct ChatWindow {
    pub(crate) account: AccountId,
    pub(crate) chat: ChatId,
    view: ChatView,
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

impl ChatWindow {
    pub(crate) fn viewport_id(&self) -> egui::ViewportId {
        egui::ViewportId::from_hash_of(("chat-window", &self.account, &self.chat))
    }
}

impl App {
    /// Whether the views are being drawn, or their actions applied, for a
    /// chat window rather than the main one.
    pub fn in_chat_window(&self) -> bool {
        self.chat_window_pass
    }

    /// Whether the chat has a window of its own in the account on screen.
    pub(crate) fn chat_window_index(&self, chat: &str) -> Option<usize> {
        let account = &self.account().id;
        self.chat_windows
            .iter()
            .position(|window| &window.account == account && window.chat == chat)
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
    pub(crate) fn open_chat_window(&mut self, chat: ChatId, ctx: &egui::Context) {
        if self.chat(&chat).is_none() {
            return;
        }
        if let Some(index) = self.chat_window_index(&chat) {
            self.chat_windows[index].raise = true;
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
        window.view.swap(self);
        let composer = crate::ui::conversation::composer_id();
        let main_composer = swap_text_state(ctx, composer, window.composer_state.take());
        self.chat_window_pass = true;
        for action in std::mem::take(&mut window.queued) {
            self.apply(action, ctx);
        }
        let mut closed = false;
        if let Some(chat) = self.open_chat.clone() {
            window.title = self.display_name(&chat);
        }
        let builder = egui::ViewportBuilder::default()
            .with_title(window.title.clone())
            .with_app_id(fastframe_desktop::desktop_entry("zapfast"))
            .with_inner_size(WINDOW_SIZE)
            .with_min_inner_size(WINDOW_MIN)
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            .with_decorations(!fastframe_titlebar::enabled());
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
            crate::ui::show_chat_window(self, ui);
            // Its actions are applied in this window's pass, so a viewport
            // command they send reaches this window.
            self.apply_chat_window_actions(&child);
        });
        // The chat left the window: closed from its header, or gone.
        if self.open_chat.is_none() {
            closed = true;
        }
        if closed {
            self.apply(Action::CloseChat, ctx);
        }
        if let Some(chat) = self.open_chat.clone() {
            window.chat = chat;
        }
        self.chat_window_pass = false;
        window.composer_state = swap_text_state(ctx, composer, main_composer);
        window.view.swap(self);
        self.active = previous;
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
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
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
}
