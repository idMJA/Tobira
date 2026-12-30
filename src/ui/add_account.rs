//! Manual account entry: transfer code or Riot Mobile seed, with a live code preview.

use rune::{El, ScrollSpec, col, text};

use crate::app::{self, State};
use crate::core::{qr, totp, transfer};
use crate::ui::{
    BODY_MEDIUM, BODY_SMALL, CODE_LARGE, LABEL_SMALL, Palette, field, made_by_footer,
    page_shell, primary_button, top_bar,
};

struct AddCheck {
    clean_secret: String,
    valid: bool,
    authenticator: bool,
    transfer_has_session: bool,
}

fn inspect(raw: &str) -> AddCheck {
    let t = transfer::decode(raw);
    let parsed = if t.is_none() { qr::parse_seed(raw) } else { None };
    let authenticator = t.is_none() && qr::is_authenticator_qr(raw);
    let clean_secret = t
        .as_ref()
        .map(|p| p.secret.clone())
        .or_else(|| parsed.as_ref().map(|p| p.secret.clone()))
        .unwrap_or_default();
    let transfer_has_session = t
        .as_ref()
        .is_some_and(|p| !p.sso.is_empty() || p.access_token.as_deref().is_some_and(|v| !v.trim().is_empty()));
    AddCheck {
        clean_secret,
        valid: t.is_some() || parsed.is_some(),
        authenticator,
        transfer_has_session,
    }
}

pub fn view(s: &State, p: Palette) -> El {
    let st = app::strings(s);
    let top = top_bar(p, st.manual_title, true, false);
    let check = inspect(&s.add_secret.text);

    let mut card = col()
        .key("add-card")
        .w_full()
        .padding(16.0)
        .gap(10.0)
        .radius(18.0)
        .fill(p.surface)
        .border(1.0, p.hairline)
        .child(field(
            "add-name",
            &s.add_name,
            Some(st.account_name),
            st.account_name_placeholder,
            p,
            false,
            |s: &mut State| &mut s.add_name,
        ))
        .child(field(
            "add-secret",
            &s.add_secret,
            Some(st.seed_label_text),
            "",
            p,
            !s.add_secret.text.trim().is_empty() && !check.valid,
            |s: &mut State| &mut s.add_secret,
        ));

    if !s.add_secret.text.trim().is_empty() {
        let (msg, color) = if check.valid {
            if check.transfer_has_session {
                (st.seed_valid_transfer, p.success)
            } else {
                (st.seed_valid, p.success)
            }
        } else if check.authenticator {
            (st.seed_authenticator_reject, p.danger)
        } else {
            (st.seed_invalid, p.danger)
        };
        card = card.child(text(msg.to_string()).font(LABEL_SMALL).color(color).wrap());
    }
    card = card.child(
        text(st.totp_params_note)
            .font(BODY_SMALL)
            .color(p.muted)
            .wrap(),
    );

    let mut body = col()
        .key("add-body")
        .w_full()
        .gap(12.0)
        .px(18.0)
        .pb(24.0)
        .child(
            text(st.manual_subtitle)
                .font(BODY_MEDIUM)
                .color(p.secondary)
                .wrap()
                .px(2.0)
                .pb(2.0),
        )
        .child(card);

    if check.valid {
        let code = totp::code(&check.clean_secret, app::now_ms() / 1000)
            .map(|c| totp::format_code(&c))
            .unwrap_or_else(|_| "------".into());
        body = body.child(
            col()
                .key("code-preview")
                .w_full()
                .px(18.0)
                .py(16.0)
                .gap(2.0)
                .radius(18.0)
                .fill(p.surface)
                .border(1.0, p.hairline)
                .child(text(st.code_preview).font(LABEL_SMALL).color(p.secondary))
                .child(text(code).font(CODE_LARGE).color(p.accent)),
        );
    }

    if let Some(err) = &s.add_error {
        body = body.child(
            text(err.clone())
                .font(BODY_MEDIUM)
                .color(p.danger)
                .wrap(),
        );
    }

    body = body
        .child(
            primary_button("save-account", st.save_account, true, p, |s, tx| {
                s.add_account(tx)
            })
            .pt(6.0),
        )
        .child(made_by_footer(p));

    let body = body.grow(1.0).min_h(0.0).scroll(ScrollSpec::default());
    page_shell(p, top, body)
}
