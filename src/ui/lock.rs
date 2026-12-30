//! Full-screen app lock and the PIN/password settings dialogs.

use rune::{Align, Color, El, EnterKeyHint, InputMode, TextEdit, Tx, col, el, row, text, text_input};

use crate::app::{self, Dialog, State};
use crate::i18n::Strings;
use crate::store::{LOCK_PIN_MAX_LENGTH, LOCK_SECRET_MAX_LENGTH, LockMode};
use crate::ui::{
    BODY_LARGE, BODY_MEDIUM, BODY_SMALL, LABEL_SMALL, Palette, TITLE_LARGE, TITLE_MEDIUM,
    dialog_actions, dialog_backdrop, dialog_error, focus_ring, mark, primary_button,
    secondary_button, text_button,
};

pub fn view(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let mode = s.lock_mode;
    let (hint, input_mode, max_len) = match mode {
        Some(LockMode::Pin) => (st.app_lock_enter_pin, InputMode::Numeric, LOCK_PIN_MAX_LENGTH),
        Some(LockMode::Password) => (
            st.app_lock_enter_password,
            InputMode::Text,
            LOCK_SECRET_MAX_LENGTH,
        ),
        None => (st.app_lock_damaged, InputMode::Text, LOCK_SECRET_MAX_LENGTH),
    };
    let mut card = col()
        .key("lock-card")
        .w_full()
        .max_w(400.0)
        .padding(24.0)
        .gap(14.0)
        .radius(24.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .shadow(12.0, 32.0, p.shadow)
        .child(mark(56.0))
        .child(text(st.app_lock_screen_title.to_string()).font(TITLE_LARGE).color(p.text))
        .child(
            text(hint.to_string())
                .font(BODY_MEDIUM)
                .color(if s.lock_invalid { p.danger } else { p.secondary })
                .wrap(),
        );

    if !s.lock_invalid && mode.is_some() {
        let placeholder = match mode {
            Some(LockMode::Pin) => "••••",
            Some(LockMode::Password) => "••••••••",
            None => "",
        };
        let invalid = s.lock_error.is_some();
        let input = text_input(&s.lock_input, BODY_LARGE)
            .key("lock-input")
            .label(hint.to_string())
            .placeholder(placeholder.to_string(), p.muted)
            .color(p.text)
            .caret(p.accent, p.accent.alpha(0.28))
            .w_full()
            .h(50.0)
            .px(14.0)
            .align_y(Align::Center)
            .radius(14.0)
            .fill(Color::TRANSPARENT)
            .border(1.0, if invalid { p.danger } else { p.hairline })
            .focus_border(if invalid { p.danger } else { p.accent })
            .invalid(invalid)
            .single_line()
            .max_len(max_len)
            .input_mode(input_mode)
            .enter_key_hint(EnterKeyHint::Done)
            .autofocus()
            .on_edit(|s: &mut State| &mut s.lock_input)
            .on_submit(|s: &mut State, tx: &mut Tx| s.unlock_submit(tx));
        card = card.child(input);
        if let Some(err) = &s.lock_error {
            card = card.child(text(err.clone()).font(BODY_MEDIUM).color(p.danger).wrap());
        }
        card = card.child(
            primary_button(
                "lock-unlock",
                st.app_lock_unlock,
                !s.lock_input.text.is_empty(),
                p,
                |s, tx| s.unlock_submit(tx),
            )
            .w_full(),
        );
    } else if let Some(err) = &s.lock_error {
        card = card.child(text(err.clone()).font(BODY_MEDIUM).color(p.danger).wrap());
    }

    card = card.child(
        text(st.app_lock_locked_note)
            .font(BODY_SMALL)
            .color(p.muted)
            .wrap(),
    );

    col()
        .key("lock-screen")
        .w_full()
        .h_full()
        .justify_center()
        .items_center()
        .px(24.0)
        .child(card)
}

fn base_dialog(s: &State, p: Palette, title: &str) -> El {
    let trigger = s
        .dialog
        .as_ref()
        .map(Dialog::trigger_key)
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
        .child(text(title.to_string()).font(TITLE_LARGE).color(p.text))
}

fn text_block(msg: &str, p: Palette) -> El {
    text(msg.to_string())
        .font(BODY_MEDIUM)
        .color(p.secondary)
        .wrap()
}

fn cancel_button(st: Strings, p: Palette) -> El {
    text_button("dialog-cancel", st.cancel, p.secondary, true, |s, tx| {
        s.close_dialog(tx)
    })
}

fn mode_chip(
    key: &'static str,
    label: &'static str,
    selected: bool,
    p: Palette,
    on_press: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let e = el()
        .key(key)
        .role("button")
        .label(label)
        .h(40.0)
        .px(14.0)
        .center()
        .radius(10.0)
        .fill(if selected { p.accent_soft } else { p.surface })
        .border(1.0, if selected { p.accent } else { p.hairline })
        .child(
            text(label)
                .font(crate::ui::LABEL_MEDIUM)
                .color(if selected { p.accent } else { p.secondary }),
        );
    focus_ring(
        e.focusable(true)
            .hover(p.text.alpha(0.06))
            .press(p.text.alpha(0.10))
            .on_press(on_press),
        p,
        10.0,
    )
}

fn mode_selector(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let pin = s.lock_new_mode == LockMode::Pin;
    row()
        .w_full()
        .gap(8.0)
        .child(mode_chip(
            "dialog-lock-pin-mode",
            st.app_lock_pin,
            pin,
            p,
            |s, tx| s.set_lock_dialog_mode(LockMode::Pin, tx),
        ))
        .child(mode_chip(
            "dialog-lock-password-mode",
            st.app_lock_password,
            !pin,
            p,
            |s, tx| s.set_lock_dialog_mode(LockMode::Password, tx),
        ))
}

fn secret_field(
    key: &str,
    edit: &TextEdit,
    label: &str,
    mode: Option<LockMode>,
    p: Palette,
    invalid: bool,
    on_edit: impl for<'a> Fn(&'a mut State) -> &'a mut TextEdit + 'static,
) -> El {
    let border = if invalid { p.danger } else { p.hairline };
    let mut input = text_input(edit, BODY_MEDIUM)
        .key(format!("{key}-input"))
        .label(label.to_string())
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
        .single_line()
        .on_edit(on_edit);
    input = match mode {
        Some(LockMode::Pin) => input
            .max_len(LOCK_PIN_MAX_LENGTH)
            .input_mode(InputMode::Numeric)
            .enter_key_hint(EnterKeyHint::Done),
        Some(LockMode::Password) => input
            .max_len(LOCK_SECRET_MAX_LENGTH)
            .enter_key_hint(EnterKeyHint::Done),
        None => input.max_len(LOCK_SECRET_MAX_LENGTH),
    };
    col()
        .key(key.to_string())
        .w_full()
        .gap(5.0)
        .child(
            text(label.to_string())
                .font(LABEL_SMALL)
                .color(if invalid { p.danger } else { p.secondary }),
        )
        .child(input)
}

fn new_secret_label(st: Strings, mode: LockMode) -> &'static str {
    match mode {
        LockMode::Pin => st.app_lock_new_pin,
        LockMode::Password => st.app_lock_new_password,
    }
}

pub fn enable_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let ready = !s.lock_new.text.is_empty() && !s.lock_confirm.text.is_empty();
    let d = base_dialog(s, p, st.app_lock_enable_title)
        .child(text_block(st.app_lock_enable_text, p))
        .child(mode_selector(s, p))
        .child(secret_field(
            "dialog-lock-new",
            &s.lock_new,
            new_secret_label(st, s.lock_new_mode),
            Some(s.lock_new_mode),
            p,
            s.dialog_error.is_some(),
            |s: &mut State| &mut s.lock_new,
        ))
        .child(secret_field(
            "dialog-lock-confirm",
            &s.lock_confirm,
            st.app_lock_confirm,
            Some(s.lock_new_mode),
            p,
            false,
            |s: &mut State| &mut s.lock_confirm,
        ))
        .child(dialog_error(p, &s.dialog_error))
        .child(dialog_actions(vec![
            cancel_button(st, p),
            text_button(
                "dialog-confirm",
                st.app_lock_save,
                p.accent,
                ready,
                |s, tx| s.enable_app_lock(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn change_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let ready = !s.lock_current.text.is_empty()
        && !s.lock_new.text.is_empty()
        && !s.lock_confirm.text.is_empty();
    let d = base_dialog(s, p, st.app_lock_change_title)
        .child(text_block(st.app_lock_change_text, p))
        .child(secret_field(
            "dialog-lock-current",
            &s.lock_current,
            st.app_lock_current,
            s.lock_mode,
            p,
            false,
            |s: &mut State| &mut s.lock_current,
        ))
        .child(mode_selector(s, p))
        .child(secret_field(
            "dialog-lock-new",
            &s.lock_new,
            new_secret_label(st, s.lock_new_mode),
            Some(s.lock_new_mode),
            p,
            s.dialog_error.is_some(),
            |s: &mut State| &mut s.lock_new,
        ))
        .child(secret_field(
            "dialog-lock-confirm",
            &s.lock_confirm,
            st.app_lock_confirm,
            Some(s.lock_new_mode),
            p,
            false,
            |s: &mut State| &mut s.lock_confirm,
        ))
        .child(dialog_error(p, &s.dialog_error))
        .child(dialog_actions(vec![
            cancel_button(st, p),
            text_button(
                "dialog-confirm",
                st.app_lock_save_change,
                p.accent,
                ready,
                |s, tx| s.change_app_lock(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn disable_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let ready = !s.lock_current.text.is_empty();
    let d = base_dialog(s, p, st.app_lock_disable_title)
        .child(text_block(st.app_lock_disable_text, p))
        .child(secret_field(
            "dialog-lock-current",
            &s.lock_current,
            st.app_lock_current,
            s.lock_mode,
            p,
            s.dialog_error.is_some(),
            |s: &mut State| &mut s.lock_current,
        ))
        .child(dialog_error(p, &s.dialog_error))
        .child(dialog_actions(vec![
            cancel_button(st, p),
            secondary_button(
                "dialog-confirm",
                st.app_lock_disable_confirm,
                ready,
                true,
                p,
                |s, tx| s.disable_app_lock(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}
