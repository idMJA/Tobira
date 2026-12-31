//! Rune UI for Tobira: the Midnight Ink + Muted Brass visual language.

use std::sync::OnceLock;

use rune::{
    Align, Color, Cx, Direction, El, Icon, Pixels, TextEdit, TextStyle, Tx, col, el, icon, row,
    text, text_input,
};

use crate::app::{Dialog, Route, State};

pub mod add_account;
pub mod backup;
pub mod home;
pub mod link;
pub mod lock;
pub mod prompt;
pub mod settings;

// ---------------------------------------------------------------------------
// Palette and type
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
pub struct Palette {
    pub canvas: Color,
    pub surface: Color,
    pub raised: Color,
    pub hairline: Color,
    pub text: Color,
    pub secondary: Color,
    pub muted: Color,
    pub accent: Color,
    pub accent_pressed: Color,
    pub on_accent: Color,
    pub accent_soft: Color,
    pub success: Color,
    pub danger: Color,
    pub on_danger: Color,
    pub danger_soft: Color,
    pub scrim: Color,
    pub swipe_tray: Color,
    pub shadow: Color,
}

pub fn palette(oled: bool) -> Palette {
    if oled {
        Palette {
            canvas: Color::srgb(0x000000),
            surface: Color::srgb(0x070A0E),
            raised: Color::srgb(0x11161D),
            hairline: Color::srgb(0x212A36),
            text: Color::srgb(0xF1EFE9),
            secondary: Color::srgb(0xA7B1BD),
            muted: Color::srgb(0x76828F),
            accent: Color::srgb(0xCBA96A),
            accent_pressed: Color::srgb(0xB08F54),
            on_accent: Color::srgb(0x1A1408),
            accent_soft: Color::srgba_u8(0xCB, 0xA9, 0x6A, 0x29),
            success: Color::srgb(0x74BD98),
            danger: Color::srgb(0xE27A70),
            on_danger: Color::srgb(0x1A1408),
            danger_soft: Color::srgba_u8(0xE2, 0x7A, 0x70, 0x24),
            scrim: Color::srgba_u8(0, 0, 0, 0xCC),
            swipe_tray: Color::srgb(0x221D13),
            shadow: Color::srgba_u8(0, 0, 0, 0x88),
        }
    } else {
        Palette {
            canvas: Color::srgb(0x0B1017),
            surface: Color::srgb(0x121923),
            raised: Color::srgb(0x1A2330),
            hairline: Color::srgb(0x263140),
            text: Color::srgb(0xF1EFE9),
            secondary: Color::srgb(0x9BA7B4),
            muted: Color::srgb(0x6F7B89),
            accent: Color::srgb(0xCBA96A),
            accent_pressed: Color::srgb(0xB08F54),
            on_accent: Color::srgb(0x1A1408),
            accent_soft: Color::srgba_u8(0xCB, 0xA9, 0x6A, 0x24),
            success: Color::srgb(0x69B18D),
            danger: Color::srgb(0xD96C63),
            on_danger: Color::srgb(0x1A1408),
            danger_soft: Color::srgba_u8(0xD9, 0x6C, 0x63, 0x1F),
            scrim: Color::srgba_u8(0x06, 0x09, 0x0D, 0xCC),
            swipe_tray: Color::srgb(0x2B2418),
            shadow: Color::srgba_u8(0, 0, 0, 0x80),
        }
    }
}

pub const TITLE_LARGE: TextStyle = TextStyle::new(22.0, 600.0).lh(28.0).tracking(-0.2);
pub const TITLE_MEDIUM: TextStyle = TextStyle::new(16.0, 600.0).lh(22.0).tracking(-0.1);
pub const TITLE_SMALL: TextStyle = TextStyle::new(15.0, 600.0).lh(20.0);
pub const BODY_LARGE: TextStyle = TextStyle::new(16.0, 400.0).lh(24.0);
pub const BODY_MEDIUM: TextStyle = TextStyle::new(14.0, 400.0).lh(20.0);
pub const BODY_SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
pub const LABEL_LARGE: TextStyle = TextStyle::new(14.0, 600.0).lh(20.0).tracking(0.1);
pub const LABEL_MEDIUM: TextStyle = TextStyle::new(13.0, 500.0).lh(18.0).tracking(0.1);
pub const LABEL_SMALL: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0);
pub const CODE_MASK: TextStyle = TextStyle::new(14.0, 500.0).lh(20.0).tracking(1.0).mono();
pub const CODE_COMPACT: TextStyle = TextStyle::new(24.0, 600.0).lh(28.0).tracking(0.5).mono();
pub const CODE_LARGE: TextStyle = TextStyle::new(32.0, 600.0).lh(38.0).tracking(1.0).mono();
pub const CODE_HOME: TextStyle = TextStyle::new(18.0, 600.0).lh(22.0).tracking(2.0).mono();
pub const MONO_LABEL: TextStyle = TextStyle::new(13.0, 500.0).lh(18.0).mono();
pub const SECTION_LABEL: TextStyle = TextStyle::new(13.0, 500.0).lh(18.0).tracking(0.8).mono();
pub const FOOTER_TEXT: TextStyle = TextStyle::new(12.0, 400.0).lh(16.0).tracking(0.3);

// ---------------------------------------------------------------------------
// Static glyphs
// ---------------------------------------------------------------------------

pub static ICON_SETTINGS: Icon = Icon {
    name: "settings",
    view: 24.0,
    body: r#"<path d="M12 15.2a3.2 3.2 0 1 0 0-6.4 3.2 3.2 0 0 0 0 6.4ZM19.4 15a1.7 1.7 0 0 0 .34 1.88l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.7 1.7 0 0 0-1.88-.34 1.7 1.7 0 0 0-1.03 1.56V21a2 2 0 1 1-4 0v-.09A1.7 1.7 0 0 0 8.94 19.3a1.7 1.7 0 0 0-1.88.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.57 15a1.7 1.7 0 0 0-1.56-1.03H3a2 2 0 1 1 0-4h.09A1.7 1.7 0 0 0 4.7 8.94a1.7 1.7 0 0 0-.34-1.88l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.57h.01A1.7 1.7 0 0 0 10.04 3V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1.03 1.56 1.7 1.7 0 0 0 1.88-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 19.43 9v.01A1.7 1.7 0 0 0 21 10.04H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1.03Z" stroke="currentColor" stroke-width="1.7" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static ICON_ADD: Icon = Icon {
    name: "add",
    view: 24.0,
    body: r#"<path d="M12 5v14M5 12h14" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

pub static ICON_BACK: Icon = Icon {
    name: "back",
    view: 24.0,
    body: r#"<path d="M15 5l-7 7 7 7" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static ICON_ARROW: Icon = Icon {
    name: "arrow-right",
    view: 24.0,
    body: r#"<path d="M5 12h14M13 6l6 6-6 6" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static ICON_QR: Icon = Icon {
    name: "qr",
    view: 24.0,
    body: r#"<rect x="3" y="3" width="7" height="7" rx="1.4" stroke="currentColor" stroke-width="1.8" fill="none"/><rect x="14" y="3" width="7" height="7" rx="1.4" stroke="currentColor" stroke-width="1.8" fill="none"/><rect x="3" y="14" width="7" height="7" rx="1.4" stroke="currentColor" stroke-width="1.8" fill="none"/><path d="M14 14h3v3h-3zM18 18h3v3h-3zM18 14h3M14 20v-1M14 3v7M3 14h7" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static ICON_BOLT: Icon = Icon {
    name: "bolt",
    view: 24.0,
    body: r#"<path d="M13.2 1.8 4.2 13.6h6.6l-1 8.6 9.6-12.4h-6.8z" fill="currentColor"/>"#,
};

pub static ICON_CAMERA: Icon = Icon {
    name: "camera",
    view: 24.0,
    body: r#"<path d="M3 8.2h4.2l1.6-2.6h6.4l1.6 2.6H21v12.4H3z" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"/><circle cx="12" cy="14.4" r="3.7" stroke="currentColor" stroke-width="1.8" fill="none"/>"#,
};

pub static ICON_CHECK: Icon = Icon {
    name: "check",
    view: 24.0,
    body: r#"<path d="M5 12.5l4.5 4.5L19 7.5" stroke="currentColor" stroke-width="2.2" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static ICON_CHEVRON: Icon = Icon {
    name: "chevron-right",
    view: 24.0,
    body: r#"<path d="M9 5l7 7-7 7" stroke="currentColor" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"/>"#,
};

pub static ICON_LOCK: Icon = Icon {
    name: "lock",
    view: 24.0,
    body: r#"<rect x="5" y="10" width="14" height="10" rx="2.5" stroke="currentColor" stroke-width="1.8" fill="none"/><path d="M8 10V7a4 4 0 0 1 8 0v3" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linecap="round"/>"#,
};

pub static ICON_DRIVE: Icon = Icon {
    name: "drive",
    view: 24.0,
    body: r#"<path d="M7.5 4h9l4.5 7.5v4.5a2 2 0 0 1-2 2h-14a2 2 0 0 1-2-2v-4.5z" stroke="currentColor" stroke-width="1.8" fill="none" stroke-linejoin="round"/><path d="M3 11.5h18" stroke="currentColor" stroke-width="1.8"/><circle cx="17" cy="15" r="1" fill="currentColor"/>"#,
};

pub static ICON_INFO: Icon = Icon {
    name: "info",
    view: 24.0,
    body: r#"<circle cx="12" cy="12" r="9" stroke="currentColor" stroke-width="1.8" fill="none"/><path d="M12 11v6M12 7.5v.2" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

pub static MARK: OnceLock<Pixels> = OnceLock::new();

pub fn tabira_mark_pixels() -> &'static Pixels {
    MARK.get_or_init(|| Pixels::from_rgba(128, 128, include_bytes!("../../assets/tobira_mark_128.rgba").to_vec()))
}

pub fn mark(size: f32) -> El {
    el().size(size, size).pixels(tabira_mark_pixels())
}

// ---------------------------------------------------------------------------
// Shared components
// ---------------------------------------------------------------------------

pub fn focus_ring(e: El, p: Palette, radius: f32) -> El {
    e.focus_ring(2.0, 2.0, p.accent).focus_ring_radius(radius)
}

pub fn interactive(
    e: El,
    p: Palette,
    radius: f32,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    focus_ring(
        e.focusable(true)
            .hover(p.text.alpha(0.06))
            .press(p.text.alpha(0.10))
            .on_press(on_press),
        p,
        radius,
    )
}

pub fn primary_button(
    key: impl Into<String>,
    label: impl Into<String>,
    enabled: bool,
    p: Palette,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let key: String = key.into();
    let label = label.into();
    let mut e = el()
        .key(key)
        .role("button")
        .label(label.clone())
        .h(50.0)
        .px(20.0)
        .center()
        .radius(14.0)
        .fill(if enabled { p.accent } else { p.raised })
        .border(1.0, if enabled { p.accent } else { p.hairline })
        .child(
            text(label)
                .font(LABEL_LARGE)
                .color(if enabled { p.on_accent } else { p.muted }),
        );
    if enabled {
        e = focus_ring(
            e.hover_fill(p.accent_pressed)
                .press_fill(p.accent_pressed)
                .on_press(on_press),
            p,
            14.0,
        );
    } else {
        e = e.disabled(true).aria_disabled(true);
    }
    e
}

pub fn secondary_button(
    key: impl Into<String>,
    label: impl Into<String>,
    enabled: bool,
    danger: bool,
    p: Palette,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let key: String = key.into();
    let label = label.into();
    let fg = if !enabled {
        p.muted
    } else if danger {
        p.danger
    } else {
        p.text
    };
    let fill = if danger { p.danger_soft } else { p.surface };
    let border = if danger && enabled { p.danger.alpha(0.55) } else { p.hairline };
    let mut e = el()
        .key(key)
        .role("button")
        .label(label.clone())
        .h(46.0)
        .px(16.0)
        .center()
        .radius(12.0)
        .fill(if enabled { fill } else { p.surface })
        .border(1.0, border)
        .child(text(label).font(LABEL_MEDIUM).color(fg));
    if enabled {
        e = focus_ring(
            e.hover(p.text.alpha(0.06))
                .press(p.text.alpha(0.10))
                .on_press(on_press),
            p,
            12.0,
        );
    } else {
        e = e.disabled(true).aria_disabled(true);
    }
    e
}

pub fn text_button(
    key: impl Into<String>,
    label: impl Into<String>,
    color: Color,
    enabled: bool,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let key: String = key.into();
    let label = label.into();
    let mut e = el()
        .key(key)
        .role("button")
        .label(label.clone())
        .px(8.0)
        .py(6.0)
        .radius(8.0)
        .child(text(label).font(LABEL_MEDIUM).color(if enabled { color } else { color.alpha(0.4) }));
    if enabled {
        e = e
            .focusable(true)
            .focus_ring(2.0, 2.0, color)
            .hover(color.alpha(0.08))
            .press(color.alpha(0.14))
            .on_press(on_press);
    } else {
        e = e.disabled(true).aria_disabled(true);
    }
    e
}

pub fn card(p: Palette, radius: f32) -> El {
    el()
        .fill(p.surface)
        .border(1.0, p.hairline)
        .radius(radius)
}

pub fn field(
    key: impl Into<String>,
    edit: &TextEdit,
    label: Option<&str>,
    placeholder: &str,
    p: Palette,
    invalid: bool,
    on_edit: impl for<'a> Fn(&'a mut State) -> &'a mut TextEdit + 'static,
) -> El {
    let key: String = key.into();
    let border = if invalid { p.danger } else { p.hairline };
    let input = text_input(edit, BODY_MEDIUM)
        .key(format!("{key}-input"))
        .label(label.unwrap_or(placeholder))
        .placeholder(placeholder.to_string(), p.muted)
        .color(p.text)
        .caret(p.accent, p.accent.alpha(0.28))
        .w_full()
        .h(46.0)
        .px(12.0)
        .align_y(Align::Center)
        .radius(12.0)
        .fill(Color::TRANSPARENT)
        .border(1.0, border)
        .focus_border(if invalid { p.danger } else { p.accent })
        .invalid(invalid)
        .on_edit(on_edit);
    if let Some(label) = label {
        col()
            .key(key.clone())
            .w_full()
            .gap(5.0)
            .child(text(label.to_string()).font(LABEL_SMALL).color(if invalid { p.danger } else { p.secondary }))
            .child(input)
    } else {
        input
    }
}

pub fn page_shell(p: Palette, top: El, body: El) -> El {
    el()
        .key("screen")
        .w_full()
        .h_full()
        .fill(p.canvas)
        .justify_center()
        .child(
            col()
                .key("page")
                .w_full()
                .max_w(560.0)
                .h_full()
                .child(top)
                .child(body),
        )
}

pub fn top_bar(p: Palette, title: &str, show_back: bool, show_settings: bool) -> El {
    let mut left = row().items_center().gap(4.0).grow(1.0);
    if show_back {
        left = left.child(
            interactive(
                el().key("back")
                    .role("button")
                    .label("Back")
                    .size(42.0, 42.0)
                    .center()
                    .radius(21.0)
                    .child(icon(&ICON_BACK, 22.0).color(p.secondary).mirror_in_rtl()),
                p,
                21.0,
                |s, tx| s.back(tx),
            )
            .key("back"),
        );
    }
    left = left.child(text(title.to_string()).font(TITLE_LARGE).color(p.text));
    let mut bar = row()
        .key("topbar")
        .w_full()
        .h(64.0)
        .px(14.0)
        .gap(8.0)
        .items_center()
        .child(left);
    if show_settings {
        bar = bar.child(
            el()
                .key("open-settings")
                .role("button")
                .label("Settings")
                .size(42.0, 42.0)
                .center()
                .radius(21.0)
                .focusable(true)
                .focus_ring(2.0, 2.0, p.accent)
                .hover(p.text.alpha(0.06))
                .press(p.text.alpha(0.10))
                .on_press(|s: &mut State, tx: &mut Tx| s.go(Route::Settings, tx))
                .child(icon(&ICON_SETTINGS, 22.0).color(p.secondary)),
        );
    }
    bar.pt(8.0)
}

pub fn scroll_body(p: Palette) -> El {
    let _ = p;
    col().key("body").grow(1.0).min_h(0.0).w_full()
}

pub fn section_label(label: &str, p: Palette) -> El {
    text(label.to_string())
        .font(SECTION_LABEL)
        .color(p.secondary)
        .pl(4.0)
}

pub fn made_by_footer(p: Palette) -> El {
    row()
        .w_full()
        .justify_center()
        .items_center()
        .pt(14.0)
        .pb(10.0)
        .dir(Direction::Ltr)
        .child(text("made by ").font(FOOTER_TEXT).color(p.muted))
        .child(text("mja.moe").font(LABEL_MEDIUM).color(p.accent))
}

pub fn empty_footer_space() -> El {
    el().w_full().h(1.0)
}

#[allow(dead_code)]
pub fn dialog_shell(
    s: &mut State,
    p: Palette,
    title: &str,
    body: Vec<El>,
    actions: El,
    on_close: fn(&mut State, &mut Tx),
) -> El {
    let trigger = s.dialog.as_ref().map(Dialog::trigger_key).unwrap_or_default();
    let close: fn(&mut State, &mut Tx) = |s, tx| s.close_dialog(tx);
    let _ = on_close;
    let mut d = col()
        .key("dialog")
        .role("dialog")
        .label(title.to_string())
        .w(420.0)
        .max_w_full()
        .padding(20.0)
        .gap(12.0)
        .radius(22.0)
        .fill(p.raised)
        .border(1.0, p.hairline)
        .shadow(12.0, 32.0, p.shadow)
        .modal_tx(true, close)
        .on_escape(|s: &mut State, tx: &mut Tx| s.close_dialog(tx))
        .focus_return(trigger)
        .child(text(title.to_string()).font(TITLE_LARGE).color(p.text));
    for child in body {
        d = d.child(child);
    }
    d.child(actions)
}

pub fn dialog_backdrop(dialog: El, p: Palette) -> El {
    el()
        .key("modal-backdrop")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(p.scrim)
        .child(dialog)
}

pub fn dialog_actions(children: Vec<El>) -> El {
    row().w_full().gap(8.0).justify_end().items_center().children(children)
}

pub fn dialog_error(p: Palette, message: &Option<String>) -> El {
    match message {
        Some(msg) => text(msg.clone())
            .w_full()
            .font(BODY_MEDIUM)
            .color(p.danger)
            .wrap(),
        None => el().h(0.0),
    }
}

pub fn snackbar(s: &State, p: Palette, safe: [f32; 4]) -> Option<El> {
    if !s.flash_visible() {
        return None;
    }
    let msg = s.flash.clone().unwrap_or_default();
    let bottom = safe[2] + if matches!(s.route, Route::Home) { 96.0 } else { 24.0 };
    Some(
        col()
            .key("toast-layer")
            .pin(Some(0.0), None, Some(0.0), Some(bottom))
            .w_full()
            .pl(18.0 + safe[3])
            .pr(18.0 + safe[1])
            .items_center()
            .child(
                el()
                    .key("snackbar")
                    .role("status")
                    .label(msg.clone())
                    .w_full()
                    .max_w(440.0)
                    .px(16.0)
                    .py(12.0)
                    .radius(14.0)
                    .fill(p.raised)
                    .border(1.0, p.hairline)
                    .shadow(8.0, 20.0, p.shadow)
                    .child(text(msg).font(BODY_MEDIUM).color(p.text).w_full().wrap()),
            ),
    )
}

// ---------------------------------------------------------------------------
// View dispatch
// ---------------------------------------------------------------------------

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let [top, right, bottom, left] = cx.safe_area();
    let safe = [top, right, bottom.max(cx.keyboard_inset()), left];
    let p = palette(s.prefs.oled_black);
    let language = crate::app::lang(s);
    let base = if s.locked {
        lock::view(s, p)
    } else {
        match &s.route {
            Route::Home => home::view(s, p),
            Route::AddAccount => add_account::view(s, p),
            Route::Settings => settings::view(s, p),
            Route::SettingsAccounts => settings::accounts_view(s, p),
            Route::Backup => backup::view(s, p),
            Route::Link { account_id } => link::view_link(s, p, account_id),
            Route::Enroll => link::view_enroll(s, p),
            Route::ScanSignIn => link::view_scan(s, p),
        }
    };
    let safe_area = col()
        .key("safe-area")
        .w_full()
        .h_full()
        .pt(safe[0])
        .pr(safe[1])
        .pb(safe[2])
        .pl(safe[3])
        .child(base);
    let direction = if language.is_rtl() { Direction::Rtl } else { Direction::Ltr };
    let mut root = el()
        .key("app")
        .w_full()
        .h_full()
        .fill(p.canvas)
        .dir(direction)
        .lang(language.code())
        .child(safe_area);
    if s.locked {
        return root;
    }
    if let Some(dialog) = &s.dialog {
        let d = dialog_view(s, p, dialog);
        root = root.child(dialog_backdrop(d, p));
    }
    if let Some(toast) = snackbar(s, p, safe) {
        root = root.child(toast);
    }
    root
}

fn dialog_view(s: &State, p: Palette, dialog: &Dialog) -> El {
    match dialog {
        Dialog::AddSheet => home::add_sheet(s, p),
        Dialog::Language => settings::language_dialog(s, p),
        Dialog::DeleteAccount { id } => settings::delete_dialog(s, p, id),
        Dialog::CopyKey { id } => settings::copy_key_dialog(s, p, id),
        Dialog::Transfer { id } => settings::transfer_dialog(s, p, id),
        Dialog::UnlinkAll => settings::unlink_dialog(s, p),
        Dialog::BackupCreate { replace_cloud } => backup::create_password_dialog(s, p, *replace_cloud),
        Dialog::BackupChange => backup::change_password_dialog(s, p),
        Dialog::BackupUnlock => backup::unlock_password_dialog(s, p),
        Dialog::BackupForget => backup::forget_dialog(s, p),
        Dialog::DriveDisconnect => backup::disconnect_dialog(s, p),
        Dialog::DriveReplace => backup::replace_cloud_dialog(s, p),
        Dialog::RestorePassword => backup::restore_password_dialog(s, p),
        Dialog::RestorePreview => backup::restore_preview_dialog(s, p),
        Dialog::QrSignIn => prompt::qr_dialog(s, p),
        Dialog::PushApproval => prompt::push_dialog(s, p),
        Dialog::ReplaceRiotMobile => link::replace_dialog(s, p),
        Dialog::AppLockEnable => lock::enable_dialog(s, p),
        Dialog::AppLockChange => lock::change_dialog(s, p),
        Dialog::AppLockDisable => lock::disable_dialog(s, p),
    }
}

