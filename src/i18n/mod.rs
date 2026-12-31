//! Localized UI strings.
//!
//! Each language lives in its own module under `src/i18n/` and exposes a
//! `STRINGS` constant plus its 24x16 flag pixels. To add a language:
//! 1. Copy `src/i18n/en_us.rs` to `src/i18n/<code>.rs` and translate it.
//! 2. Add `assets/flags/<code>.rgba` (24x16, RGBA bytes) and update `flag()`.
//! 3. Add one entry to the `languages!` list below.
#![allow(dead_code)]

use std::sync::OnceLock;
use rune::Pixels;

mod ar_sa;
mod de_de;
mod en_us;
mod es_es;
mod fil_ph;
mod fr_fr;
mod hi_in;
mod id_id;
mod it_it;
mod ja_jp;
mod ko_kr;
mod pl_pl;
mod pt_br;
mod ru_ru;
mod th_th;
mod tr_tr;
mod vi_vn;
mod zh_cn;

pub use ar_sa::STRINGS as AR_SA;
pub use de_de::STRINGS as DE_DE;
pub use en_us::STRINGS as EN_US;
pub use es_es::STRINGS as ES_ES;
pub use fil_ph::STRINGS as FIL_PH;
pub use fr_fr::STRINGS as FR_FR;
pub use hi_in::STRINGS as HI_IN;
pub use id_id::STRINGS as ID_ID;
pub use it_it::STRINGS as IT_IT;
pub use ja_jp::STRINGS as JA_JP;
pub use ko_kr::STRINGS as KO_KR;
pub use pl_pl::STRINGS as PL_PL;
pub use pt_br::STRINGS as PT_BR;
pub use ru_ru::STRINGS as RU_RU;
pub use th_th::STRINGS as TH_TH;
pub use tr_tr::STRINGS as TR_TR;
pub use vi_vn::STRINGS as VI_VN;
pub use zh_cn::STRINGS as ZH_CN;

macro_rules! languages {
    ($( $variant:ident => ($code:literal, $native:literal, $geo:literal, $rtl:literal, $module:ident) ),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum AppLang {
            $($variant),+
        }

        impl Default for AppLang {
            fn default() -> Self {
                Self::EnUs
            }
        }

        impl AppLang {
            pub const ALL: &'static [AppLang] = &[$(AppLang::$variant),+];

            pub fn code(self) -> &'static str {
                match self {
                    $(Self::$variant => $code),+
                }
            }

            pub fn native_name(self) -> &'static str {
                match self {
                    $(Self::$variant => $native),+
                }
            }

            /// Language code passed to the geocoder.
            pub fn geo_code(self) -> &'static str {
                match self {
                    $(Self::$variant => $geo),+
                }
            }

            /// Whether the language is written right to left.
            pub fn is_rtl(self) -> bool {
                match self {
                    $(Self::$variant => $rtl),+
                }
            }

            /// Reads the stored code, enum name, or short code (`"EN"` / `"ID"`).
            pub fn from_stored(value: &str) -> Option<AppLang> {
                let value = value.trim();
                if value.is_empty() {
                    return None;
                }
                let short = value.split('_').next().unwrap_or(value);
                Self::ALL.iter().copied().find(|lang| {
                    lang.code().eq_ignore_ascii_case(value)
                        || format!("{:?}", lang).eq_ignore_ascii_case(value)
                        || lang
                            .code()
                            .split('_')
                            .next()
                            .unwrap_or("")
                            .eq_ignore_ascii_case(short)
                })
            }
        }

        pub fn strings_for(lang: AppLang) -> Strings {
            match lang {
                $(AppLang::$variant => $module::STRINGS),+
            }
        }

        pub fn flag_pixels(lang: AppLang) -> &'static Pixels {
            match lang {
                $(AppLang::$variant => $module::flag()),+
            }
        }
    };
}

languages! {
    EnUs => ("en_US", "English", "en", false, en_us),
    IdId => ("id_ID", "Bahasa Indonesia", "id", false, id_id),
    EsEs => ("es_ES", "Español", "es", false, es_es),
    PtBr => ("pt_BR", "Português (Brasil)", "pt", false, pt_br),
    FrFr => ("fr_FR", "Français", "fr", false, fr_fr),
    DeDe => ("de_DE", "Deutsch", "de", false, de_de),
    RuRu => ("ru_RU", "Русский", "ru", false, ru_ru),
    TrTr => ("tr_TR", "Türkçe", "tr", false, tr_tr),
    ViVn => ("vi_VN", "Tiếng Việt", "vi", false, vi_vn),
    PlPl => ("pl_PL", "Polski", "pl", false, pl_pl),
    ItIt => ("it_IT", "Italiano", "it", false, it_it),
    FilPh => ("fil_PH", "Filipino", "fil", false, fil_ph),
    JaJp => ("ja_JP", "日本語", "ja", false, ja_jp),
    ZhCn => ("zh_CN", "简体中文", "zh", false, zh_cn),
    KoKr => ("ko_KR", "한국어", "ko", false, ko_kr),
    ArSa => ("ar_SA", "العربية", "ar", true, ar_sa),
    ThTh => ("th_TH", "ไทย", "th", false, th_th),
    HiIn => ("hi_IN", "हिन्दी", "hi", false, hi_in),
}

pub(crate) fn flag_file(bytes: &'static [u8]) -> Pixels {
    Pixels::from_rgba(24, 16, bytes.to_vec())
}

#[derive(Clone, Copy)]
pub struct Strings {
    pub lang: AppLang,
    pub back: &'static str,
    pub cancel: &'static str,
    pub retry: &'static str,
    pub reload: &'static str,
    pub reload_page: &'static str,
    pub processing: &'static str,
    pub allow: &'static str,
    pub deny: &'static str,
    pub delete: &'static str,
    pub copy_action: &'static str,
    pub default_riot_account: &'static str,
    pub riot_mobile: &'static str,
    pub accounts_title: &'static str,
    pub tap_code_hint: &'static str,
    pub settings_cd: &'static str,
    pub add_account_cd: &'static str,
    pub failed_activate_riot_mobile: &'static str,
    pub qr_sign_in_title: &'static str,
    pub qr_sign_in_subtitle: &'static str,
    pub add_account_title: &'static str,
    pub add_account_helper: &'static str,
    pub web_login_button: &'static str,
    pub add_manual_button: &'static str,
    pub manual_title: &'static str,
    pub manual_subtitle: &'static str,
    pub account_name: &'static str,
    pub account_name_placeholder: &'static str,
    pub seed_label_text: &'static str,
    pub seed_authenticator_reject: &'static str,
    pub seed_valid: &'static str,
    pub seed_valid_transfer: &'static str,
    pub seed_invalid: &'static str,
    pub totp_params_note: &'static str,
    pub code_preview: &'static str,
    pub err_paste_seed: &'static str,
    pub save_account: &'static str,
    pub empty_title: &'static str,
    pub empty_body: &'static str,
    pub status_active: &'static str,
    pub status_needs_attention: &'static str,
    pub status_no_session: &'static str,
    pub attention_one: &'static str,
    pub link_session_action: &'static str,
    pub relink_action: &'static str,
    pub activate_action: &'static str,
    pub link_title_existing: &'static str,
    pub link_title_enroll: &'static str,
    pub enroll_account_label: &'static str,
    pub loading_page: &'static str,
    pub sign_in_prompt: &'static str,
    pub enroll_prompt: &'static str,
    pub replace_riot_mobile_prompt: &'static str,
    pub replace_riot_mobile_title: &'static str,
    pub replace_riot_mobile_text: &'static str,
    pub replace_riot_mobile_confirm: &'static str,
    pub linking_status: &'static str,
    pub enrolling_status: &'static str,
    pub link_failed: &'static str,
    pub page_too_slow: &'static str,
    pub web_footer: &'static str,
    pub flash_no_linked_session: &'static str,
    pub scan_title_sign_in: &'static str,
    pub scan_hint_sign_in: &'static str,
    pub scan_invalid_sign_in: &'static str,
    pub push_dialog_title: &'static str,
    pub push_account_missing: &'static str,
    pub push_approve_question: &'static str,
    pub push_privacy_note: &'static str,
    pub account_not_found: &'static str,
    pub session_not_linked: &'static str,
    pub session_expired_relink: &'static str,
    pub qr_not_confirmed: &'static str,
    pub link_rejected: &'static str,
    pub err_email_mfa_required: &'static str,
    pub err_riot_mobile_already_enabled: &'static str,
    pub err_third_party_mfa_enabled: &'static str,
    pub err_riot_mobile_disable_failed: &'static str,
    pub err_account_session: &'static str,
    pub err_csrf_rejected: &'static str,
    pub err_account_already_added: &'static str,
    pub unknown_error: &'static str,
    pub responder_incomplete: &'static str,
    pub responder_account_not_found: &'static str,
    pub responder_approved: &'static str,
    pub responder_denied: &'static str,
    pub responder_failed: &'static str,
    pub mcs_unreachable: &'static str,
    pub mcs_login_rejected: &'static str,
    pub mcs_closed: &'static str,
    pub mcs_frame_timeout: &'static str,
    pub mcs_heartbeat_timeout: &'static str,
    pub mcs_connection_closed: &'static str,
    pub checkin_failed: &'static str,
    pub gcm_register_failed: &'static str,
    pub fcm_install_failed: &'static str,
    pub fcm_register_failed: &'static str,
    pub settings_title: &'static str,
    pub preferences_section: &'static str,
    pub push_approval: &'static str,
    pub push_approval_sub: &'static str,
    pub oled_black: &'static str,
    pub oled_black_sub: &'static str,
    pub launch_at_login: &'static str,
    pub launch_at_login_sub: &'static str,
    pub launch_at_login_pending: &'static str,
    pub language_title: &'static str,
    pub language_search: &'static str,
    pub language_no_results: &'static str,
    pub app_lock_security_section: &'static str,
    pub app_lock_title: &'static str,
    pub app_lock_sub_off: &'static str,
    pub app_lock_sub_pin: &'static str,
    pub app_lock_sub_password: &'static str,
    pub app_lock_disable_row: &'static str,
    pub app_lock_screen_title: &'static str,
    pub app_lock_enter_pin: &'static str,
    pub app_lock_enter_password: &'static str,
    pub app_lock_pin: &'static str,
    pub app_lock_password: &'static str,
    pub app_lock_unlock: &'static str,
    pub app_lock_wrong: &'static str,
    pub app_lock_locked_note: &'static str,
    pub app_lock_damaged: &'static str,
    pub app_lock_enable_title: &'static str,
    pub app_lock_enable_text: &'static str,
    pub app_lock_change_title: &'static str,
    pub app_lock_change_text: &'static str,
    pub app_lock_disable_title: &'static str,
    pub app_lock_disable_text: &'static str,
    pub app_lock_disable_confirm: &'static str,
    pub app_lock_save: &'static str,
    pub app_lock_save_change: &'static str,
    pub app_lock_current: &'static str,
    pub app_lock_new_pin: &'static str,
    pub app_lock_new_password: &'static str,
    pub app_lock_confirm: &'static str,
    pub app_lock_mismatch: &'static str,
    pub app_lock_pin_invalid: &'static str,
    pub app_lock_password_invalid: &'static str,
    pub app_lock_enabled_toast: &'static str,
    pub app_lock_changed_toast: &'static str,
    pub app_lock_disabled_toast: &'static str,
    pub app_lock_error: &'static str,
    pub accounts_subtitle: &'static str,
    pub no_accounts: &'static str,
    pub danger_zone: &'static str,
    pub unlink_all: &'static str,
    pub privacy_footer: &'static str,
    pub unlink_dialog_title: &'static str,
    pub unlink_dialog_text: &'static str,
    pub unlink_confirm: &'static str,
    pub delete_confirm_hint: &'static str,
    pub copy_key_action: &'static str,
    pub copy_key_dialog_title: &'static str,
    pub copy_key_dialog_text: &'static str,
    pub copy_key_confirm: &'static str,
    pub transfer_action: &'static str,
    pub transfer_dialog_title: &'static str,
    pub transfer_dialog_text: &'static str,
    pub transfer_confirm: &'static str,
    pub backup_title: &'static str,
    pub backup_subtitle: &'static str,
    pub backup_drive_section: &'static str,
    pub backup_password_section: &'static str,
    pub backup_local_section: &'static str,
    pub backup_drive_not_connected: &'static str,
    pub backup_drive_connected: &'static str,
    pub backup_drive_connect: &'static str,
    pub backup_drive_disconnect: &'static str,
    pub backup_drive_sync_now: &'static str,
    pub backup_drive_restore: &'static str,
    pub backup_drive_syncing: &'static str,
    pub backup_drive_never_synced: &'static str,
    pub backup_drive_need_password: &'static str,
    pub backup_drive_replace_cloud: &'static str,
    pub backup_drive_replace_title: &'static str,
    pub backup_drive_replace_text: &'static str,
    pub backup_drive_disconnect_title: &'static str,
    pub backup_drive_disconnect_text: &'static str,
    pub backup_drive_disconnect_confirm: &'static str,
    pub backup_drive_connected_toast: &'static str,
    pub backup_drive_disconnected_toast: &'static str,
    pub backup_local_note: &'static str,
    pub backup_local_backup_now: &'static str,
    pub backup_local_restore_now: &'static str,
    pub backup_local_never: &'static str,
    pub backup_local_saved: &'static str,
    pub backup_local_save_failed: &'static str,
    pub backup_local_read_failed: &'static str,
    pub backup_password_none: &'static str,
    pub backup_password_saved: &'static str,
    pub backup_password_locked: &'static str,
    pub backup_password_note: &'static str,
    pub backup_set_password: &'static str,
    pub backup_change_password: &'static str,
    pub backup_forget_password: &'static str,
    pub backup_unlock_password: &'static str,
    pub backup_set_new_password: &'static str,
    pub backup_forget_title: &'static str,
    pub backup_forget_text: &'static str,
    pub backup_forget_confirm: &'static str,
    pub backup_forget_toast: &'static str,
    pub backup_create_password_title: &'static str,
    pub backup_create_password_text: &'static str,
    pub backup_create_password_replace_text: &'static str,
    pub backup_change_password_title: &'static str,
    pub backup_change_password_text: &'static str,
    pub backup_unlock_title: &'static str,
    pub backup_unlock_text: &'static str,
    pub backup_password_current: &'static str,
    pub backup_password_new: &'static str,
    pub backup_password_confirm: &'static str,
    pub backup_password_save: &'static str,
    pub backup_password_save_new: &'static str,
    pub backup_password_saved_toast: &'static str,
    pub backup_password_changed_toast: &'static str,
    pub backup_password_unlocked_toast: &'static str,
    pub backup_password_too_short: &'static str,
    pub backup_password_mismatch: &'static str,
    pub backup_password_wrong: &'static str,
    pub backup_restore_password_title: &'static str,
    pub backup_restore_password_text: &'static str,
    pub backup_restore_password_confirm: &'static str,
    pub backup_wrong_password_or_corrupt: &'static str,
    pub backup_restore_preview_title: &'static str,
    pub backup_restore_merge: &'static str,
    pub backup_restore_replace: &'static str,
    pub backup_restore_confirm: &'static str,
    pub backup_restore_done: &'static str,
    pub backup_restore_failed: &'static str,
    pub backup_no_backup: &'static str,
    pub backup_sync_synced: &'static str,
    pub backup_sync_pulled: &'static str,
    pub backup_sync_auth_failed: &'static str,
    pub backup_auth_not_configured: &'static str,
    pub backup_sync_network_failed: &'static str,
    pub backup_sync_password_mismatch: &'static str,
    pub backup_sync_corrupt: &'static str,
    pub backup_sync_no_key: &'static str,
    pub backup_sync_generic_failed: &'static str,
    pub backup_busy: &'static str,
    pub qr_dialog_title: &'static str,
    pub qr_dialog_intro: &'static str,
    pub qr_no_linked: &'static str,
    pub qr_loading: &'static str,
    pub qr_info_error: &'static str,
    pub qr_location_unavailable: &'static str,
    pub qr_request_time: &'static str,
    pub qr_use_account: &'static str,
    pub qr_approved: &'static str,
    pub qr_approve_failed: &'static str,
    pub scanner_default_invalid: &'static str,
    pub scanner_permission_title: &'static str,
    pub scanner_permission_body: &'static str,
    pub scanner_allow_camera: &'static str,
    pub scanner_zoom_hint: &'static str,
    pub scanner_torch_on: &'static str,
    pub scanner_torch_off: &'static str,
    pub browser_login_title: &'static str,
    pub browser_login_body: &'static str,
    pub browser_login_busy_title: &'static str,
    pub browser_login_busy_body: &'static str,
    pub browser_login_failed_title: &'static str,
    pub browser_login_no_browser: &'static str,
    pub browser_login_failed: &'static str,
    pub browser_login_closed: &'static str,
    pub browser_login_open: &'static str,
    pub desktop_drive_unavailable: &'static str,
    pub desktop_scan_hint: &'static str,
    pub desktop_scan_paste_clipboard: &'static str,
    pub desktop_scan_choose_file: &'static str,
    pub desktop_scan_image_filter: &'static str,
    pub desktop_scan_busy: &'static str,
    pub desktop_scan_empty: &'static str,
    pub desktop_scan_no_qr: &'static str,
    pub desktop_scan_bad_image: &'static str,
    pub desktop_scan_invalid_qr: &'static str,
    pub tpl_accounts_count_one: &'static str,
    pub tpl_accounts_count_many: &'static str,
    pub tpl_next_in: &'static str,
    pub tpl_flash_account_added: &'static str,
    pub tpl_account_deleted: &'static str,
    pub tpl_attention_many: &'static str,
    pub tpl_loading_page_pct: &'static str,
    pub tpl_page_load_failed: &'static str,
    pub tpl_page_http_error: &'static str,
    pub tpl_activation_rejected: &'static str,
    pub tpl_already_active: &'static str,
    pub tpl_activated: &'static str,
    pub tpl_linked_active: &'static str,
    pub tpl_linked_inactive: &'static str,
    pub tpl_enrolled_active: &'static str,
    pub tpl_enrolled_inactive: &'static str,
    pub tpl_riot_rejected: &'static str,
    pub tpl_riot_account_rejected: &'static str,
    pub tpl_enable_mfa_failed: &'static str,
    pub tpl_dns_resolve_failed: &'static str,
    pub tpl_delete_account_title: &'static str,
    pub tpl_delete_account_text: &'static str,
    pub tpl_type_to_confirm: &'static str,
    pub tpl_delete_account_cd: &'static str,
    pub tpl_backup_drive_connected_as: &'static str,
    pub tpl_backup_last_sync: &'static str,
    pub tpl_backup_local_last_backup: &'static str,
    pub tpl_backup_restore_preview_text: &'static str,
    pub tpl_backup_restore_on_device: &'static str,
    pub tpl_backup_restore_adds: &'static str,
    pub tpl_backup_restore_duplicates: &'static str,
    pub tpl_qr_location: &'static str,
    pub tpl_qr_location_place: &'static str,
    pub tpl_qr_account: &'static str,
    pub months: [&'static str; 12],
}

impl Strings {
    fn fill(template: &str, args: &[&str]) -> String {
        let mut out = String::with_capacity(template.len() + 16);
        let mut rest = template;
        for arg in args {
            if let Some((before, after)) = rest.split_once("{}") {
                out.push_str(before);
                out.push_str(arg);
                rest = after;
            } else {
                break;
            }
        }
        out.push_str(rest);
        out
    }

    pub fn accounts_count(&self, n: i64) -> String {
        let tpl = if n == 1 { self.tpl_accounts_count_one } else { self.tpl_accounts_count_many };
        Self::fill(tpl, &[&n.to_string()])
    }

    pub fn next_in(&self, seconds: i64) -> String {
        Self::fill(self.tpl_next_in, &[&seconds.to_string()])
    }

    pub fn flash_account_added(&self, label: &str) -> String {
        Self::fill(self.tpl_flash_account_added, &[label])
    }

    pub fn account_deleted(&self, label: &str) -> String {
        Self::fill(self.tpl_account_deleted, &[label])
    }

    pub fn attention_many(&self, n: i64) -> String {
        Self::fill(self.tpl_attention_many, &[&n.to_string()])
    }

    pub fn loading_page_pct(&self, p: i64) -> String {
        Self::fill(self.tpl_loading_page_pct, &[&p.to_string()])
    }

    pub fn page_load_failed(&self, desc: &str) -> String {
        Self::fill(self.tpl_page_load_failed, &[desc])
    }

    pub fn page_http_error(&self, code: i64) -> String {
        Self::fill(self.tpl_page_http_error, &[&code.to_string()])
    }

    pub fn activation_rejected(&self, code: i64) -> String {
        Self::fill(self.tpl_activation_rejected, &[&code.to_string()])
    }

    pub fn already_active(&self, label: &str) -> String {
        Self::fill(self.tpl_already_active, &[label])
    }

    pub fn activated(&self, label: &str) -> String {
        Self::fill(self.tpl_activated, &[label])
    }

    pub fn linked_active(&self, name: &str) -> String {
        Self::fill(self.tpl_linked_active, &[name])
    }

    pub fn linked_inactive(&self, name: &str, reason: &str) -> String {
        Self::fill(self.tpl_linked_inactive, &[name, reason])
    }

    pub fn enrolled_active(&self, name: &str) -> String {
        Self::fill(self.tpl_enrolled_active, &[name])
    }

    pub fn enrolled_inactive(&self, name: &str, reason: &str) -> String {
        Self::fill(self.tpl_enrolled_inactive, &[name, reason])
    }

    pub fn riot_rejected(&self, code: i64) -> String {
        Self::fill(self.tpl_riot_rejected, &[&code.to_string()])
    }

    pub fn riot_account_rejected(&self, code: i64) -> String {
        Self::fill(self.tpl_riot_account_rejected, &[&code.to_string()])
    }

    pub fn enable_mfa_failed(&self, code: i64) -> String {
        Self::fill(self.tpl_enable_mfa_failed, &[&code.to_string()])
    }

    pub fn dns_resolve_failed(&self, host: &str) -> String {
        Self::fill(self.tpl_dns_resolve_failed, &[host])
    }

    pub fn delete_account_title(&self, label: &str) -> String {
        Self::fill(self.tpl_delete_account_title, &[label])
    }

    pub fn delete_account_text(&self, label: &str) -> String {
        Self::fill(self.tpl_delete_account_text, &[label])
    }

    pub fn type_to_confirm(&self, label: &str) -> String {
        Self::fill(self.tpl_type_to_confirm, &[label])
    }

    pub fn delete_account_cd(&self, label: &str) -> String {
        Self::fill(self.tpl_delete_account_cd, &[label])
    }

    pub fn backup_drive_connected_as(&self, email: &str) -> String {
        Self::fill(self.tpl_backup_drive_connected_as, &[email])
    }

    pub fn backup_last_sync(&self, time: &str) -> String {
        Self::fill(self.tpl_backup_last_sync, &[time])
    }

    pub fn backup_local_last_backup(&self, time: &str) -> String {
        Self::fill(self.tpl_backup_local_last_backup, &[time])
    }

    pub fn backup_restore_preview_text(&self, accounts: i64, linked: i64, time: &str) -> String {
        Self::fill(
            self.tpl_backup_restore_preview_text,
            &[time, &accounts.to_string(), &linked.to_string()],
        )
    }

    pub fn backup_restore_on_device(&self, count: i64) -> String {
        Self::fill(self.tpl_backup_restore_on_device, &[&count.to_string()])
    }

    pub fn backup_restore_adds(&self, count: i64) -> String {
        Self::fill(self.tpl_backup_restore_adds, &[&count.to_string()])
    }

    pub fn backup_restore_duplicates(&self, count: i64) -> String {
        Self::fill(self.tpl_backup_restore_duplicates, &[&count.to_string()])
    }

    pub fn qr_location(&self, lat: f64, lon: f64) -> String {
        Self::fill(
            self.tpl_qr_location,
            &[&format!("{:.2}", lat), &format!("{:.2}", lon)],
        )
    }

    pub fn qr_location_place(&self, place: &str) -> String {
        Self::fill(self.tpl_qr_location_place, &[place])
    }

    pub fn qr_account(&self, name: &str) -> String {
        Self::fill(self.tpl_qr_account, &[name])
    }

    pub fn qr_time(&self, ms: i64) -> String {
        let t = rune::LocalTime::at(ms);
        let month = self
            .months
            .get(t.month.saturating_sub(1) as usize)
            .copied()
            .unwrap_or("");
        format!("{} {} {:02}:{:02}", t.day, month, t.hour, t.minute)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_language_codes_match_legacy_and_new_languages() {
        assert_eq!(AppLang::from_stored("id_ID"), Some(AppLang::IdId));
        assert_eq!(AppLang::from_stored("ID"), Some(AppLang::IdId));
        assert_eq!(AppLang::from_stored("en_us"), Some(AppLang::EnUs));
        assert_eq!(AppLang::from_stored("IdId"), Some(AppLang::IdId));
        assert_eq!(AppLang::from_stored("fr_FR"), Some(AppLang::FrFr));
        assert_eq!(AppLang::from_stored("fr"), Some(AppLang::FrFr));
        assert_eq!(AppLang::from_stored("de"), Some(AppLang::DeDe));
        assert_eq!(AppLang::from_stored("pt_BR"), Some(AppLang::PtBr));
        assert_eq!(AppLang::from_stored("tr"), Some(AppLang::TrTr));
        assert_eq!(AppLang::from_stored("vi_VN"), Some(AppLang::ViVn));
        assert_eq!(AppLang::from_stored("pl"), Some(AppLang::PlPl));
        assert_eq!(AppLang::from_stored("it_IT"), Some(AppLang::ItIt));
        assert_eq!(AppLang::from_stored("fil_PH"), Some(AppLang::FilPh));
        assert_eq!(AppLang::from_stored("ja"), Some(AppLang::JaJp));
        assert_eq!(AppLang::from_stored("zh_CN"), Some(AppLang::ZhCn));
        assert_eq!(AppLang::from_stored("ko"), Some(AppLang::KoKr));
        assert_eq!(AppLang::from_stored("ar_SA"), Some(AppLang::ArSa));
        assert_eq!(AppLang::from_stored("th"), Some(AppLang::ThTh));
        assert_eq!(AppLang::from_stored("hi_IN"), Some(AppLang::HiIn));
        assert_eq!(AppLang::from_stored("xx_XX"), None);
        assert_eq!(AppLang::from_stored(""), None);
    }

    #[test]
    fn all_languages_round_trip_through_codes() {
        for &lang in AppLang::ALL {
            assert_eq!(AppLang::from_stored(lang.code()), Some(lang));
            assert_eq!(strings_for(lang).lang, lang);
            assert!(!lang.native_name().is_empty());
        }
    }

    #[test]
    fn rtl_languages_are_marked() {
        assert!(AppLang::ArSa.is_rtl());
        assert!(!AppLang::EnUs.is_rtl());
        assert!(!AppLang::HiIn.is_rtl());
    }

    #[test]
    fn every_language_has_a_valid_flag() {
        for &lang in AppLang::ALL {
            let _ = flag_pixels(lang);
        }
    }

    #[test]
    fn every_language_keeps_template_placeholders() {
        for &lang in AppLang::ALL {
            let s = strings_for(lang);
            let templates = [
                (s.tpl_accounts_count_many, 1),
                (s.tpl_next_in, 1),
                (s.tpl_flash_account_added, 1),
                (s.tpl_account_deleted, 1),
                (s.tpl_attention_many, 1),
                (s.tpl_loading_page_pct, 1),
                (s.tpl_page_load_failed, 1),
                (s.tpl_page_http_error, 1),
                (s.tpl_activation_rejected, 1),
                (s.tpl_already_active, 1),
                (s.tpl_activated, 1),
                (s.tpl_linked_active, 1),
                (s.tpl_linked_inactive, 2),
                (s.tpl_enrolled_active, 1),
                (s.tpl_enrolled_inactive, 2),
                (s.tpl_riot_rejected, 1),
                (s.tpl_riot_account_rejected, 1),
                (s.tpl_enable_mfa_failed, 1),
                (s.tpl_dns_resolve_failed, 1),
                (s.tpl_delete_account_title, 1),
                (s.tpl_delete_account_text, 1),
                (s.tpl_type_to_confirm, 1),
                (s.tpl_delete_account_cd, 1),
                (s.tpl_backup_drive_connected_as, 1),
                (s.tpl_backup_last_sync, 1),
                (s.tpl_backup_local_last_backup, 1),
                (s.tpl_backup_restore_preview_text, 3),
                (s.tpl_backup_restore_on_device, 1),
                (s.tpl_backup_restore_adds, 1),
                (s.tpl_backup_restore_duplicates, 1),
                (s.tpl_qr_location, 2),
                (s.tpl_qr_location_place, 1),
                (s.tpl_qr_account, 1),
            ];
            for (template, expected) in templates {
                assert_eq!(
                    template.matches("{}").count(),
                    expected,
                    "{lang:?} placeholder count in {template:?}"
                );
            }
            assert!(s.tpl_accounts_count_one.matches("{}").count() <= 1, "{lang:?}");
            assert!(!s.accounts_count(1).contains("{}"), "{lang:?}");
            assert!(!s.accounts_count(2).contains("{}"), "{lang:?}");
            assert!(s.months.iter().all(|month| !month.is_empty()), "{lang:?}");
        }
    }

    #[test]
    fn pluralization_and_templates() {
        assert_eq!(EN_US.accounts_count(1), "1 account");
        assert_eq!(EN_US.accounts_count(2), "2 accounts");
        assert_eq!(ID_ID.accounts_count(2), "2 akun");
        assert_eq!(EN_US.next_in(7), "Next in 7s");
        assert_eq!(EN_US.qr_location(-6.2, 106.8), "Approx. location: -6.20, 106.80");
        assert_eq!(
            EN_US.qr_location_place("Jakarta Selatan, Indonesia"),
            "Approx. location: Jakarta Selatan, Indonesia"
        );
        assert_eq!(
            ID_ID.qr_location_place("Jakarta Selatan, Indonesia"),
            "Lokasi perkiraan: Jakarta Selatan, Indonesia"
        );
        assert_eq!(ID_ID.backup_restore_preview_text(2, 1, "now"), "now · 2 akun, 1 dengan sesi Riot tertaut.");
    }
}
