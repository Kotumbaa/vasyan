use crate::theme::{self, FONT_FAMILY};
use gpui::{
    Context, FocusHandle, Focusable, Hsla, KeyDownEvent, MouseButton, SharedString, Window, div,
    prelude::*, px,
};

pub struct SimpleInput {
    pub focus_handle: FocusHandle,
    pub value: String,
    pub placeholder: SharedString,
    pub masked: bool,
    pub transparent_bg: bool,
    on_submit: Option<Box<dyn Fn(&str, &mut Window, &mut Context<Self>) + 'static>>,
    on_change: Option<Box<dyn Fn(&str, &mut Window, &mut Context<Self>) + 'static>>,
}

impl SimpleInput {
    pub fn new(
        cx: &mut Context<Self>,
        placeholder: impl Into<SharedString>,
        masked: bool,
    ) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            value: String::new(),
            placeholder: placeholder.into(),
            masked,
            transparent_bg: false,
            on_submit: None,
            on_change: None,
        }
    }

    pub fn with_transparent_bg(mut self) -> Self {
        self.transparent_bg = true;
        self
    }

    pub fn on_submit(
        mut self,
        f: impl Fn(&str, &mut Window, &mut Context<Self>) + 'static,
    ) -> Self {
        self.on_submit = Some(Box::new(f));
        self
    }

    #[allow(dead_code)]
    pub fn on_change(
        mut self,
        f: impl Fn(&str, &mut Window, &mut Context<Self>) + 'static,
    ) -> Self {
        self.on_change = Some(Box::new(f));
        self
    }

    #[allow(dead_code)]
    pub fn set_value(&mut self, value: String, cx: &mut Context<Self>) {
        self.value = value;
        cx.notify();
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        let ctrl_or_cmd = ks.modifiers.control || ks.modifiers.platform;

        if ctrl_or_cmd {
            match ks.key.as_str() {
                "v" | "V" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let cleaned: String = text
                            .chars()
                            .filter(|c| *c != '\r' && *c != '\n')
                            .collect();
                        if !cleaned.is_empty() {
                            self.value.push_str(&cleaned);
                            self.emit_change(window, cx);
                            cx.notify();
                        }
                    }
                    return;
                }
                "Backspace" | "backspace" => {
                    self.value.clear();
                    self.emit_change(window, cx);
                    cx.notify();
                    return;
                }
                _ => {}
            }
        }

        match ks.key.as_str() {
            "backspace" | "Backspace" => {
                if self.value.pop().is_some() {
                    self.emit_change(window, cx);
                    cx.notify();
                }
            }
            "enter" | "Enter" => {
                if let Some(cb) = self.on_submit.take() {
                    let val = self.value.clone();
                    cb(&val, window, cx);
                    self.on_submit = Some(cb);
                }
            }
            "escape" | "Escape" => {
                if !self.value.is_empty() {
                    self.value.clear();
                    self.emit_change(window, cx);
                    cx.notify();
                }
            }
            _ => {
                if !ctrl_or_cmd && !ks.modifiers.alt {
                    if let Some(ch) = &ks.key_char {
                        if !ch.chars().any(|c| c.is_control()) {
                            self.value.push_str(ch);
                            self.emit_change(window, cx);
                            cx.notify();
                        }
                    } else if ks.key == "space" {
                        self.value.push(' ');
                        self.emit_change(window, cx);
                        cx.notify();
                    }
                }
            }
        }
    }

    fn emit_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cb) = self.on_change.take() {
            let val = self.value.clone();
            cb(&val, window, cx);
            self.on_change = Some(cb);
        }
    }
}

impl Focusable for SimpleInput {
    fn focus_handle(&self, _cx: &gpui::App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SimpleInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus_handle.is_focused(window);
        let is_empty = self.value.is_empty();
        let display_text: String = if is_empty {
            self.placeholder.to_string()
        } else if self.masked {
            "•".repeat(self.value.chars().count())
        } else {
            self.value.clone()
        };

        let bg: Hsla = if self.transparent_bg {
            theme::hex_alpha(0x000000, 0.0)
        } else if focused {
            theme::surface_elevated(0.88)
        } else {
            theme::surface_glass(0.75)
        };

        div()
            .id(SharedString::from(format!("input-{}", self.placeholder)))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, _cx| {
                    window.focus(&this.focus_handle);
                }),
            )
            .w_full()
            .h(px(if self.transparent_bg { 40.0 } else { 42.0 }))
            .px(px(if self.transparent_bg { 6.0 } else { 16.0 }))
            .rounded(px(if self.transparent_bg { 20.0 } else { 12.0 }))
            .bg(bg)
            .flex()
            .items_center()
            .justify_between()
            .font_family(FONT_FAMILY)
            .text_sm()
            .cursor_text()
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_color(if is_empty {
                        theme::text_muted()
                    } else {
                        theme::text_primary()
                    })
                    .child(if focused && !is_empty {
                        format!("{display_text}|")
                    } else if focused && is_empty {
                        "|".to_string()
                    } else {
                        display_text
                    }),
            )
    }
}
