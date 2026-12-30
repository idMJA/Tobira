//! Backup screen: Google Drive card (native host pending), password state, and local file.

use rune::{El, ScrollSpec, Tx, col, row, text};

use crate::app::{self, Dialog, State};
use crate::store::BackupKeyState;
use crate::ui::{
    BODY_MEDIUM, BODY_SMALL, Palette, TITLE_SMALL,
    dialog_actions, dialog_backdrop, dialog_error, field, made_by_footer, mark, page_shell,
    primary_button, secondary_button, text_button, top_bar,
};

pub fn view(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let top = top_bar(p, st.backup_title, true, false);
    let key_state = s.key_state();

    let mut body = col()
        .key("backup-body")
        .w_full()
        .gap(12.0)
        .px(18.0)
        .pb(28.0)
        .child(
            text(st.backup_subtitle)
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .wrap()
                .px(2.0)
                .pb(2.0),
        );

    // Google Drive section.
    body = body
        .child(crate::ui::section_label(st.backup_drive_section, p))
        .child(drive_card(s, p, &st));

    // Password section.
    let (pw_title, pw_color) = match key_state {
        BackupKeyState::None => (st.backup_password_none, p.text),
        BackupKeyState::Saved => (st.backup_password_saved, p.text),
        BackupKeyState::Locked => (st.backup_password_locked, p.accent),
    };
    let pw_card = col()
        .key("password-card")
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .radius(18.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(text(pw_title).font(TITLE_SMALL).color(pw_color))
        .child(
            text(st.backup_password_note)
                .font(BODY_SMALL)
                .color(p.muted)
                .wrap(),
        )
        .child(
            row()
                .w_full()
                .pt(6.0)
                .gap(8.0)
                .flex_wrap()
                .items_center()
                .children(password_actions(key_state, &st, p)),
        );
    body = body
        .child(crate::ui::section_label(st.backup_password_section, p).pt(4.0))
        .child(pw_card);

    // Local file section.
    let local_status = if s.backup_meta.local_backup_at > 0 {
        st.backup_local_last_backup(&app::format_time(s.backup_meta.local_backup_at))
    } else {
        st.backup_local_never.to_string()
    };
    let mut local_card = col()
        .key("local-card")
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .radius(18.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(text(local_status).font(TITLE_SMALL).color(p.text))
        .child(
            text(st.backup_local_note)
                .font(BODY_SMALL)
                .color(p.muted)
                .wrap(),
        );
    if key_state != BackupKeyState::Saved {
        local_card = local_card.child(
            text(st.backup_sync_no_key)
                .font(BODY_SMALL)
                .color(p.accent)
                .wrap(),
        );
    }
    let backup_enabled = key_state == BackupKeyState::Saved;
    local_card = local_card.child(
        row()
            .w_full()
            .pt(6.0)
            .gap(8.0)
            .flex_wrap()
            .items_center()
            .child(
                secondary_button(
                    "backup-local-save",
                    st.backup_local_backup_now,
                    backup_enabled,
                    false,
                    p,
                    |s, tx| s.backup_now(tx),
                )
                .grow(1.0),
            )
            .child(
                secondary_button(
                    "backup-local-restore",
                    st.backup_local_restore_now,
                    true,
                    false,
                    p,
                    |s, tx| s.begin_restore_local(tx),
                )
                .grow(1.0),
            ),
    );

    body = body
        .child(crate::ui::section_label(st.backup_local_section, p).pt(4.0))
        .child(local_card)
        .child(
            row()
                .key("privacy-footer")
                .w_full()
                .items_center()
                .gap(10.0)
                .pt(10.0)
                .child(mark(22.0))
                .child(
                    text(st.privacy_footer)
                        .font(BODY_SMALL)
                        .color(p.muted)
                        .wrap()
                        .grow(1.0),
                ),
        )
        .child(made_by_footer(p));

    let body = body.grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    page_shell(p, top, body)
}

fn drive_card(s: &State, p: Palette, st: &crate::i18n::Strings) -> El {
    let connected = s.backup_meta.drive_connected;
    let title = if !connected {
        st.backup_drive_not_connected.to_string()
    } else if let Some(email) = s
        .backup_meta
        .drive_email
        .as_deref()
        .filter(|e| !e.trim().is_empty())
    {
        st.backup_drive_connected_as(email)
    } else {
        st.backup_drive_connected.to_string()
    };
    let mut card = col()
        .key("drive-card")
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .radius(18.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(text(title).font(TITLE_SMALL).color(p.text));
    let syncing = s.drive_syncing
        || s.drive_job_active == Some(crate::app::DriveJobKind::Sync);
    if connected {
        let sub = if syncing {
            st.backup_drive_syncing.to_string()
        } else if s.backup_meta.last_sync_at > 0 {
            st.backup_last_sync(&app::format_time(s.backup_meta.last_sync_at))
        } else {
            st.backup_drive_never_synced.to_string()
        };
        card = card.child(text(sub).font(BODY_SMALL).color(p.muted));
    }
    if let Some(kind) = s.drive_error {
        card = card.child(
            text(app::sync_error_message(kind, st))
                .font(BODY_SMALL)
                .color(p.danger)
                .wrap(),
        );
    }
    if connected && s.key_state() == BackupKeyState::None {
        card = card.child(
            text(st.backup_drive_need_password)
                .font(BODY_SMALL)
                .color(p.accent)
                .wrap(),
        );
    }
    let busy = s.drive_busy();
    let mut actions = row().w_full().pt(6.0).gap(8.0).flex_wrap().items_center();
    if !connected {
        actions = actions.child(primary_button(
            "backup-drive-connect",
            st.backup_drive_connect,
            !busy,
            p,
            |s, tx| s.connect_drive(tx),
        ));
    } else {
        let sync_label = if syncing {
            st.backup_drive_syncing
        } else {
            st.backup_drive_sync_now
        };
        actions = actions
            .child(primary_button(
                "backup-drive-sync",
                sync_label,
                !busy && s.key_state() == BackupKeyState::Saved,
                p,
                |s, tx| s.sync_drive(tx, true),
            ))
            .child(secondary_button(
                "backup-drive-restore",
                st.backup_drive_restore,
                !busy,
                false,
                p,
                |s, tx| s.restore_from_drive(tx),
            ));
        if s.can_replace_cloud && s.key_state() == BackupKeyState::Saved {
            actions = actions.child(secondary_button(
                "backup-drive-replace",
                st.backup_drive_replace_cloud,
                !busy,
                false,
                p,
                |s, tx| s.open_dialog(Dialog::DriveReplace, tx),
            ));
        }
        actions = actions.child(secondary_button(
            "backup-drive-disconnect",
            st.backup_drive_disconnect,
            !busy,
            true,
            p,
            |s, tx| s.open_dialog(Dialog::DriveDisconnect, tx),
        ));
    }
    card.child(actions)
}

fn password_actions(
    state: BackupKeyState,
    st: &crate::i18n::Strings,
    p: Palette,
) -> Vec<El> {
    match state {
        BackupKeyState::None => vec![
            primary_button(
                "backup-password-primary",
                st.backup_set_password,
                true,
                p,
                |s, tx| s.open_dialog(Dialog::BackupCreate { replace_cloud: false }, tx),
            )
            .grow(1.0),
        ],
        BackupKeyState::Saved => vec![
            secondary_button(
                "backup-password-primary",
                st.backup_change_password,
                true,
                false,
                p,
                |s, tx| s.open_dialog(Dialog::BackupChange, tx),
            )
            .grow(1.0),
            secondary_button(
                "backup-password-forget",
                st.backup_forget_password,
                true,
                true,
                p,
                |s, tx| s.open_dialog(Dialog::BackupForget, tx),
            )
            .grow(1.0),
        ],
        BackupKeyState::Locked => vec![
            primary_button(
                "backup-password-primary",
                st.backup_unlock_password,
                true,
                p,
                |s, tx| s.open_dialog(Dialog::BackupUnlock, tx),
            )
            .grow(1.0),
            secondary_button(
                "backup-password-set-new",
                st.backup_set_new_password,
                true,
                false,
                p,
                |s, tx| s.open_dialog(Dialog::BackupCreate { replace_cloud: true }, tx),
            )
            .grow(1.0),
        ],
    }
}

// ---------------------------------------------------------------------------
// Dialogs
// ---------------------------------------------------------------------------

fn base_dialog(s: &State, p: Palette, title: &str) -> El {
    let trigger = s
        .dialog
        .as_ref()
        .map(app::Dialog::trigger_key)
        .unwrap_or_default();
    col()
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
        .modal_tx(true, |s: &mut State, tx: &mut Tx| s.close_dialog(tx))
        .on_escape(|s: &mut State, tx: &mut Tx| s.close_dialog(tx))
        .focus_return(trigger)
        .child(text(title.to_string()).font(crate::ui::TITLE_LARGE).color(p.text))
}

fn cancel_button(label: &'static str, p: Palette) -> El {
    text_button("dialog-cancel", label, p.secondary, true, |s, tx| {
        s.close_dialog(tx)
    })
}

fn confirm_text_button(
    key: &'static str,
    label: impl Into<String>,
    enabled: bool,
    p: Palette,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    text_button(key, label, p.accent, enabled, on_press)
}

fn text_block(msg: &str, p: Palette) -> El {
    text(msg.to_string())
        .font(BODY_MEDIUM)
        .color(p.secondary)
        .wrap()
}

pub fn create_password_dialog(s: &State, p: Palette, replace_cloud: bool) -> El {
    let st = app::strings(s);
    let locked = s.key_state() == BackupKeyState::Locked;
    let body = if locked || replace_cloud {
        st.backup_create_password_replace_text
    } else {
        st.backup_create_password_text
    };
    let ready = !s.pw_new.text.is_empty() && !s.pw_confirm.text.is_empty();
    let d = base_dialog(s, p, st.backup_create_password_title)
        .child(text_block(body, p))
        .child(field(
            "dialog-pw-new",
            &s.pw_new,
            Some(st.backup_password_new),
            "",
            p,
            false,
            |s: &mut State| &mut s.pw_new,
        ))
        .child(field(
            "dialog-pw-confirm",
            &s.pw_confirm,
            Some(st.backup_password_confirm),
            "",
            p,
            false,
            |s: &mut State| &mut s.pw_confirm,
        ))
        .child(dialog_error(p, &s.dialog_error))
        .child(dialog_actions(vec![
            cancel_button(st.cancel, p),
            confirm_text_button(
                "dialog-confirm",
                st.backup_password_save,
                ready,
                p,
                move |s, tx| s.create_password(tx, locked),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn change_password_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let ready = !s.pw_current.text.is_empty()
        && !s.pw_new.text.is_empty()
        && !s.pw_confirm.text.is_empty();
    let d = base_dialog(s, p, st.backup_change_password_title)
        .child(text_block(st.backup_change_password_text, p))
        .child(field(
            "dialog-pw-current",
            &s.pw_current,
            Some(st.backup_password_current),
            "",
            p,
            false,
            |s: &mut State| &mut s.pw_current,
        ))
        .child(field(
            "dialog-pw-new",
            &s.pw_new,
            Some(st.backup_password_new),
            "",
            p,
            false,
            |s: &mut State| &mut s.pw_new,
        ))
        .child(field(
            "dialog-pw-confirm",
            &s.pw_confirm,
            Some(st.backup_password_confirm),
            "",
            p,
            false,
            |s: &mut State| &mut s.pw_confirm,
        ))
        .child(dialog_error(p, &s.dialog_error))
        .child(dialog_actions(vec![
            cancel_button(st.cancel, p),
            confirm_text_button(
                "dialog-confirm",
                st.backup_password_save_new,
                ready,
                p,
                |s, tx| s.change_password(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn unlock_password_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let ready = !s.pw_current.text.is_empty();
    let d = base_dialog(s, p, st.backup_unlock_title)
        .child(text_block(st.backup_unlock_text, p))
        .child(field(
            "dialog-pw-current",
            &s.pw_current,
            Some(st.backup_password_current),
            "",
            p,
            false,
            |s: &mut State| &mut s.pw_current,
        ))
        .child(dialog_error(p, &s.dialog_error))
        .child(dialog_actions(vec![
            cancel_button(st.cancel, p),
            confirm_text_button(
                "dialog-confirm",
                st.backup_restore_password_confirm,
                ready,
                p,
                |s, tx| s.unlock_password(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn forget_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let d = base_dialog(s, p, st.backup_forget_title)
        .child(text_block(st.backup_forget_text, p))
        .child(dialog_actions(vec![
            cancel_button(st.cancel, p),
            secondary_button(
                "dialog-confirm",
                st.backup_forget_confirm,
                true,
                true,
                p,
                |s, tx| s.forget_password(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn disconnect_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let d = base_dialog(s, p, st.backup_drive_disconnect_title)
        .child(text_block(st.backup_drive_disconnect_text, p))
        .child(dialog_actions(vec![
            cancel_button(st.cancel, p),
            secondary_button(
                "dialog-confirm",
                st.backup_drive_disconnect_confirm,
                true,
                true,
                p,
                |s, tx| s.disconnect_drive(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn replace_cloud_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let d = base_dialog(s, p, st.backup_drive_replace_title)
        .child(text_block(st.backup_drive_replace_text, p))
        .child(dialog_actions(vec![
            cancel_button(st.cancel, p),
            secondary_button(
                "dialog-confirm",
                st.backup_drive_replace_cloud,
                true,
                true,
                p,
                |s, tx| s.replace_cloud(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn restore_password_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let ready = !s.pw_new.text.is_empty();
    let d = base_dialog(s, p, st.backup_restore_password_title)
        .child(text_block(st.backup_restore_password_text, p))
        .child(field(
            "dialog-pw-new",
            &s.pw_new,
            Some(st.backup_password_current),
            "",
            p,
            false,
            |s: &mut State| &mut s.pw_new,
        ))
        .child(dialog_error(p, &s.dialog_error))
        .child(dialog_actions(vec![
            cancel_button(st.cancel, p),
            confirm_text_button(
                "dialog-confirm",
                st.backup_restore_password_confirm,
                ready,
                p,
                |s, tx| s.restore_password_submit(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn restore_preview_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let Some(summary) = &s.restore_summary else {
        return dialog_backdrop(base_dialog(s, p, st.backup_restore_preview_title), p);
    };
    let has_local = summary.local_accounts > 0;
    let preview = st.backup_restore_preview_text(
        summary.backup_accounts as i64,
        summary.backup_linked as i64,
        &app::format_time(summary.created_at),
    );
    let mut d = base_dialog(s, p, st.backup_restore_preview_title).child(text_block(&preview, p));
    if !summary.labels.is_empty() {
        d = d.child(
            text(summary.labels.join(", "))
                .font(BODY_SMALL)
                .color(p.text)
                .wrap(),
        );
    }
    if has_local {
        d = d.child(
            text(st.backup_restore_on_device(summary.local_accounts as i64))
                .font(BODY_SMALL)
                .color(p.secondary)
                .wrap(),
        );
        if summary.duplicates > 0 {
            d = d.child(
                text(st.backup_restore_duplicates(summary.duplicates as i64))
                    .font(BODY_SMALL)
                    .color(p.accent)
                    .wrap(),
            );
        } else if summary.new_accounts > 0 {
            d = d.child(
                text(st.backup_restore_adds(summary.new_accounts as i64))
                    .font(BODY_SMALL)
                    .color(p.muted)
                    .wrap(),
            );
        }
    }

    let cancel = text_button("dialog-cancel", st.cancel, p.secondary, true, |s, tx| {
        s.close_dialog(tx)
    });
    let confirm = if has_local {
        col()
            .items_end()
            .gap(2.0)
            .child(text_button(
                "dialog-merge",
                st.backup_restore_merge,
                p.accent,
                true,
                |s, tx| s.restore_apply(crate::core::backup::RestoreMode::Merge, tx),
            ))
            .child(text_button(
                "dialog-replace",
                st.backup_restore_replace,
                p.danger,
                true,
                |s, tx| s.restore_apply(crate::core::backup::RestoreMode::Replace, tx),
            ))
    } else {
        text_button(
            "dialog-confirm",
            st.backup_restore_confirm,
            p.accent,
            true,
            |s, tx| s.restore_apply(crate::core::backup::RestoreMode::Replace, tx),
        )
    };
    d = d.child(
        row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(8.0)
            .child(cancel)
            .child(confirm),
    );
    dialog_backdrop(d, p)
}

