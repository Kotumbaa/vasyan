//! Единая карточка медиа-сущности (`MediaCard`): артисты, альбомы, синглы и миксы.

use crate::app::VasyanApp;
use crate::icons;
use crate::motion;
use crate::theme;
use gpui::{
    AnyElement, ClickEvent, Context, ObjectFit, RenderImage, SharedString, Window, div, img,
    prelude::*, px,
};
use std::sync::Arc;

pub struct MediaCard {
    id: SharedString,
    title: SharedString,
    subtitle: Option<SharedString>,
    cover: Option<Arc<RenderImage>>,
    width_px: Option<f32>,
    cover_size_px: f32,
    cover_rounding_px: f32,
    cover_full_w: bool,
    center_text: bool,
    title_lines: usize,
    overlay: Option<AnyElement>,
}

impl MediaCard {
    pub fn new(id: impl Into<SharedString>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            subtitle: None,
            cover: None,
            width_px: None,
            cover_size_px: 152.0,
            cover_rounding_px: 14.0,
            cover_full_w: false,
            center_text: false,
            title_lines: 1,
            overlay: None,
        }
    }

    pub fn subtitle(mut self, subtitle: impl Into<SharedString>) -> Self {
        let s: SharedString = subtitle.into();
        if !s.is_empty() {
            self.subtitle = Some(s);
        }
        self
    }

    pub fn cover(mut self, cover: Option<Arc<RenderImage>>, size_px: f32, rounding_px: f32) -> Self {
        self.cover = cover;
        self.cover_size_px = size_px;
        self.cover_rounding_px = rounding_px;
        self.cover_full_w = false;
        self
    }

    /// Обложка во всю ширину карточки с фиксированной высотой (для сетки миксов).
    pub fn cover_full_w(
        mut self,
        cover: Option<Arc<RenderImage>>,
        height_px: f32,
        rounding_px: f32,
    ) -> Self {
        self.cover = cover;
        self.cover_size_px = height_px;
        self.cover_rounding_px = rounding_px;
        self.cover_full_w = true;
        self
    }

    pub fn width(mut self, width_px: f32) -> Self {
        self.width_px = Some(width_px);
        self
    }

    pub fn center_text(mut self) -> Self {
        self.center_text = true;
        self
    }

    pub fn title_lines(mut self, lines: usize) -> Self {
        self.title_lines = lines;
        self
    }

    pub fn overlay(mut self, overlay: impl IntoElement) -> Self {
        self.overlay = Some(overlay.into_any_element());
        self
    }

    /// Reserve the same cover, padding and text line boxes as the loaded card.
    pub fn loading(self, with_subtitle: bool) -> AnyElement {
        let line = |width: f32, height: f32| {
            div().h(px(height)).flex().items_center().child(
                div().w(px(width)).h(px(height * 0.6)).rounded_md()
                    .bg(theme::hex_alpha(0xFFFFFF, 0.065)),
            )
        };
        div()
            .when_some(self.width_px, |el, w| el.w(px(w)))
            .p_2p5().rounded_2xl().bg(theme::hex_alpha(0xFFFFFF, 0.03))
            .flex().flex_col().gap_2p5()
            .when(self.center_text, |el| el.items_center())
            .child(div()
                .when(self.cover_full_w, |el| el.w_full())
                .when(!self.cover_full_w, |el| el.w(px(self.cover_size_px)))
                .h(px(self.cover_size_px)).rounded(px(self.cover_rounding_px))
                .bg(theme::surface_elevated(0.85)))
            .child(div().flex().flex_col().gap(px(2.0)).overflow_hidden()
                .child(line(86.0, theme::TEXT_SECONDARY * theme::LEADING_TIGHT))
                .when(with_subtitle, |el| el.child(
                    line(64.0, theme::TEXT_CAPTION * theme::LEADING_NORMAL)
                )))
            .into_any_element()
    }

    pub fn render(
        self,
        app: &VasyanApp,
        cx: &Context<VasyanApp>,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        let hk = motion::hover_key(&self.id);
        let h = app.hover_val(hk);
        let r = self.cover_rounding_px;
        let ch = self.cover_size_px;

        let cover_img: AnyElement = match self.cover {
            Some(render_img) => img(render_img)
                .absolute()
                .inset_0()
                .size_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            None => div()
                .absolute()
                .inset_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(icons::icon(
                    icons::MUSIC_NOTE,
                    (ch * 0.36).clamp(16.0, 44.0),
                    theme::text_muted(),
                ))
                .into_any_element(),
        };

        let cover_box = div()
            .when(self.cover_full_w, |el| el.w_full())
            .when(!self.cover_full_w, |el| el.w(px(ch)))
            .h(px(ch))
            .rounded(px(r))
            .overflow_hidden()
            .relative()
            .bg(theme::surface_elevated(0.85))
            .child(cover_img)
            .when_some(self.overlay, |el, ov| el.child(ov));

        let title_el = div()
            .when(self.center_text, |el| el.w_full().text_center())
            .text_size(px(theme::TEXT_SECONDARY))
            .line_height(gpui::relative(theme::LEADING_TIGHT))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(theme::text_primary())
            .line_clamp(self.title_lines)
            .child(self.title);

        let text_col = div()
            .when(self.cover_full_w, |el| el.px_0p5())
            .when(self.center_text, |el| el.w_full().items_center())
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(title_el)
            .when_some(self.subtitle, |el, sub| {
                el.child(
                    div()
                        .when(self.center_text, |s| s.w_full().text_center())
                        .text_size(px(theme::TEXT_CAPTION))
                        .line_height(gpui::relative(theme::LEADING_NORMAL))
                        .font_family(theme::FONT_META)
                        .text_color(theme::text_secondary())
                        .line_clamp(1)
                        .child(sub),
                )
            });

        div()
            .id(self.id)
            .when_some(self.width_px, |el, w| el.w(px(w)))
            .p_2p5()
            .rounded_2xl()
            .bg(theme::hex_alpha(0xFFFFFF, 0.03 + 0.07 * h))
            .active(|s| s.opacity(0.84))
            .cursor_pointer()
            .flex()
            .flex_col()
            .when(self.center_text, |el| el.items_center())
            .gap_2p5()
            .on_hover(cx.listener(move |this, hovered, window, cx| {
                this.set_hover(hk, *hovered, window, cx);
            }))
            .on_click(on_click)
            .child(cover_box)
            .child(text_col)
            .into_any_element()
    }
}
