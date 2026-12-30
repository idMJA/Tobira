//! High-level Riot session and enrolment flows operating on a `VaultData`.

use std::collections::BTreeMap;

use super::riot::{
    self, EnableFailure, MfaVerifyResult, QrSessionInfo, RiotError, RiotUser,
};
use super::vault::{Account, RiotSession, VaultData};

#[derive(Clone, Debug, PartialEq)]
pub struct AccountValidation {
    pub checked: bool,
    pub valid: Option<bool>,
    pub session: Option<RiotSession>,
    pub active: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkResult {
    pub display: String,
    pub activated: bool,
    pub activation_error: Option<RiotError>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EnrollResult {
    pub account_id: String,
    pub display: String,
    pub session_linked: bool,
    pub activated: bool,
    pub activation_error: Option<RiotError>,
}

pub fn device_name() -> String {
    let os = std::env::consts::OS;
    format!("Tobira (desktop {os})")
}

fn uuid_v4() -> String {
    let mut bytes = [0u8; 16];
    getrandom::getrandom(&mut bytes).expect("OS randomness unavailable");
    bytes[6] = (bytes[6] & 0x0F) | 0x40;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]
    )
}

fn normalize_enable_error(e: RiotError) -> RiotError {
    match e {
        RiotError::Enable {
            failure,
            code,
            error_code,
        } => match failure {
            EnableFailure::Csrf => RiotError::CsrfRejected { error_code },
            EnableFailure::ThirdParty => RiotError::EnableThirdParty,
            EnableFailure::EmailRequired => RiotError::EnableEmailRequired,
            EnableFailure::AlreadyEnabled => RiotError::EnableAlreadyActive,
            EnableFailure::SessionRejected => RiotError::AccountRejected { code, error_code },
            EnableFailure::Other if error_code.as_deref() == Some("disable-failed") => {
                RiotError::EnableDisableFailed
            }
            EnableFailure::Other => RiotError::EnableFailed { code, error_code },
        },
        other => other,
    }
}

pub fn resolve_csrf(
    account_cookies: &BTreeMap<String, String>,
    csrf: &str,
    user_agent: Option<&str>,
) -> Result<String, RiotError> {
    if !csrf.trim().is_empty() {
        return Ok(csrf.to_string());
    }
    if let Some(fetched) = riot::fetch_csrf_token(account_cookies, user_agent) {
        return Ok(fetched);
    }
    if let Some(saved) = account_cookies
        .get("a12l-csrf-prod")
        .filter(|s| !s.trim().is_empty())
    {
        return Ok(saved.clone());
    }
    Err(RiotError::AccountSessionMissing)
}

fn set_active(vault: &mut VaultData, account_id: &str, active: bool) {
    for account in &mut vault.accounts {
        if account.id == account_id {
            account.riot_mobile_active = active;
        }
    }
}

/// Returns a usable access token, minting a fresh one from the stored SSO session when possible.
pub fn ensure_access_token(
    vault: &mut VaultData,
    account_id: &str,
    now_seconds: i64,
) -> Option<String> {
    let session = vault.sessions.get(account_id)?.clone();
    if !session.sso.is_empty() {
        if let Some(mint) = riot::mint_access_token(&session.sso) {
            let exp = riot::jwt_expiry(&mint.token);
            let updated = RiotSession {
                sso: mint.sso,
                access_token: Some(mint.token.clone()),
                token_expires_at: exp,
                ..session.clone()
            };
            vault.sessions.insert(account_id.to_string(), updated);
            return Some(mint.token);
        }
    }
    let _ = now_seconds;
    session
        .access_token
        .filter(|token| riot::is_jwt_valid(Some(token), now_seconds))
}

/// Confirms the pending Riot Mobile factor for an account using its TOTP seed.
pub fn activate_riot_mobile(
    vault: &mut VaultData,
    account_id: &str,
    device: &str,
    now_seconds: i64,
) -> Result<(), RiotError> {
    let account = vault
        .account(account_id)
        .cloned()
        .ok_or(RiotError::AccountNotFound)?;
    let token = ensure_access_token(vault, account_id, now_seconds).ok_or(RiotError::SessionNotLinked)?;
    let result = riot::verify_riot_mobile(&token, &account.secret, device, now_seconds)?;
    if result.accepted {
        set_active(vault, account_id, true);
        Ok(())
    } else if result.code == 409 {
        set_active(vault, account_id, true);
        Ok(())
    } else {
        set_active(vault, account_id, false);
        Err(RiotError::ActivationRejected { code: result.code })
    }
}

pub fn link_session(
    vault: &mut VaultData,
    account_id: &str,
    account_cookies: &BTreeMap<String, String>,
    csrf: &str,
    sso: &BTreeMap<String, String>,
    user_agent: Option<&str>,
    device: &str,
    now_seconds: i64,
) -> Result<LinkResult, RiotError> {
    if vault.account(account_id).is_none() {
        return Err(RiotError::AccountNotFound);
    }
    let token = resolve_csrf(account_cookies, csrf, user_agent)?;
    let user: RiotUser = riot::fetch_user(account_cookies, &token, user_agent)?;
    let mint = riot::mint_access_token(sso).ok_or(RiotError::LinkRejected)?;
    let exp = riot::jwt_expiry(&mint.token);
    let display = if user.display_name.trim().is_empty() {
        "Riot account".to_string()
    } else {
        user.display_name.clone()
    };

    if let Some(account) = vault.accounts.iter_mut().find(|a| a.id == account_id) {
        if user.puuid.is_some() {
            account.puuid = user.puuid.clone();
        }
        account.riot_id = Some(display.clone());
    }
    let mut session = RiotSession::new(account_id, mint.sso);
    session.puuid = user.puuid.clone();
    session.riot_id = Some(display.clone());
    session.access_token = Some(mint.token);
    session.token_expires_at = exp;
    vault.sessions.insert(account_id.to_string(), session);

    match activate_riot_mobile(vault, account_id, device, now_seconds) {
        Ok(()) => Ok(LinkResult {
            display,
            activated: true,
            activation_error: None,
        }),
        Err(err) => Ok(LinkResult {
            display,
            activated: false,
            activation_error: Some(err),
        }),
    }
}

pub fn enroll_account(
    vault: &mut VaultData,
    account_cookies: &BTreeMap<String, String>,
    csrf: &str,
    sso: &BTreeMap<String, String>,
    replace_existing: bool,
    user_agent: Option<&str>,
    device: &str,
    now_seconds: i64,
) -> Result<EnrollResult, RiotError> {
    let token = resolve_csrf(account_cookies, csrf, user_agent)?;
    let user = riot::fetch_user(account_cookies, &token, user_agent)?;
    if let Some(puuid) = user.puuid.as_deref() {
        if vault.find_by_puuid(puuid).is_some() {
            return Err(RiotError::AccountAlreadyAdded);
        }
    }
    let factors = riot::mfa_factors(account_cookies, &token, user_agent)?;
    if let Some(f) = &factors {
        if !f.email_enabled {
            return Err(RiotError::EnableEmailRequired);
        }
        if f.riot_mobile_enabled && !replace_existing {
            return Err(RiotError::ReplaceRequired);
        }
    }
    let secret = match riot::enable_riot_mobile(account_cookies, &token, replace_existing, user_agent) {
        Ok(secret) => secret,
        Err(RiotError::ReplaceRequired) => {
            if let Some(f) = &factors {
                if !f.riot_mobile_enabled && f.third_party_enabled {
                    return Err(RiotError::EnableThirdParty);
                }
            }
            return Err(RiotError::ReplaceRequired);
        }
        Err(err) => return Err(normalize_enable_error(err)),
    };
    let id = uuid_v4();
    let display = if user.display_name.trim().is_empty() {
        "Riot account".to_string()
    } else {
        user.display_name.clone()
    };
    let mut account = Account::new(id.clone(), display.clone(), secret);
    account.puuid = user.puuid.clone();
    account.riot_id = Some(display.clone());
    account.riot_mobile_active = false;

    let Some(mint) = riot::mint_access_token(sso) else {
        vault.accounts.push(account);
        return Ok(EnrollResult {
            account_id: id,
            display,
            session_linked: false,
            activated: false,
            activation_error: Some(RiotError::SessionNotLinked),
        });
    };
    let exp = riot::jwt_expiry(&mint.token);
    let mut session = RiotSession::new(id.clone(), mint.sso);
    session.puuid = user.puuid.clone();
    session.riot_id = Some(display.clone());
    session.access_token = Some(mint.token);
    session.token_expires_at = exp;
    vault.accounts.push(account);
    vault.sessions.insert(id.clone(), session);

    match activate_riot_mobile(vault, &id, device, now_seconds) {
        Ok(()) => Ok(EnrollResult {
            account_id: id,
            display,
            session_linked: true,
            activated: true,
            activation_error: None,
        }),
        Err(err) => Ok(EnrollResult {
            account_id: id,
            display,
            session_linked: true,
            activated: false,
            activation_error: Some(err),
        }),
    }
}

fn check_result(result: MfaVerifyResult) -> AccountValidation {
    if result.accepted || result.code == 409 {
        AccountValidation {
            checked: true,
            valid: Some(true),
            session: None,
            active: Some(true),
        }
    } else if (200..300).contains(&result.code) || result.code == 400 || result.code == 401 {
        AccountValidation {
            checked: true,
            valid: Some(false),
            session: None,
            active: Some(false),
        }
    } else {
        AccountValidation {
            checked: false,
            valid: None,
            session: None,
            active: None,
        }
    }
}

/// Checks an account candidate without touching the vault. Network failures report as unchecked.
pub fn validate_account(
    account: &Account,
    session: Option<&RiotSession>,
    device: &str,
    now_seconds: i64,
) -> AccountValidation {
    let minted = session
        .filter(|s| !s.sso.is_empty())
        .and_then(|s| riot::mint_access_token(&s.sso));
    let token = minted
        .as_ref()
        .map(|m| m.token.clone())
        .or_else(|| {
            session
                .and_then(|s| s.access_token.clone())
                .filter(|t| riot::is_jwt_valid(Some(t), now_seconds))
        });
    let refreshed = session.map(|s| match &minted {
        Some(m) => RiotSession {
            sso: m.sso.clone(),
            access_token: Some(m.token.clone()),
            token_expires_at: riot::jwt_expiry(&m.token),
            ..s.clone()
        },
        None => s.clone(),
    });
    let Some(token) = token else {
        return AccountValidation {
            checked: false,
            valid: None,
            session: refreshed,
            active: None,
        };
    };
    let result = riot::verify_riot_mobile(&token, &account.secret, device, now_seconds);
    match result {
        Err(_) => AccountValidation {
            checked: false,
            valid: None,
            session: refreshed,
            active: None,
        },
        Ok(r) => {
            let mut v = check_result(r);
            v.session = refreshed;
            v
        }
    }
}

pub fn qr_info(
    vault: &mut VaultData,
    account_id: &str,
    suuid: &str,
    cluster: &str,
    now_seconds: i64,
) -> Result<QrSessionInfo, RiotError> {
    let token = ensure_access_token(vault, account_id, now_seconds).ok_or(RiotError::SessionExpired)?;
    riot::qr_session_info(&token, suuid, cluster)
}

pub fn qr_approve(
    vault: &mut VaultData,
    account_id: &str,
    suuid: &str,
    cluster: &str,
    now_seconds: i64,
) -> Result<(), RiotError> {
    let token = ensure_access_token(vault, account_id, now_seconds).ok_or(RiotError::SessionExpired)?;
    if riot::qr_approve(&token, suuid, cluster, true)? {
        Ok(())
    } else {
        Err(RiotError::QrNotConfirmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_v4_shape() {
        let a = uuid_v4();
        let b = uuid_v4();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        let parts: Vec<&str> = a.split('-').collect();
        assert_eq!(parts.iter().map(|p| p.len()).collect::<Vec<_>>(), vec![8, 4, 4, 4, 12]);
        assert!(a.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
        assert_eq!(&a[14..15], "4");
        assert!(matches!(&a[19..20], "8" | "9" | "a" | "b"));
    }

    #[test]
    fn activate_without_account_or_session_fails() {
        let mut vault = VaultData::default();
        assert_eq!(
            activate_riot_mobile(&mut vault, "missing", "dev", 0),
            Err(RiotError::AccountNotFound)
        );
        vault.accounts.push(Account::new("id", "Main", "JBSWY3DPEHPK3PXP"));
        assert_eq!(
            activate_riot_mobile(&mut vault, "id", "dev", 0),
            Err(RiotError::SessionNotLinked)
        );
        assert_eq!(
            ensure_access_token(&mut vault, "id", 0),
            None
        );
        assert_eq!(
            qr_info(&mut vault, "id", "s", "c", 0),
            Err(RiotError::SessionExpired)
        );
        assert_eq!(
            link_session(
                &mut vault,
                "missing",
                &BTreeMap::new(),
                "csrf",
                &BTreeMap::new(),
                None,
                "dev",
                0
            ),
            Err(RiotError::AccountNotFound)
        );
    }

    #[test]
    fn resolve_csrf_prefers_explicit_then_saved_cookie() {
        assert_eq!(
            resolve_csrf(&BTreeMap::new(), " explicit ", None).unwrap(),
            " explicit "
        );
        assert_eq!(
            resolve_csrf(&BTreeMap::new(), "", None),
            Err(RiotError::AccountSessionMissing)
        );
    }
}
