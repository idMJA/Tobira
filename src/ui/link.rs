//! Link / enroll / QR scan routes.
//!
//! On desktop, sign-in opens an isolated browser popup and captures the Riot session over the
//! DevTools protocol. The native Android host swaps in its WebView/scanner screens over the same
//! `Route` values before these views are reached.

use rune::{El, ScrollSpec, Tx, col, el, icon, row, text};

use crate::app::{self, DesktopLoginPhase, State};
use crate::ui::{
    BODY_LARGE, BODY_MEDIUM, ICON_LOCK, ICON_QR, LABEL_MEDIUM, Palette,
    dialog_actions, dialog_backdrop, made_by_footer, page_shell, primary_button,
    secondary_button, text_button, top_bar,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum LoginMode {
    Idle,
    Waiting,
    Busy,
    Failed,
}

fn login_copy(s: &State) -> (&'static str, String, LoginMode) {
    let st = app::strings(s);
    match &s.desktop_login {
        None => (
            st.browser_login_title,
            st.browser_login_body.to_string(),
            LoginMode::Idle,
        ),
        Some(d) => match &d.phase {
            DesktopLoginPhase::Waiting => (
                st.browser_login_title,
                st.browser_login_body.to_string(),
                LoginMode::Waiting,
            ),
            DesktopLoginPhase::Busy | DesktopLoginPhase::ReplaceRequired => (
                st.browser_login_busy_title,
                st.browser_login_busy_body.to_string(),
                LoginMode::Busy,
            ),
            DesktopLoginPhase::Failed(msg) => (
                st.browser_login_failed_title,
                msg.clone(),
                LoginMode::Failed,
            ),
        },
    }
}

fn browser_login_card(s: &State, p: Palette, enroll: bool) -> El {
    let st = app::strings(s);
    let (title, body, mode) = login_copy(s);
    let mut card = col()
        .key("desktop-login-card")
        .w_full()
        .padding(22.0)
        .gap(12.0)
        .center()
        .radius(20.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(
            el()
                .size(56.0, 56.0)
                .center()
                .radius(16.0)
                .fill(p.accent_soft)
                .child(icon(&ICON_LOCK, 26.0).color(p.accent)),
        )
        .child(
            text(title.to_string())
                .font(BODY_LARGE)
                .color(p.text)
                .align(rune::Align::Center)
                .wrap(),
        )
        .child(
            text(body)
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .align(rune::Align::Center)
                .wrap(),
        );
    let mut actions = row()
        .w_full()
        .justify_center()
        .gap(8.0)
        .flex_wrap()
        .pt(4.0);
    match mode {
        LoginMode::Idle => {
            actions = actions.child(
                primary_button(
                    "browser-login-open",
                    st.browser_login_open,
                    true,
                    p,
                    |s, tx| s.retry_desktop_login(tx),
                )
                .min_w(200.0),
            );
        }
        LoginMode::Waiting => {
            actions = actions.child(
                secondary_button(
                    "browser-login-cancel",
                    st.cancel,
                    true,
                    false,
                    p,
                    |s, tx| s.cancel_desktop_login_action(tx),
                )
                .min_w(150.0),
            );
        }
        LoginMode::Busy => {}
        LoginMode::Failed => {
            actions = actions
                .child(
                    primary_button(
                        "browser-login-retry",
                        st.retry,
                        true,
                        p,
                        |s, tx| s.retry_desktop_login(tx),
                    )
                    .min_w(160.0),
                )
                .child(
                    secondary_button(
                        "browser-login-cancel",
                        st.cancel,
                        true,
                        false,
                        p,
                        |s, tx| s.cancel_desktop_login_action(tx),
                    )
                    .min_w(140.0),
                );
        }
    }
    if mode != LoginMode::Busy {
        card = card.child(actions);
    }
    if enroll && mode != LoginMode::Busy {
        card = card.child(
            secondary_button(
                "link-use-manual",
                st.add_manual_button,
                true,
                false,
                p,
                |s, tx| {
                    s.add_name = rune::TextEdit::default();
                    s.add_secret = rune::TextEdit::default();
                    s.add_error = None;
                    s.go(app::Route::AddAccount, tx);
                },
            )
            .min_w(220.0),
        );
    }
    card
}

fn scan_card(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let busy = s.qr_import_busy;
    let mut card = col()
        .key("link-body-scan")
        .w_full()
        .padding(22.0)
        .gap(12.0)
        .center()
        .radius(20.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(
            el()
                .size(56.0, 56.0)
                .center()
                .radius(16.0)
                .fill(p.accent_soft)
                .child(icon(&ICON_QR, 26.0).color(p.accent)),
        )
        .child(
            text(st.scan_title_sign_in.to_string())
                .font(BODY_LARGE)
                .color(p.text)
                .align(rune::Align::Center)
                .wrap(),
        )
        .child(
            text(st.desktop_scan_hint.to_string())
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .align(rune::Align::Center)
                .wrap(),
        );
    if busy {
        card = card.child(
            text(st.desktop_scan_busy.to_string())
                .font(BODY_MEDIUM)
                .color(p.accent)
                .align(rune::Align::Center)
                .wrap(),
        );
    }
    if let Some(err) = &s.qr_import_error {
        card = card.child(
            text(err.clone())
                .font(BODY_MEDIUM)
                .color(p.danger)
                .align(rune::Align::Center)
                .wrap(),
        );
    }
    card.child(
        col()
            .key("scan-actions")
            .w_full()
            .gap(8.0)
            .pt(4.0)
            .child(
                primary_button(
                    "scan-paste-clipboard",
                    st.desktop_scan_paste_clipboard,
                    !busy,
                    p,
                    |s, tx| s.paste_qr_from_clipboard(tx),
                )
                .w_full(),
            )
            .child(
                secondary_button(
                    "scan-choose-file",
                    st.desktop_scan_choose_file,
                    !busy,
                    false,
                    p,
                    |s, tx| s.choose_qr_image(tx),
                )
                .w_full(),
            )
            .child(
                row().w_full().justify_center().pt(2.0).child(text_button(
                    "link-use-manual",
                    st.add_manual_button,
                    p.secondary,
                    true,
                    |s, tx| {
                        s.add_name = rune::TextEdit::default();
                        s.add_secret = rune::TextEdit::default();
                        s.add_error = None;
                        s.go(app::Route::AddAccount, tx);
                    },
                )),
            ),
    )
}

pub fn view_link(s: &State, p: Palette, account_id: &str) -> El {
    let st = app::strings(s);
    let title = st.link_title_existing;
    let top = top_bar(p, title, true, false);
    let account_label = s
        .vault
        .account(account_id)
        .map(|a| a.label.clone())
        .unwrap_or_default();
    let mut body = col()
        .key("link-body")
        .w_full()
        .gap(12.0)
        .px(18.0)
        .pb(28.0)
        .child(
            row()
                .key("link-account")
                .w_full()
                .px(14.0)
                .py(12.0)
                .gap(10.0)
                .items_center()
                .radius(14.0)
                .fill(p.surface)
                .border(1.0, p.hairline)
                .child(icon(&ICON_LOCK, 18.0).color(p.accent))
                .child(
                    text(account_label)
                        .font(LABEL_MEDIUM)
                        .color(p.secondary)
                        .truncate()
                        .grow(1.0),
                ),
        )
        .child(browser_login_card(s, p, false))
        .child(made_by_footer(p));
    body = body.grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    page_shell(p, top, body)
}

pub fn view_enroll(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let top = top_bar(p, st.link_title_enroll, true, false);
    let body = col()
        .key("enroll-body")
        .w_full()
        .gap(12.0)
        .px(18.0)
        .pb(28.0)
        .child(browser_login_card(s, p, true))
        .child(made_by_footer(p))
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    page_shell(p, top, body)
}

pub fn view_scan(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let top = top_bar(p, st.scan_title_sign_in, true, false);
    let body = col()
        .key("scan-body")
        .w_full()
        .gap(12.0)
        .px(18.0)
        .pb(28.0)
        .child(scan_card(s, p))
        .child(made_by_footer(p))
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    page_shell(p, top, body)
}

pub fn replace_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let trigger = s
        .dialog
        .as_ref()
        .map(app::Dialog::trigger_key)
        .unwrap_or_default();
    let d = col()
        .key("dialog")
        .role("dialog")
        .label(st.replace_riot_mobile_title)
        .w(420.0)
        .max_w_full()
        .padding(20.0)
        .gap(12.0)
        .radius(22.0)
        .fill(p.raised)
        .border(1.0, p.hairline)
        .shadow(12.0, 32.0, p.shadow)
        .modal_tx(true, |s: &mut State, tx: &mut Tx| s.close_dialog(tx))
        .on_escape(|s: &mut State, tx: &mut Tx| s.close_dialog(tx))
        .focus_return(trigger)
        .child(
            text(st.replace_riot_mobile_title)
                .font(crate::ui::TITLE_LARGE)
                .color(p.text),
        )
        .child(
            text(st.replace_riot_mobile_text)
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .wrap(),
        )
        .child(dialog_actions(vec![
            text_button("dialog-cancel", st.cancel, p.secondary, true, |s, tx| {
                s.close_dialog(tx)
            }),
            secondary_button(
                "dialog-confirm",
                st.replace_riot_mobile_confirm,
                true,
                false,
                p,
                |s, tx| s.replace_riot_mobile_confirm(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

