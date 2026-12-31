//! Settings, account management, language picker, and the small account dialogs.

use rune::{El, ScrollSpec, Tx, col, el, icon, row, text};

use crate::app::{self, Dialog, Route, State};
use crate::i18n::AppLang;
use crate::ui::{
    BODY_LARGE, BODY_MEDIUM, BODY_SMALL, ICON_ARROW, ICON_CHECK, LABEL_LARGE, LABEL_SMALL, Palette,
    TITLE_MEDIUM, TITLE_SMALL, dialog_actions, dialog_backdrop, dialog_error, dialog_shell, field,
    made_by_footer, mark, page_shell, secondary_button, text_button, top_bar,
};

pub fn view(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let top = top_bar(p, st.settings_title, true, false);
    let current_lang = app::lang(s);

    let mut body = col()
        .key("settings-body")
        .w_full()
        .gap(12.0)
        .px(18.0)
        .pb(28.0);

    // Preferences
    let mut prefs_card = col()
        .key("prefs-card")
        .w_full()
        .px(16.0)
        .radius(18.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(toggle_row(
            "toggle-push",
            st.push_approval,
            st.push_approval_sub,
            s.vault.push_enabled,
            p,
            |s| s.toggle_push(),
        ))
        .child(hairline(p))
        .child(toggle_row(
            "toggle-oled",
            st.oled_black,
            st.oled_black_sub,
            s.prefs.oled_black,
            p,
            |s| s.toggle_oled(),
        ));
    #[cfg(not(target_os = "android"))]
    {
        let subtitle = if s.login_item_status == Some(rune::LoginItemStatus::RequiresApproval) {
            st.launch_at_login_pending
        } else {
            st.launch_at_login_sub
        };
        prefs_card = prefs_card
            .child(hairline(p))
            .child(toggle_row(
                "toggle-launch-at-login",
                st.launch_at_login,
                subtitle,
                s.launch_at_login,
                p,
                |s| s.toggle_launch_at_login(),
            ));
    }
    prefs_card = prefs_card
        .child(hairline(p))
        .child(
            press_row("settings-language", p, |s, tx| {
                s.open_dialog(Dialog::Language, tx)
            })
            .role("button")
            .label(st.language_title)
            .py(14.0)
            .gap(10.0)
            .items_center()
            .child(text(st.language_title).font(BODY_LARGE).color(p.text).grow(1.0))
            .child(
                row()
                    .gap(8.0)
                    .items_center()
                    .child(language_flag(current_lang, p))
                    .child(
                        text(current_lang.native_name())
                            .font(BODY_MEDIUM)
                            .color(p.secondary),
                    ),
            )
            .child(icon(&ICON_ARROW, 18.0).color(p.muted).mirror_in_rtl()),
        );
    body = body
        .child(crate::ui::section_label(st.preferences_section, p))
        .child(prefs_card);

    // Accounts
    body = body.child(
        press_row("settings-accounts", p, |s, tx| {
            s.go(Route::SettingsAccounts, tx)
        })
        .role("button")
        .label(st.accounts_title)
        .padding(16.0)
        .gap(12.0)
        .items_center()
        .radius(18.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(
            col()
                .grow(1.0)
                .gap(2.0)
                .child(text(st.accounts_title).font(BODY_LARGE).color(p.text))
                .child(
                    text(st.accounts_count(s.vault.accounts.len() as i64))
                        .font(BODY_SMALL)
                        .color(p.muted),
                ),
        )
        .child(icon(&ICON_ARROW, 18.0).color(p.muted).mirror_in_rtl()),
    );

    // Backup
    body = body.child(
        press_row("settings-backup", p, |s, tx| s.go(Route::Backup, tx))
            .role("button")
            .label(st.backup_title)
            .padding(16.0)
            .gap(12.0)
            .items_center()
            .radius(18.0)
            .fill(p.surface)
            .border(1.0, p.hairline)
            .child(
                col()
                    .grow(1.0)
                    .gap(2.0)
                    .child(text(st.backup_title).font(BODY_LARGE).color(p.text))
                    .child(text(st.backup_subtitle).font(BODY_SMALL).color(p.muted).wrap()),
            )
            .child(icon(&ICON_ARROW, 18.0).color(p.muted).mirror_in_rtl()),
    );

    // App lock
    let lock_sub = match s.lock_mode {
        None => st.app_lock_sub_off,
        Some(crate::store::LockMode::Pin) => st.app_lock_sub_pin,
        Some(crate::store::LockMode::Password) => st.app_lock_sub_password,
    };
    let mut lock_card = col()
        .key("app-lock-card")
        .w_full()
        .px(16.0)
        .radius(18.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(
            press_row("settings-app-lock", p, |s, tx| {
                let dialog = if s.lock_mode.is_some() {
                    Dialog::AppLockChange
                } else {
                    Dialog::AppLockEnable
                };
                s.open_dialog(dialog, tx)
            })
            .role("button")
            .label(st.app_lock_title)
            .py(14.0)
            .gap(12.0)
            .items_center()
            .child(
                col()
                    .grow(1.0)
                    .gap(2.0)
                    .child(text(st.app_lock_title).font(BODY_LARGE).color(p.text))
                    .child(text(lock_sub).font(BODY_SMALL).color(p.muted).wrap()),
            )
            .child(icon(&ICON_ARROW, 18.0).color(p.muted).mirror_in_rtl()),
        );
    if s.lock_mode.is_some() {
        lock_card = lock_card.child(hairline(p)).child(
            press_row("settings-app-lock-disable", p, |s, tx| {
                s.open_dialog(Dialog::AppLockDisable, tx)
            })
            .role("button")
            .label(st.app_lock_disable_row)
            .py(14.0)
            .child(
                text(st.app_lock_disable_row)
                    .font(LABEL_LARGE)
                    .color(p.danger),
            ),
        );
    }
    body = body
        .child(crate::ui::section_label(st.app_lock_security_section, p).pt(4.0))
        .child(lock_card);

    // Danger zone
    let has_sessions = !s.vault.sessions.is_empty();
    let unlink = if has_sessions {
        press_row("settings-unlink-all", p, |s, tx| {
            s.open_dialog(Dialog::UnlinkAll, tx)
        })
        .role("button")
        .label(st.unlink_all)
        .py(14.0)
        .child(text(st.unlink_all).font(LABEL_LARGE).color(p.danger))
    } else {
        row()
            .key("settings-unlink-all")
            .role("button")
            .label(st.unlink_all)
            .disabled(true)
            .aria_disabled(true)
            .py(14.0)
            .child(text(st.unlink_all).font(LABEL_LARGE).color(p.muted))
    };

    body = body
        .child(crate::ui::section_label(st.danger_zone, p).pt(4.0))
        .child(
            col()
                .key("danger-card")
                .w_full()
                .px(16.0)
                .radius(18.0)
                .fill(p.surface)
                .border(1.0, p.hairline)
                .child(unlink),
        );

    // Privacy note and credits
    body = body.child(
        row()
            .key("privacy-footer")
            .w_full()
            .items_center()
            .gap(10.0)
            .pt(6.0)
            .child(mark(22.0))
            .child(
                text(st.privacy_footer)
                    .font(BODY_SMALL)
                    .color(p.muted)
                    .wrap()
                    .grow(1.0),
            ),
    );
    body = body.child(made_by_footer(p));

    let body = body.grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    page_shell(p, top, body)
}

fn hairline(p: Palette) -> El {
    el().w_full().h(1.0).fill(p.hairline)
}

fn press_row(
    key: impl Into<String>,
    p: Palette,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    el()
        .key(key.into())
        .w_full()
        .radius(0.0)
        .focusable(true)
        .focus_ring(2.0, 2.0, p.accent)
        .hover(p.text.alpha(0.06))
        .press(p.text.alpha(0.10))
        .on_press(on_press)
}

fn toggle_switch(on: bool, p: Palette) -> El {
    el()
        .size(38.0, 22.0)
        .radius(11.0)
        .fill(if on { p.accent } else { p.raised })
        .border(1.0, if on { p.accent } else { p.hairline })
        .child(
            el()
                .size(18.0, 18.0)
                .radius(9.0)
                .absolute(if on { 17.0 } else { 2.0 }, 2.0)
                .fill(if on { p.on_accent } else { p.secondary }),
        )
}

fn toggle_row(
    key: &'static str,
    title: &'static str,
    subtitle: &'static str,
    on: bool,
    p: Palette,
    flip: impl Fn(&mut State) + 'static,
) -> El {
    press_row(key, p, move |s, tx| {
        flip(s);
        tx.instant();
    })
    .role("switch")
    .label(title)
    .checked(on)
    .py(14.0)
    .gap(12.0)
    .items_center()
    .child(
        col()
            .grow(1.0)
            .gap(2.0)
            .child(text(title).font(BODY_LARGE).color(p.text))
            .child(text(subtitle).font(BODY_SMALL).color(p.muted).wrap()),
    )
    .child(toggle_switch(on, p))
}

// ---------------------------------------------------------------------------
// Accounts settings
// ---------------------------------------------------------------------------

pub fn accounts_view(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let top = top_bar(p, st.accounts_title, true, false);
    let mut body = col()
        .key("accounts-settings")
        .w_full()
        .gap(10.0)
        .px(18.0)
        .pb(28.0)
        .child(
            text(st.accounts_subtitle)
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .wrap()
                .px(2.0)
                .pb(4.0),
        );

    if s.vault.accounts.is_empty() {
        body = body.child(
            col()
                .key("no-accounts")
                .w_full()
                .padding(20.0)
                .center()
                .radius(16.0)
                .fill(p.surface)
                .border(1.0, p.hairline)
                .child(text(st.no_accounts).font(BODY_MEDIUM).color(p.secondary)),
        );
    } else {
        for account in &s.vault.accounts {
            body = body.child(account_item(s, p, account));
        }
    }
    body = body.child(made_by_footer(p));

    let body = body.grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    page_shell(p, top, body)
}

fn account_item(s: &State, p: Palette, account: &crate::core::vault::Account) -> El {
    let st = app::strings(s);
    let id = account.id.clone();
    let linked = s.vault.session(&id);
    let active = linked.is_some() && account.riot_mobile_active;
    let dot = if active {
        p.success
    } else if linked.is_some() {
        p.accent
    } else {
        p.muted
    };
    let sub = account
        .riot_id
        .clone()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| st.status_no_session.to_string());

    let copy_id = id.clone();
    let transfer_id = id.clone();
    let delete_id = id.clone();

    col()
        .key(format!("settings-account-{id}"))
        .w_full()
        .padding(14.0)
        .gap(6.0)
        .radius(16.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(el().size(7.0, 7.0).radius(3.5).fill(dot))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(1.0)
                        .child(
                            text(account.label.clone())
                                .font(TITLE_SMALL)
                                .color(p.text)
                                .truncate(),
                        )
                        .child(
                            text(sub)
                                .font(BODY_SMALL)
                                .color(p.muted)
                                .truncate(),
                        ),
                ),
        )
        .child(
            row()
                .w_full()
                .justify_end()
                .items_center()
                .gap(2.0)
                .child(text_button(
                    format!("acc-copy-key-{id}"),
                    st.copy_key_action,
                    p.accent,
                    true,
                    move |s, tx| {
                        s.open_dialog(Dialog::CopyKey { id: copy_id.clone() }, tx);
                    },
                ))
                .child(text_button(
                    format!("acc-transfer-{id}"),
                    st.transfer_action,
                    p.accent,
                    true,
                    move |s, tx| {
                        s.open_dialog(Dialog::Transfer { id: transfer_id.clone() }, tx);
                    },
                ))
                .child(text_button(
                    format!("acc-delete-{id}"),
                    st.delete,
                    p.danger,
                    true,
                    move |s, tx| {
                        s.open_dialog(Dialog::DeleteAccount { id: delete_id.clone() }, tx);
                    },
                )),
        )
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

fn simple_confirm_dialog(
    s: &State,
    p: Palette,
    title: String,
    body_text: String,
    confirm_label: &str,
    danger: bool,
    confirm_key: &'static str,
    on_confirm: fn(&mut State, &mut Tx),
) -> El {
    let trigger = s
        .dialog
        .as_ref()
        .map(Dialog::trigger_key)
        .unwrap_or_default();
    let cancel = text_button(
        "dialog-cancel",
        app::strings(s).cancel,
        p.secondary,
        true,
        |s, tx| s.close_dialog(tx),
    );
    let confirm = if danger {
        secondary_button(confirm_key, confirm_label, true, true, p, on_confirm)
    } else {
        text_button(confirm_key, confirm_label, p.accent, true, on_confirm)
    };
    let d = col()
        .key("dialog")
        .role("dialog")
        .label(title.clone())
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
        .child(text(title).font(crate::ui::TITLE_LARGE).color(p.text))
        .child(text(body_text).font(BODY_MEDIUM).color(p.secondary).wrap())
        .child(dialog_actions(vec![cancel, confirm]));
    dialog_backdrop(d, p)
}

pub fn unlink_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    simple_confirm_dialog(
        s,
        p,
        st.unlink_dialog_title.to_string(),
        st.unlink_dialog_text.to_string(),
        st.unlink_confirm,
        true,
        "dialog-confirm",
        |s, tx| s.unlink_all(tx),
    )
}

pub fn copy_key_dialog(s: &State, p: Palette, id: &str) -> El {
    let st = app::strings(s);
    let _ = id;
    let target = s.dialog.as_ref().and_then(|d| match d {
        Dialog::CopyKey { id } => Some(id.clone()),
        _ => None,
    });
    let Some(target) = target else {
        return el().key("dialog");
    };
    let id_for_confirm = target.clone();
    let trigger = s
        .dialog
        .as_ref()
        .map(Dialog::trigger_key)
        .unwrap_or_default();
    let d = col()
        .key("dialog")
        .role("dialog")
        .label(st.copy_key_dialog_title)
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
        .child(text(st.copy_key_dialog_title).font(crate::ui::TITLE_LARGE).color(p.text))
        .child(
            text(st.copy_key_dialog_text)
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .wrap(),
        )
        .child(dialog_actions(vec![
            text_button("dialog-cancel", st.cancel, p.secondary, true, |s, tx| {
                s.close_dialog(tx)
            }),
            text_button(
                "dialog-confirm",
                st.copy_key_confirm,
                p.accent,
                true,
                move |s, tx| s.copy_key(&id_for_confirm, tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn transfer_dialog(s: &State, p: Palette, _id: &str) -> El {
    let st = app::strings(s);
    let target = s.dialog.as_ref().and_then(|d| match d {
        Dialog::Transfer { id } => Some(id.clone()),
        _ => None,
    });
    let Some(target) = target else {
        return el().key("dialog");
    };
    let id_for_confirm = target.clone();
    let trigger = s
        .dialog
        .as_ref()
        .map(Dialog::trigger_key)
        .unwrap_or_default();
    let d = col()
        .key("dialog")
        .role("dialog")
        .label(st.transfer_dialog_title)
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
        .child(text(st.transfer_dialog_title).font(crate::ui::TITLE_LARGE).color(p.text))
        .child(
            text(st.transfer_dialog_text)
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .wrap(),
        )
        .child(dialog_actions(vec![
            text_button("dialog-cancel", st.cancel, p.secondary, true, |s, tx| {
                s.close_dialog(tx)
            }),
            text_button(
                "dialog-confirm",
                st.transfer_confirm,
                p.accent,
                true,
                move |s, tx| s.copy_transfer(&id_for_confirm, tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn delete_dialog(s: &State, p: Palette, _id: &str) -> El {
    let st = app::strings(s);
    let target = s.dialog.as_ref().and_then(|d| match d {
        Dialog::DeleteAccount { id } => Some(id.clone()),
        _ => None,
    });
    let Some(target) = target else {
        return el().key("dialog");
    };
    let account = s.vault.account(&target);
    let label = account.map(|a| a.label.clone()).unwrap_or_default();
    let title = st.delete_account_title(&label);
    let body_text = st.delete_account_text(&label);
    let placeholder = st.type_to_confirm(&label);
    let matches = s.dialog_delete_matches(&target);
    let id_for_confirm = target.clone();
    let trigger = s
        .dialog
        .as_ref()
        .map(Dialog::trigger_key)
        .unwrap_or_default();

    let d = col()
        .key("dialog")
        .role("dialog")
        .label(title.clone())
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
        .child(text(title).font(crate::ui::TITLE_LARGE).color(p.text))
        .child(text(body_text).font(BODY_MEDIUM).color(p.secondary).wrap())
        .child(field(
            "dialog-delete-input",
            &s.delete_input,
            None,
            &placeholder,
            p,
            !matches && !s.delete_input.text.is_empty(),
            |s: &mut State| &mut s.delete_input,
        ))
        .child(
            text(st.delete_confirm_hint)
                .font(LABEL_SMALL)
                .color(p.muted)
                .wrap(),
        )
        .child(dialog_actions(vec![
            text_button("dialog-cancel", st.cancel, p.secondary, true, |s, tx| {
                s.close_dialog(tx)
            }),
            secondary_button(
                "dialog-confirm",
                st.delete,
                matches,
                true,
                p,
                move |s, tx| s.delete_account(&id_for_confirm, tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

fn language_flag(lang: AppLang, p: Palette) -> El {
    el()
        .size(24.0, 16.0)
        .radius(2.0)
        .pixels(crate::i18n::flag_pixels(lang))
        .border(1.0, p.hairline)
}

pub fn language_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let current = app::lang(s);
    let query = s.lang_search.text.trim().to_lowercase();
    let trigger = s
        .dialog
        .as_ref()
        .map(Dialog::trigger_key)
        .unwrap_or_default();

    let mut list = col()
        .w_full()
        .gap(2.0)
        .max_h(320.0)
        .scroll(ScrollSpec::default());
    let mut shown = 0;
    for &lang in AppLang::ALL {
        let hay = format!("{} {} {}", lang.native_name(), lang.code(), lang.code().replace('_', "-")).to_lowercase();
        if !query.is_empty() && !hay.contains(&query) {
            continue;
        }
        shown += 1;
        let selected = lang == current;
        let on_press = move |s: &mut State, tx: &mut Tx| {
            s.set_language(lang);
            tx.instant();
            s.close_dialog(tx);
        };
        let mut row_child = row()
            .key(format!("lang-{}", lang.code()))
            .role("button")
            .label(lang.native_name())
            .w_full()
            .py(12.0)
            .px(10.0)
            .gap(10.0)
            .items_center()
            .radius(0.0)
            .focusable(true)
            .focus_ring(2.0, 2.0, p.accent)
            .hover(p.text.alpha(0.06))
            .press(p.text.alpha(0.10))
            .on_press(on_press)
            .child(language_flag(lang, p))
            .child(
                col()
                    .grow(1.0)
                    .gap(1.0)
                    .child(text(lang.native_name()).font(BODY_LARGE).color(p.text))
                    .child(
                        text(lang.code().replace('_', "-"))
                            .font(BODY_SMALL)
                            .color(p.muted),
                    ),
            );
        if selected {
            row_child = row_child.child(icon(&ICON_CHECK, 18.0).color(p.accent));
        }
        list = list.child(row_child);
    }
    if shown == 0 {
        list = list.child(
            text(st.language_no_results)
                .font(BODY_MEDIUM)
                .color(p.muted)
                .padding(14.0),
        );
    }

    let d = col()
        .key("dialog")
        .role("dialog")
        .label(st.language_title)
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
        .child(text(st.language_title).font(crate::ui::TITLE_LARGE).color(p.text))
        .child(field(
            "dialog-lang-search",
            &s.lang_search,
            None,
            st.language_search,
            p,
            false,
            |s: &mut State| &mut s.lang_search,
        ))
        .child(list)
        .child(
            row().w_full().justify_end().child(text_button(
                "dialog-cancel",
                st.cancel,
                p.secondary,
                true,
                |s, tx| s.close_dialog(tx),
            )),
        );
    dialog_backdrop(d, p)
}

#[allow(dead_code)]
fn _unused(p: Palette) {
    let _ = dialog_shell;
    let _ = TITLE_MEDIUM;
    let _ = dialog_error(p, &None);
}
