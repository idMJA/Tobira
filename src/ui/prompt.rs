//! Authentication prompts opened by external requests: QR sign-in approval and push approval.

use rune::{El, Tx, col, el, row, text};

use crate::app::{self, State};
use crate::core::push;
use crate::i18n::AppLang;
use crate::ui::{
    BODY_MEDIUM, BODY_SMALL, LABEL_LARGE, Palette, TITLE_MEDIUM, dialog_actions, dialog_backdrop,
    text_button,
};

fn prompt_shell(s: &State, p: Palette, title: &str, busy: bool) -> El {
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
        .modal_tx(true, move |s: &mut State, tx: &mut Tx| {
            if !busy {
                s.close_dialog(tx);
            }
        })
        .on_escape(move |s: &mut State, tx: &mut Tx| {
            if !busy {
                s.close_dialog(tx);
            }
        })
        .focus_return(trigger)
        .child(text(title.to_string()).font(crate::ui::TITLE_LARGE).color(p.text))
}

fn format_qr_time(ms: i64, lang: AppLang) -> String {
    let t = rune::LocalTime::at(ms);
    let months = match lang {
        AppLang::EnUs => [
            "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
        ],
        AppLang::IdId => [
            "Jan", "Feb", "Mar", "Apr", "Mei", "Jun", "Jul", "Agu", "Sep", "Okt", "Nov", "Des",
        ],
    };
    let month = months
        .get(t.month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("");
    format!("{} {} {:02}:{:02}", t.day, month, t.hour, t.minute)
}

fn radio_dot(selected: bool, p: Palette) -> El {
    let mut dot = el()
        .size(18.0, 18.0)
        .radius(9.0)
        .border(2.0, if selected { p.accent } else { p.muted })
        .center();
    if selected {
        dot = dot.child(el().size(8.0, 8.0).radius(4.0).fill(p.accent));
    }
    dot
}

pub fn qr_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let lang = app::lang(s);
    let linked: Vec<String> = s
        .vault
        .accounts
        .iter()
        .filter(|a| s.vault.sessions.contains_key(&a.id))
        .map(|a| a.id.clone())
        .collect();
    let busy = s.qr_approve_busy;

    let mut body = col()
        .key("qr-dialog-body")
        .w_full()
        .gap(8.0)
        .child(
            text(st.qr_dialog_intro)
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .wrap(),
        );

    if linked.is_empty() {
        body = body.child(
            text(st.qr_no_linked)
                .font(BODY_MEDIUM)
                .color(p.danger)
                .wrap(),
        );
    } else if s.qr_info_loading {
        body = body.child(
            row()
                .key("qr-info-loading")
                .items_center()
                .gap(10.0)
                .child(el().size(10.0, 10.0).radius(5.0).fill(p.accent))
                .child(
                    text(st.qr_loading)
                        .font(BODY_MEDIUM)
                        .color(p.secondary),
                ),
        );
    } else if let Some(info) = &s.qr_info {
        let location = match (info.lat, info.lon) {
            (Some(lat), Some(lon)) => s
                .qr_place
                .as_deref()
                .map(|place| st.qr_location_place(place))
                .unwrap_or_else(|| st.qr_location(lat, lon)),
            _ => st.qr_location_unavailable.to_string(),
        };
        let mut details = location;
        if let Some(ts) = info.timestamp_ms
            && ts > 0
        {
            let ms = if ts < 10_000_000_000 { ts * 1000 } else { ts };
            details.push('\n');
            details.push_str(st.qr_request_time);
            details.push_str(&format_qr_time(ms, lang));
        }
        body = body.child(
            text(details)
                .font(BODY_MEDIUM)
                .color(p.text)
                .wrap(),
        );
    } else if let Some(err) = &s.qr_info_error {
        body = body.child(
            text(err.clone())
                .font(BODY_SMALL)
                .color(p.danger)
                .wrap(),
        );
    }

    if linked.len() > 1 {
        body = body.child(
            text(st.qr_use_account)
                .font(LABEL_LARGE)
                .color(p.text)
                .pt(4.0),
        );
        for id in &linked {
            let selected = s.qr_selected.as_deref() == Some(id.as_str());
            let label = s
                .vault
                .account(id)
                .map(|a| a.riot_id.clone().filter(|v| !v.is_empty()).unwrap_or_else(|| a.label.clone()))
                .unwrap_or_default();
            let mut item = row()
                .key(format!("qr-account-{id}"))
                .role("radio")
                .label(label.clone())
                .checked(selected)
                .w_full()
                .items_center()
                .gap(10.0)
                .py(6.0)
                .px(6.0)
                .radius(0.0)
                .child(radio_dot(selected, p))
                .child(text(label).font(BODY_MEDIUM).color(p.text).grow(1.0));
            if !busy {
                let account_id = id.clone();
                item = item
                    .focusable(true)
                    .focus_ring(2.0, 2.0, p.accent)
                    .hover(p.text.alpha(0.06))
                    .press(p.text.alpha(0.10))
                    .on_press(move |s: &mut State, tx: &mut Tx| {
                        s.qr_select_account(&account_id, tx);
                    });
            } else {
                item = item.disabled(true).aria_disabled(true);
            }
            body = body.child(item);
        }
    } else if linked.len() == 1 {
        let id = &linked[0];
        let label = s
            .vault
            .account(id)
            .map(|a| a.riot_id.clone().filter(|v| !v.is_empty()).unwrap_or_else(|| a.label.clone()))
            .unwrap_or_default();
        body = body.child(
            text(st.qr_account(&label))
                .font(BODY_MEDIUM)
                .color(p.text)
                .wrap(),
        );
    }

    if let Some(err) = &s.qr_approve_error {
        body = body.child(
            text(err.clone())
                .font(BODY_SMALL)
                .color(p.danger)
                .wrap(),
        );
    }

    let can_approve = !busy && !linked.is_empty() && s.qr_selected.is_some();
    let d = prompt_shell(s, p, st.qr_dialog_title, busy)
        .child(body)
        .child(dialog_actions(vec![
            text_button("dialog-deny", st.deny, p.secondary, !busy, |s, tx| {
                s.close_dialog(tx)
            }),
            text_button(
                "dialog-allow",
                if busy { st.processing } else { st.allow },
                p.accent,
                can_approve,
                |s, tx| s.approve_qr(tx),
            ),
        ]));
    dialog_backdrop(d, p)
}

pub fn push_dialog(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let Some(data) = &s.pending_push else {
        return el().key("push-dialog-empty");
    };
    let busy = s.push_busy;
    let account = push::find_push_account(&s.vault, data.get("puuid").map(String::as_str));
    let name = s.push_account_label();
    let location = s
        .push_place
        .clone()
        .or_else(|| push::push_location(data));
    let details = [push::push_time(data.get("attempted_at")), location]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");

    let mut body = col().key("push-dialog-body").w_full().gap(6.0).child(
        text(name)
            .font(TITLE_MEDIUM)
            .color(p.text)
            .wrap(),
    );
    if !details.is_empty() {
        body = body.child(
            text(details)
                .key("push-details")
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .wrap(),
        );
    }
    if account.is_none() {
        body = body.child(
            text(st.push_account_missing)
                .font(BODY_SMALL)
                .color(p.danger)
                .wrap()
                .pt(4.0),
        );
    } else {
        body = body
            .child(
                text(st.push_approve_question)
                    .font(BODY_MEDIUM)
                    .color(p.text)
                    .wrap()
                    .pt(4.0),
            )
            .child(
                text(st.push_privacy_note)
                    .font(BODY_SMALL)
                    .color(p.muted)
                    .wrap(),
            );
    }
    if let Some(err) = &s.dialog_error {
        body = body.child(
            text(err.clone())
                .font(BODY_SMALL)
                .color(p.danger)
                .wrap(),
        );
    }
    let can_respond = !busy && account.is_some();
    let d = prompt_shell(s, p, st.push_dialog_title, busy)
        .child(body)
        .child(dialog_actions(vec![
            text_button("push-deny", st.deny, p.secondary, can_respond, |s, tx| {
                s.push_respond(false, tx)
            }),
            text_button(
                "push-allow",
                if busy { st.processing } else { st.allow },
                p.accent,
                can_respond,
                |s, tx| s.push_respond(true, tx),
            ),
        ]));
    dialog_backdrop(d, p)
}
