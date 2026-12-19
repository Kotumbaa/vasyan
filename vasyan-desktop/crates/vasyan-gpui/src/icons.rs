use anyhow::Result;
use gpui::{AssetSource, Hsla, SharedString, Svg, prelude::*, px, svg};
use std::borrow::Cow;

pub const HOME: &str = "icons/home.svg";
pub const SEARCH: &str = "icons/search.svg";
pub const LIBRARY: &str = "icons/library.svg";
pub const QUEUE: &str = "icons/queue.svg";
pub const SETTINGS: &str = "icons/settings.svg";
pub const LOGOUT: &str = "icons/logout.svg";
pub const PLAY: &str = "icons/play.svg";
pub const PAUSE: &str = "icons/pause.svg";
pub const PREV: &str = "icons/prev.svg";
pub const NEXT: &str = "icons/next.svg";
pub const SHUFFLE: &str = "icons/shuffle.svg";
pub const REPEAT: &str = "icons/repeat.svg";
pub const REPEAT_ONE: &str = "icons/repeat_one.svg";
pub const HEART_LINE: &str = "icons/heart_line.svg";
pub const HEART_FILL: &str = "icons/heart_fill.svg";
pub const VOLUME: &str = "icons/volume.svg";
pub const VOLUME_MUTE: &str = "icons/volume_mute.svg";
pub const LYRICS: &str = "icons/lyrics.svg";
pub const MUSIC_NOTE: &str = "icons/music_note.svg";
pub const CHEVRON_LEFT: &str = "icons/chevron_left.svg";
pub const WAVE: &str = "icons/wave.svg";
pub const FIRE: &str = "icons/fire.svg";
pub const WIN_MIN: &str = "icons/win_min.svg";
pub const WIN_MAX: &str = "icons/win_max.svg";
pub const WIN_RESTORE: &str = "icons/win_restore.svg";
pub const WIN_CLOSE: &str = "icons/win_close.svg";
pub const VERIFIED_SEAL: &str = "icons/verified_seal.svg";
pub const CHECK: &str = "icons/check.svg";
pub const MINI_PLAYER: &str = "icons/mini_player.svg";
pub const EXPAND: &str = "icons/expand.svg";
pub const FULLSCREEN: &str = "icons/fullscreen.svg";
pub const FULLSCREEN_EXIT: &str = "icons/fullscreen_exit.svg";

pub struct IconAssets;

impl AssetSource for IconAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            HOME => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M4 10.5L12 4L20 10.5V19.5C20 20.05 19.55 20.5 19 20.5H14.5V14.5H9.5V20.5H5C4.45 20.5 4 20.05 4 19.5V10.5Z" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            SEARCH => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="11" cy="11" r="6.5" stroke="white" stroke-width="1.8"/><path d="M16 16L20.5 20.5" stroke="white" stroke-width="1.8" stroke-linecap="round"/></svg>"#),
            LIBRARY => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M4.5 5.5V19.5M9.5 4.5V19.5M14.5 5.5L19.5 19.5" stroke="white" stroke-width="1.8" stroke-linecap="round"/></svg>"#),
            QUEUE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M4 7H17M4 12H14M4 17H11M17 11V17.5M17 17.5C17 18.6 16.1 19.5 15 19.5C13.9 19.5 13 18.6 13 17.5C13 16.4 13.9 15.5 15 15.5C16.1 15.5 17 16.4 17 17.5ZM17 11L20 12.2" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            SETTINGS => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><circle cx="12" cy="12" r="3" stroke="white" stroke-width="1.8"/><path d="M12 3.5V5.5M12 18.5V20.5M4.6 7.8L6.3 8.8M17.7 15.2L19.4 16.2M4.6 16.2L6.3 15.2M17.7 8.8L19.4 7.8M3.5 12H5.5M18.5 12H20.5" stroke="white" stroke-width="1.8" stroke-linecap="round"/></svg>"#),
            LOGOUT => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M10 4.5H6C5.17 4.5 4.5 5.17 4.5 6V18C4.5 18.83 5.17 19.5 6 19.5H10M15.5 16L19.5 12M19.5 12L15.5 8M19.5 12H9.5" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            PLAY => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M7.5 5.2C7.5 4.4 8.4 3.9 9.1 4.3L19.3 10.6C19.9 11 19.9 12 19.3 12.4L9.1 18.7C8.4 19.1 7.5 18.6 7.5 17.8V5.2Z" fill="white"/></svg>"#),
            PAUSE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><rect x="6.5" y="5" width="3.8" height="14" rx="1.4" fill="white"/><rect x="13.7" y="5" width="3.8" height="14" rx="1.4" fill="white"/></svg>"#),
            PREV => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><rect x="5" y="5.5" width="2.2" height="13" rx="1.1" fill="white"/><path d="M18.2 6.2C18.2 5.4 17.3 4.9 16.6 5.4L8.5 11.1C7.9 11.5 7.9 12.5 8.5 12.9L16.6 18.6C17.3 19.1 18.2 18.6 18.2 17.8V6.2Z" fill="white"/></svg>"#),
            NEXT => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><rect x="16.8" y="5.5" width="2.2" height="13" rx="1.1" fill="white"/><path d="M5.8 6.2C5.8 5.4 6.7 4.9 7.4 5.4L15.5 11.1C16.1 11.5 16.1 12.5 15.5 12.9L7.4 18.6C6.7 19.1 5.8 18.6 5.8 17.8V6.2Z" fill="white"/></svg>"#),
            SHUFFLE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M3.5 7H7.2C8.3 7 9.3 7.5 10 8.4L14 13.6C14.7 14.5 15.7 15 16.8 15H20.5M20.5 15L18 12.5M20.5 15L18 17.5M3.5 17H7.2C8.3 17 9.3 16.5 10 15.6L11 14.3M13 9.7L14 8.4C14.7 7.5 15.7 7 16.8 7H20.5M20.5 7L18 4.5M20.5 7L18 9.5" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            REPEAT => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M17 4.5L20 7.5L17 10.5M4 11.5V10.5C4 8.8 5.3 7.5 7 7.5H20M7 19.5L4 16.5L7 13.5M20 12.5V13.5C20 15.2 18.7 16.5 17 16.5H4" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            REPEAT_ONE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M17 4.5L20 7.5L17 10.5M4 11.5V10.5C4 8.8 5.3 7.5 7 7.5H20M7 19.5L4 16.5L7 13.5M20 12.5V13.5C20 15.2 18.7 16.5 17 16.5H4M12 10V14.5M11 10.8L12 10" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            HEART_LINE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M12 20.2C12 20.2 4 15.1 4 9.2C4 6.5 6.1 4.5 8.6 4.5C10.1 4.5 11.4 5.3 12 6.5C12.6 5.3 13.9 4.5 15.4 4.5C17.9 4.5 20 6.5 20 9.2C20 15.1 12 20.2 12 20.2Z" stroke="white" stroke-width="1.8" stroke-linejoin="round"/></svg>"#),
            HEART_FILL => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M12 20.2C12 20.2 4 15.1 4 9.2C4 6.5 6.1 4.5 8.6 4.5C10.1 4.5 11.4 5.3 12 6.5C12.6 5.3 13.9 4.5 15.4 4.5C17.9 4.5 20 6.5 20 9.2C20 15.1 12 20.2 12 20.2Z" fill="white"/></svg>"#),
            VOLUME => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M11 5.5L6.5 9.2H3.5V14.8H6.5L11 18.5V5.5Z" fill="white"/><path d="M15 9.2C16.2 10.4 16.2 13.6 15 14.8M17.8 7C20.1 9.6 20.1 14.4 17.8 17" stroke="white" stroke-width="1.8" stroke-linecap="round"/></svg>"#),
            VOLUME_MUTE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M11 5.5L6.5 9.2H3.5V14.8H6.5L11 18.5V5.5Z" fill="white"/><path d="M15.5 9.5L20 14.5M20 9.5L15.5 14.5" stroke="white" stroke-width="1.8" stroke-linecap="round"/></svg>"#),
            LYRICS => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M5 7H19M5 12H15M5 17H12" stroke="white" stroke-width="1.8" stroke-linecap="round"/><circle cx="17.5" cy="16.5" r="2.2" stroke="white" stroke-width="1.8"/></svg>"#),
            MUSIC_NOTE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M10 16.5V6.5L19 4.5V14.5" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/><circle cx="7.5" cy="16.5" r="2.5" stroke="white" stroke-width="1.8"/><circle cx="16.5" cy="14.5" r="2.5" stroke="white" stroke-width="1.8"/></svg>"#),
            CHEVRON_LEFT => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M15 6L9 12L15 18" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            WAVE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M3 13C5.2 9 7.8 9 10 13C12.2 17 14.8 17 17 13C18.5 10.3 20 10.3 21 12M3 8.5C5.2 4.5 7.8 4.5 10 8.5C12.2 12.5 14.8 12.5 17 8.5C18.5 5.8 20 5.8 21 7.5M3 17.5C5.2 13.5 7.8 13.5 10 17.5C12.2 21.5 14.8 21.5 17 17.5C18.5 14.8 20 14.8 21 16.5" stroke="white" stroke-width="1.8" stroke-linecap="round"/></svg>"#),
            FIRE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M12.5 3C12.5 3 17.5 6.8 17.5 12.2C17.5 16.1 14.9 19.5 11.8 19.5C8.5 19.5 6.5 16.9 6.5 13.8C6.5 11.4 7.8 9.2 9.2 8C9.2 8 9 10.6 10.8 11.2C10.5 8.2 12.5 3 12.5 3Z" stroke="white" stroke-width="1.8" stroke-linejoin="round"/></svg>"#),
            WIN_MIN => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M6 12H18" stroke="white" stroke-width="1.75" stroke-linecap="round"/></svg>"#),
            WIN_MAX => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><rect x="6.5" y="6.5" width="11" height="11" rx="1.8" stroke="white" stroke-width="1.75"/></svg>"#),
            WIN_RESTORE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><rect x="5.5" y="8.5" width="9.5" height="9.5" rx="1.5" stroke="white" stroke-width="1.75"/><path d="M9 8.5V7C9 6.17 9.67 5.5 10.5 5.5H17C17.83 5.5 18.5 6.17 18.5 7V13.5C18.5 14.33 17.83 15 17 15H15" stroke="white" stroke-width="1.75" stroke-linecap="round"/></svg>"#),
            WIN_CLOSE => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M7 7L17 17M17 7L7 17" stroke="white" stroke-width="1.75" stroke-linecap="round"/></svg>"#),
            VERIFIED_SEAL => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M10.007 2.104C8.605 1.65 7.082 2.281 6.412 3.593L5.606 5.17C5.51 5.358 5.358 5.51 5.17 5.606L3.593 6.412C2.281 7.082 1.65 8.605 2.104 10.007L2.649 11.692C2.714 11.892 2.714 12.108 2.649 12.308L2.104 13.993C1.65 15.395 2.281 16.918 3.593 17.588L5.17 18.394C5.358 18.49 5.51 18.642 5.606 18.83L6.412 20.407C7.082 21.719 8.605 22.35 10.007 21.896L11.692 21.351C11.892 21.286 12.108 21.286 12.308 21.351L13.993 21.896C15.395 22.35 16.918 21.719 17.588 20.407L18.394 18.83C18.49 18.642 18.642 18.49 18.83 18.394L20.407 17.588C21.719 16.918 22.35 15.395 21.896 13.993L21.351 12.308C21.286 12.108 21.286 11.892 21.351 11.692L21.896 10.007C22.35 8.605 21.719 7.082 20.407 6.412L18.83 5.606C18.642 5.51 18.49 5.358 18.394 5.17L17.588 3.593C16.918 2.281 15.395 1.65 13.993 2.104L12.308 2.649C12.108 2.714 11.892 2.714 11.692 2.649L10.007 2.104Z" fill="white"/></svg>"#),
            CHECK => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M6.5 12.2L10.2 15.9L17.6 8.3" stroke="white" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            MINI_PLAYER => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><rect x="3.5" y="5" width="17" height="14" rx="2.5" stroke="white" stroke-width="1.8"/><rect x="11.5" y="11" width="6.5" height="5" rx="1.2" fill="white"/></svg>"#),
            EXPAND => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M14 5H19V10M19 5L13 11M10 19H5V14M5 19L11 13" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            FULLSCREEN => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M4.5 9.5V5.5C4.5 4.95 4.95 4.5 5.5 4.5H9.5M14.5 4.5H18.5C19.05 4.5 19.5 4.95 19.5 5.5V9.5M19.5 14.5V18.5C19.5 19.05 19.05 19.5 18.5 19.5H14.5M9.5 19.5H5.5C4.95 19.5 4.5 19.05 4.5 18.5V14.5" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            FULLSCREEN_EXIT => Some(br#"<svg viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg"><path d="M9.5 4.5V8.5C9.5 9.05 9.05 9.5 8.5 9.5H4.5M19.5 9.5H15.5C14.95 9.5 14.5 9.05 14.5 8.5V4.5M14.5 19.5V15.5C14.5 14.95 14.95 14.5 15.5 14.5H19.5M4.5 14.5H8.5C9.05 14.5 9.5 14.95 9.5 15.5V19.5" stroke="white" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/></svg>"#),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(Vec::new())
    }
}

pub fn icon(path: &'static str, size_px: f32, color: Hsla) -> Svg {
    svg()
        .path(path)
        .size(px(size_px))
        .text_color(color)
        .flex_none()
}
