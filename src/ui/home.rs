//! Home: live TOTP account list, status, add-account sheet, and sign-in shortcuts.

use rune::{El, ScrollSpec, Tx, col, el, icon, row, text};

use crate::app::{self, Route, State};
use crate::core::totp;
use crate::i18n::Strings;
use crate::ui::{
    BODY_LARGE, BODY_MEDIUM, BODY_SMALL, CODE_HOME, ICON_ADD, ICON_ARROW, ICON_BOLT, ICON_CAMERA,
    ICON_QR, LABEL_MEDIUM, LABEL_SMALL, MONO_LABEL, Palette, TITLE_LARGE, TITLE_SMALL,
    dialog_backdrop, focus_ring, made_by_footer, mark, page_shell, palette, primary_button,
    secondary_button, text_button, top_bar,
};

fn strings(s: &State) -> Strings {
    app::strings(s)
}

pub fn view(s: &State, p: Palette) -> El {
    let st = strings(s);
    let top = top_bar(p, "Tobira", false, true);

    let attention = s
        .vault
        .accounts
        .iter()
        .filter(|a| s.vault.sessions.contains_key(&a.id) && !a.riot_mobile_active)
        .count();

    let mut list = col()
        .key("home-list")
        .w_full()
        .gap(10.0)
        .px(18.0)
        .pb(108.0);

    if attention > 0 {
        let msg = if attention == 1 {
            st.attention_one.to_string()
        } else {
            st.attention_many(attention as i64)
        };
        list = list.child(attention_notice(&msg, p));
    }

    list = list.child(qr_row(&st, p));

    let now = app::now_ms();
    let sec = now / 1000;
    let remaining = totp::seconds_remaining(sec);

    let mut header = row()
        .key("accounts-header")
        .w_full()
        .items_center()
        .pt(8.0)
        .px(2.0)
        .child(text(st.accounts_title).font(TITLE_SMALL).color(p.secondary).grow(1.0));
    if !s.vault.accounts.is_empty() {
        header = header.child(
            text(st.next_in(remaining))
                .font(MONO_LABEL)
                .color(p.muted),
        );
    }
    list = list.child(header);

    if s.vault.accounts.is_empty() {
        list = list.child(empty_vault(&st, p));
    } else {
        for account in &s.vault.accounts {
            list = list.child(account_row(s, p, account, sec, &st));
        }
    }

    list = list.child(made_by_footer(p));

    let body = list
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default());
    let screen = page_shell(p, top, body);

    let fab = focus_ring(
        el()
            .key("fab-add")
            .role("button")
            .label(st.add_account_cd)
            .size(58.0, 58.0)
            .center()
            .radius(29.0)
            .fill(p.accent)
            .shadow(6.0, 18.0, p.shadow)
            .hover_fill(p.accent_pressed)
            .press_fill(p.accent_pressed)
            .focusable(true)
            .on_press(|s: &mut State, tx: &mut Tx| s.open_dialog(app::Dialog::AddSheet, tx))
            .child(icon(&ICON_ADD, 26.0).color(p.on_accent)),
        p,
        29.0,
    );

    el()
        .key("home")
        .w_full()
        .h_full()
        .fill(p.canvas)
        .child(screen)
        .child(fab.pin(None, None, Some(24.0), Some(28.0)))
}

fn attention_notice(msg: &str, p: Palette) -> El {
    row()
        .key("attention-notice")
        .w_full()
        .min_h(44.0)
        .px(14.0)
        .gap(10.0)
        .items_center()
        .radius(12.0)
        .fill(p.accent_soft)
        .border(1.0, p.accent.alpha(0.28))
        .child(el().size(6.0, 6.0).radius(3.0).fill(p.accent))
        .child(
            text(msg.to_string())
                .font(LABEL_SMALL)
                .color(p.accent)
                .grow(1.0)
                .max_lines(1),
        )
}

fn qr_row(st: &Strings, p: Palette) -> El {
    let content = row()
        .key("qr-row")
        .w_full()
        .px(14.0)
        .py(12.0)
        .gap(12.0)
        .items_center()
        .radius(16.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .focusable(true)
        .focus_ring(2.0, 2.0, p.accent)
        .hover(p.text.alpha(0.05))
        .press(p.text.alpha(0.08))
        .on_press(|s: &mut State, tx: &mut Tx| {
            let st = app::strings(s);
            if s.vault.sessions.is_empty() {
                s.set_flash(st.flash_no_linked_session);
                tx.instant();
            } else {
                s.go(Route::ScanSignIn, tx);
            }
        })
        .child(
            el()
                .size(40.0, 40.0)
                .center()
                .radius(11.0)
                .fill(p.accent_soft)
                .child(icon(&ICON_QR, 21.0).color(p.accent)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(text(st.qr_sign_in_title).font(TITLE_SMALL).color(p.text).wrap())
                .child(text(st.qr_sign_in_subtitle).font(BODY_SMALL).color(p.secondary).wrap()),
        )
        .child(icon(&ICON_ARROW, 18.0).color(p.muted).mirror_in_rtl());
    content
}

fn empty_vault(st: &Strings, p: Palette) -> El {
    col()
        .key("empty-vault")
        .w_full()
        .padding(22.0)
        .gap(12.0)
        .items_center()
        .radius(20.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(mark(56.0))
        .child(
            text(st.empty_title)
                .font(TITLE_LARGE)
                .color(p.text)
                .center(),
        )
        .child(
            text(st.empty_body)
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .wrap()
                .center(),
        )
        .child(
            primary_button("empty-web-login", st.web_login_button, true, p, |s, tx| {
                s.go(Route::Enroll, tx)
            }),
        )
        .child(
            secondary_button(
                "empty-add-manual",
                st.add_manual_button,
                true,
                false,
                p,
                |s, tx| s.open_add_manual(tx),
            ),
        )
}

fn account_row(s: &State, p: Palette, account: &crate::core::vault::Account, sec: i64, st: &Strings) -> El {
    let id = account.id.clone();
    let linked = s.vault.session(&id).is_some();
    let revealed = s.revealed.contains(&id);

    let dot_color = if linked && account.riot_mobile_active {
        p.success
    } else if linked && !account.riot_mobile_active {
        p.accent
    } else {
        p.muted
    };

    let code_text = if revealed {
        totp::code(&account.secret, sec)
            .map(|c| totp::format_code(&c))
            .unwrap_or_else(|_| "------".into())
    } else {
        "••••••".to_string()
    };

    let id_reveal = id.clone();
    let id_copy = id.clone();
    let id_action = id.clone();
    let (action_label, action_enabled) = if s.activating.as_deref() == Some(id.as_str()) {
        (st.processing.to_string(), false)
    } else if linked && !account.riot_mobile_active {
        (st.activate_action.to_string(), true)
    } else if linked {
        (st.relink_action.to_string(), true)
    } else {
        (st.link_session_action.to_string(), true)
    };

    let sub = if let Some(riot_id) = account.riot_id.as_deref() {
        if riot_id != account.label {
            Some(riot_id.to_string())
        } else {
            None
        }
    } else {
        None
    };

    let mut left = col().grow(1.0).min_w(0.0).gap(2.0).child(
        row()
            .items_center()
            .gap(6.0)
            .child(
                text(account.label.clone())
                    .font(TITLE_SMALL)
                    .color(p.text)
                    .truncate()
                    .shrink(),
            )
            .child(el().size(6.0, 6.0).radius(3.0).fill(dot_color)),
    );
    if let Some(sub) = sub {
        left = left.child(
            text(sub)
                .font(BODY_SMALL)
                .color(p.muted)
                .truncate(),
        );
    }

    let code = text_button(
        format!("acc-code-{id}"),
        code_text,
        if revealed { p.accent } else { p.muted },
        true,
        move |s, tx| s.toggle_reveal(&id_reveal, tx),
    )
    .font(CODE_HOME);

    let copy = text_button(
        format!("acc-copy-code-{id}"),
        st.copy_action,
        p.secondary,
        true,
        move |s, tx| s.copy_code(&id_copy, tx),
    );

    let action = text_button(
        format!("acc-action-{id}"),
        action_label,
        p.accent,
        action_enabled,
        move |s, tx| s.home_action(&id_action, tx),
    );

    row()
        .key(format!("account-{id}"))
        .w_full()
        .h(68.0)
        .pl(16.0)
        .pr(8.0)
        .gap(6.0)
        .items_center()
        .radius(16.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(left)
        .child(
            col()
                .items_end()
                .gap(0.0)
                .child(
                    row()
                        .items_center()
                        .gap(0.0)
                        .child(code)
                        .child(copy),
                )
                .child(action),
        )
}

pub fn add_sheet(s: &State, p: Palette) -> El {
    let st = strings(s);
    let trigger = s
        .dialog
        .as_ref()
        .map(app::Dialog::trigger_key)
        .unwrap_or_else(|| "fab-add".into());
    let close: fn(&mut State, &mut Tx) = |s, tx| s.close_dialog(tx);
    let sheet = col()
        .key("add-sheet")
        .role("dialog")
        .label(st.add_account_title)
        .w(420.0)
        .padding(22.0)
        .gap(12.0)
        .radius(24.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .shadow(10.0, 28.0, p.shadow)
        .modal_tx(true, close)
        .on_escape(|s: &mut State, tx: &mut Tx| s.close_dialog(tx))
        .focus_return(trigger)
        .child(text(st.add_account_title).font(TITLE_LARGE).color(p.text))
        .child(
            text(st.add_account_helper)
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .wrap(),
        )
        .child(primary_button(
            "sheet-web-login",
            st.web_login_button,
            true,
            p,
            |s, tx| {
                s.close_dialog(tx);
                s.go(Route::Enroll, tx);
            },
        ))
        .child(secondary_button(
            "sheet-add-manual",
            st.add_manual_button,
            true,
            false,
            p,
            |s, tx| {
                s.close_dialog(tx);
                s.open_add_manual(tx);
            },
        ))
        .child(text_button(
            "sheet-cancel",
            st.cancel,
            p.secondary,
            true,
            |s, tx| s.close_dialog(tx),
        ));
    dialog_backdrop(sheet, p)
}

// Keep palette helper referenced for headless scenes that switch themes.
#[allow(dead_code)]
fn _palette(oled: bool) -> Palette {
    palette(oled)
}

#[allow(dead_code)]
fn _unused(p: Palette) {
    let _ = icon(&ICON_BOLT, 20.0).color(p.accent);
    let _ = icon(&ICON_CAMERA, 20.0).color(p.accent);
    let _ = BODY_LARGE;
    let _ = LABEL_MEDIUM;
    let _ = row().child(el());
}
