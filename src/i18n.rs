//! Localized UI strings, ported from the Kotlin app's `Strings` / `EnUs` / `IdId`.
#![allow(dead_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppLang {
    EnUs,
    IdId,
}

impl Default for AppLang {
    fn default() -> Self {
        Self::EnUs
    }
}

impl AppLang {
    pub const ALL: [AppLang; 2] = [AppLang::EnUs, AppLang::IdId];

    pub fn code(self) -> &'static str {
        match self {
            AppLang::EnUs => "en_US",
            AppLang::IdId => "id_ID",
        }
    }

    pub fn native_name(self) -> &'static str {
        match self {
            AppLang::EnUs => "English",
            AppLang::IdId => "Bahasa Indonesia",
        }
    }

    /// Reads the stored code, enum name, or legacy short code (`"EN"` / `"ID"`).
    pub fn from_stored(value: &str) -> Option<AppLang> {
        let value = value.trim();
        if value.is_empty() {
            return None;
        }
        let short = value.split('_').next().unwrap_or(value);
        Self::ALL.into_iter().find(|lang| {
            lang.code().eq_ignore_ascii_case(value)
                || format!("{:?}", lang).eq_ignore_ascii_case(value)
                || lang.code().split('_').next().unwrap_or("").eq_ignore_ascii_case(short)
        })
    }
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
}

pub const EN_US: Strings = Strings {
    lang: AppLang::EnUs,
            back: "Back",
            cancel: "Cancel",
            retry: "Try again",
            reload: "Reload",
            reload_page: "Reload page",
            processing: "Processing...",
            allow: "Allow",
            deny: "Deny",
            delete: "Delete",
            copy_action: "Copy",
            default_riot_account: "Riot account",
            riot_mobile: "Riot Mobile",
            accounts_title: "Accounts",
            tap_code_hint: "Tap a code to show or copy",
            settings_cd: "Settings",
            add_account_cd: "Add account",
            failed_activate_riot_mobile: "Failed to activate Riot Mobile",
            qr_sign_in_title: "Sign in with Riot QR",
            qr_sign_in_subtitle: "Approve a sign-in on another device",
            add_account_title: "Add Riot account",
            add_account_helper: "Log in to enroll Riot Mobile automatically. If Riot Mobile is already active on another device, you can replace it or paste its key instead.",
            web_login_button: "Log in with Riot account",
            add_manual_button: "Paste key from another device",
            manual_title: "Add from another device",
            manual_subtitle: "Paste the Riot Mobile key or Tobira transfer code from another device. Transfer codes also bring the linked Riot session for push approvals.",
            account_name: "Account name",
            account_name_placeholder: "e.g. Main account",
            seed_label_text: "Riot Mobile key or transfer code",
            seed_authenticator_reject: "Authenticator app QRs are not supported. Tobira is only for Riot Mobile.",
            seed_valid: "Valid Riot Mobile key or transfer code",
            seed_valid_transfer: "Valid Tobira transfer code · Riot session included",
            seed_invalid: "Not a valid Riot Mobile key or transfer code",
            totp_params_note: "Riot Mobile uses SHA256, 6 digits, 30 seconds.",
            code_preview: "Code preview",
            err_paste_seed: "Paste a Riot Mobile key or transfer code.",
            save_account: "Save account",
            empty_title: "Vault is empty",
            empty_body: "Log in with your Riot account to enroll Riot Mobile and get your codes here. Codes change every 30 seconds. Already active on another device? Paste its key instead.",
            status_active: "Active",
            status_needs_attention: "Needs attention",
            status_no_session: "No session",
            attention_one: "1 account needs attention",
            link_session_action: "Link session",
            relink_action: "Relink",
            activate_action: "Activate",
            link_title_existing: "Link Riot session",
            link_title_enroll: "Log in with Riot",
            enroll_account_label: "New account · Riot Mobile",
            loading_page: "Loading Riot page...",
            sign_in_prompt: "Sign in with your Riot account below.",
            enroll_prompt: "Sign in below. Tobira will set up Riot Mobile automatically.",
            replace_riot_mobile_prompt: "Riot Mobile is already active on this account. Choose Replace to move it to Tobira.",
            replace_riot_mobile_title: "Replace Riot Mobile?",
            replace_riot_mobile_text: "Riot Mobile is already active on this account. Replacing it gives Tobira a new key and disables the old Riot Mobile setup, including on other devices.",
            replace_riot_mobile_confirm: "Replace",
            linking_status: "Linking session & activating Riot Mobile...",
            enrolling_status: "Enabling Riot Mobile & linking session...",
            link_failed: "Failed to link session",
            page_too_slow: "Riot page took too long to load. Check your connection and reload.",
            web_footer: "Login happens once inside the app. Tobira stores the session cookies in the encrypted vault and then clears browser data. Google/Discord sign-in is not supported here; use your Riot username and password.",
            flash_no_linked_session: "No linked Riot session yet. Swipe an account left and choose Link session first.",
            scan_title_sign_in: "Sign in with Riot QR",
            scan_hint_sign_in: "Scan the QR shown on the other device",
            scan_invalid_sign_in: "Not a Riot sign-in QR.",
            push_dialog_title: "Riot login request",
            push_account_missing: "The account for this request was not found in the vault.",
            push_approve_question: "Approve this login?",
            push_privacy_note: "Approving signs in on the requesting device. Tobira never shares your secret key.",
            account_not_found: "Account not found",
            session_not_linked: "Riot session is not linked. Link the Riot session first.",
            session_expired_relink: "Riot session expired. Swipe the account left and choose Relink.",
            qr_not_confirmed: "Riot did not confirm the sign-in request.",
            link_rejected: "Riot rejected the login session. Try signing in again.",
            err_email_mfa_required: "Email MFA must be enabled first. Open account.riotgames.com → Security → Multi-factor authentication, turn on email verification, then try again.",
            err_riot_mobile_already_enabled: "Riot Mobile is already active on this account. Tap Try again and choose Replace, or use “Paste key from another device”.",
            err_third_party_mfa_enabled: "Riot refused to add Riot Mobile while the Authenticator app is active. Turn off the Authenticator app in Riot account settings, then try again.",
            err_riot_mobile_disable_failed: "Riot refused to turn off the existing Riot Mobile setup. Turn it off in Riot account settings, then try again.",
            err_account_session: "Could not read the Riot account page. Sign in again and wait for the account page to finish loading.",
            err_csrf_rejected: "Riot rejected the account page security token. Sign in again and try once more.",
            err_account_already_added: "This Riot account is already in the vault. Swipe its account left to link or activate the session.",
            unknown_error: "Something went wrong",
            responder_incomplete: "Incomplete request data",
            responder_account_not_found: "Account for this request was not found",
            responder_approved: "Login approved",
            responder_denied: "Login denied",
            responder_failed: "Failed to send response to Riot",
            mcs_unreachable: "Cannot reach Google push (MCS)",
            mcs_login_rejected: "Push login rejected",
            mcs_closed: "Push connection closed by server",
            mcs_frame_timeout: "Push stream timed out",
            mcs_heartbeat_timeout: "Push heartbeat timed out",
            mcs_connection_closed: "Push connection closed",
            checkin_failed: "Google check-in failed",
            gcm_register_failed: "GCM registration failed",
            fcm_install_failed: "Firebase Installation registration failed",
            fcm_register_failed: "FCM registration failed",
            settings_title: "Settings",
            preferences_section: "Preferences",
            push_approval: "Push approvals",
            push_approval_sub: "Only while Tobira is open, never in the background",
            oled_black: "OLED black",
            oled_black_sub: "True black background for OLED screens",
            launch_at_login: "Launch at login",
            launch_at_login_sub: "Open Tobira automatically when you sign in to this computer",
            launch_at_login_pending: "Waiting for approval in system settings",
            language_title: "Language",
            language_search: "Search languages",
            language_no_results: "No languages found.",
            app_lock_security_section: "Security",
            app_lock_title: "App lock",
            app_lock_sub_off: "Off — ask for a PIN or password when Tobira opens",
            app_lock_sub_pin: "On — PIN required",
            app_lock_sub_password: "On — password required",
            app_lock_disable_row: "Turn off app lock",
            app_lock_screen_title: "Tobira is locked",
            app_lock_enter_pin: "Enter your PIN to unlock",
            app_lock_enter_password: "Enter your password to unlock",
            app_lock_pin: "PIN",
            app_lock_password: "Password",
            app_lock_unlock: "Unlock",
            app_lock_wrong: "Wrong PIN or password",
            app_lock_locked_note: "The vault key is encrypted with your PIN or password and is not stored while locked. Tobira locks automatically after 5 minutes idle or when it goes to the background.",
            app_lock_damaged: "App lock data is damaged, so the vault can't be unlocked.",
            app_lock_enable_title: "Set app lock",
            app_lock_enable_text: "Choose a PIN (4–12 digits) or a password (at least 8 characters). You'll enter it when opening Tobira and after it is left idle or in the background.",
            app_lock_change_title: "Change app lock",
            app_lock_change_text: "Enter your current PIN or password, then choose a new one. You can switch between PIN and password.",
            app_lock_disable_title: "Turn off app lock?",
            app_lock_disable_text: "Tobira will open without asking for a PIN or password. The device key returns to the platform credential store.",
            app_lock_disable_confirm: "Turn off",
            app_lock_save: "Turn on",
            app_lock_save_change: "Save",
            app_lock_current: "Current PIN or password",
            app_lock_new_pin: "New PIN (4–12 digits)",
            app_lock_new_password: "New password (8–128 characters)",
            app_lock_confirm: "Confirm PIN or password",
            app_lock_mismatch: "PIN or password does not match",
            app_lock_pin_invalid: "PIN must be 4–12 digits",
            app_lock_password_invalid: "Use 8–128 characters",
            app_lock_enabled_toast: "App lock turned on",
            app_lock_changed_toast: "App lock changed",
            app_lock_disabled_toast: "App lock turned off",
            app_lock_error: "Couldn't update app lock",
            accounts_subtitle: "Manage saved Riot accounts and linked sessions on this device.",
            no_accounts: "No accounts saved.",
            danger_zone: "Danger zone",
            unlink_all: "Unlink all sessions",
            privacy_footer: "Secrets are encrypted on this device.",
            unlink_dialog_title: "Unlink all sessions?",
            unlink_dialog_text: "Push and QR sign-in will stop working until you link a session again. Riot Mobile codes stay saved.",
            unlink_confirm: "Unlink",
            delete_confirm_hint: "Account name must match exactly.",
            copy_key_action: "Copy key",
            copy_key_dialog_title: "Copy Riot Mobile key?",
            copy_key_dialog_text: "Anyone with this key can generate Riot Mobile codes on another device and access 2FA. Only continue if you control that device.",
            copy_key_confirm: "Copy key",
            transfer_action: "Transfer code",
            transfer_dialog_title: "Copy transfer code?",
            transfer_dialog_text: "Anyone with this code can generate Riot Mobile codes and access the linked Riot session on another device. Only continue if you control that device.",
            transfer_confirm: "Copy code",
            backup_title: "Backup",
            backup_subtitle: "Google Drive & local file",
            backup_drive_section: "Google Drive",
            backup_password_section: "Backup password",
            backup_local_section: "Local file",
            backup_drive_not_connected: "Not connected",
            backup_drive_connected: "Connected",
            backup_drive_connect: "Connect Google Drive",
            backup_drive_disconnect: "Disconnect Google Drive",
            backup_drive_sync_now: "Sync now",
            backup_drive_restore: "Restore from Drive",
            backup_drive_syncing: "Syncing...",
            backup_drive_never_synced: "Not synced yet",
            backup_drive_need_password: "Set a backup password to start syncing.",
            backup_drive_replace_cloud: "Replace cloud backup",
            backup_drive_replace_title: "Replace cloud backup?",
            backup_drive_replace_text: "The existing Google Drive backup can't be decrypted with the current backup password. Replace it with this device's data encrypted with your password?",
            backup_drive_disconnect_title: "Disconnect Google Drive?",
            backup_drive_disconnect_text: "Tobira stops syncing on this device. The backup file stays in your Google Drive.",
            backup_drive_disconnect_confirm: "Disconnect",
            backup_drive_connected_toast: "Google Drive connected",
            backup_drive_disconnected_toast: "Google Drive disconnected",
            backup_local_note: "Manual encrypted file named tobira-backup.tobira. Keep it somewhere safe and don't delete it.",
            backup_local_backup_now: "Back up to local file",
            backup_local_restore_now: "Restore from local file",
            backup_local_never: "No local backup yet",
            backup_local_saved: "Local backup saved",
            backup_local_save_failed: "Couldn't save local backup",
            backup_local_read_failed: "Couldn't read the backup file",
            backup_password_none: "No backup password set",
            backup_password_saved: "Backup password saved on this device",
            backup_password_locked: "Saved password forgotten — password needed to sync",
            backup_password_note: "Backups are encrypted with your backup password. Tobira can't recover it if you forget it.",
            backup_set_password: "Set backup password",
            backup_change_password: "Change backup password",
            backup_forget_password: "Forget saved password",
            backup_unlock_password: "Enter backup password",
            backup_set_new_password: "Set new password",
            backup_forget_title: "Forget saved password?",
            backup_forget_text: "Tobira stops syncing until you enter your backup password again. Your Google Drive backup and local files are not deleted.",
            backup_forget_confirm: "Forget",
            backup_forget_toast: "Saved password removed",
            backup_create_password_title: "Set backup password",
            backup_create_password_text: "Choose a password for encrypted backups. Tobira can't recover it if you forget it.",
            backup_create_password_replace_text: "This device's saved password was forgotten. A new password replaces the encrypted backup in Google Drive with this device's data; the old backup can't be decrypted anymore.",
            backup_change_password_title: "Change backup password",
            backup_change_password_text: "The backup in Google Drive is re-encrypted with the new password. Other devices need the new password.",
            backup_unlock_title: "Enter backup password",
            backup_unlock_text: "Enter your backup password to resume syncing on this device.",
            backup_password_current: "Current backup password",
            backup_password_new: "New backup password",
            backup_password_confirm: "Confirm backup password",
            backup_password_save: "Save password",
            backup_password_save_new: "Change password",
            backup_password_saved_toast: "Backup password set",
            backup_password_changed_toast: "Backup password changed",
            backup_password_unlocked_toast: "Backup unlocked",
            backup_password_too_short: "Use at least 8 characters",
            backup_password_mismatch: "Passwords do not match",
            backup_password_wrong: "Wrong password",
            backup_restore_password_title: "Backup password",
            backup_restore_password_text: "Enter the password used to encrypt this backup.",
            backup_restore_password_confirm: "Unlock",
            backup_wrong_password_or_corrupt: "Wrong password or damaged backup file",
            backup_restore_preview_title: "Restore backup?",
            backup_restore_merge: "Merge (keep local + add backup)",
            backup_restore_replace: "Replace local data",
            backup_restore_confirm: "Restore backup",
            backup_restore_done: "Backup restored",
            backup_restore_failed: "Couldn't restore backup",
            backup_no_backup: "No backup found in Google Drive.",
            backup_sync_synced: "Backup synced",
            backup_sync_pulled: "Backup restored from Google Drive",
            backup_sync_auth_failed: "Google Drive authorization failed or was cancelled.",
            backup_auth_not_configured: "Google Drive isn't set up for this build yet (missing OAuth client for this signing key).",
            backup_sync_network_failed: "Can't reach Google Drive. Check your connection.",
            backup_sync_password_mismatch: "The Google Drive backup uses a different backup password.",
            backup_sync_corrupt: "The Google Drive backup is damaged.",
            backup_sync_no_key: "Set a backup password first.",
            backup_sync_generic_failed: "Backup sync failed.",
            backup_busy: "Working...",
            qr_dialog_title: "Approve QR sign-in?",
            qr_dialog_intro: "A computer or another device is asking to sign in to your Riot account. Check the location and time before approving.",
            qr_no_linked: "No account has a linked Riot session yet. Swipe an account left and choose Link session first.",
            qr_loading: "Loading request details...",
            qr_info_error: "Could not load request details",
            qr_location_unavailable: "Location unavailable",
            qr_request_time: "Request time: ",
            qr_use_account: "Use account:",
            qr_approved: "Sign-in on the other device approved",
            qr_approve_failed: "Failed to approve sign-in",
            scanner_default_invalid: "Unrecognized QR.",
            scanner_permission_title: "Camera permission needed",
            scanner_permission_body: "Tobira uses the camera only to scan QR codes. Camera images are never stored or sent anywhere.",
            scanner_allow_camera: "Allow camera",
            scanner_zoom_hint: "Pinch to zoom · tap to focus",
            scanner_torch_on: "Turn flashlight off",
            scanner_torch_off: "Turn flashlight on",
            browser_login_title: "Sign in with your browser",
            browser_login_body: "A temporary browser window opened for Riot sign-in. Finish signing in there; Tobira continues automatically once you're back on your Riot account page, then closes the window.",
            browser_login_busy_title: "Finishing sign-in",
            browser_login_busy_body: "Tobira is linking your Riot account. Keep the window open for a moment.",
            browser_login_failed_title: "Sign-in didn't finish",
            browser_login_no_browser: "No supported browser found. Install Google Chrome, Chromium, or Brave, then try again.",
            browser_login_failed: "Couldn't open the browser window for Riot sign-in. Try again, or paste a key from another device.",
            browser_login_closed: "The browser window closed before sign-in finished.",
            browser_login_open: "Open browser",
            desktop_drive_unavailable: "Google Drive sync isn't available in this desktop build. Use the encrypted local backup below.",
            desktop_scan_hint: "Paste a Riot sign-in QR copied as an image or text, or choose a QR image file from this device.",
            desktop_scan_paste_clipboard: "Paste from clipboard",
            desktop_scan_choose_file: "Choose QR image file",
            desktop_scan_image_filter: "Images",
            desktop_scan_busy: "Reading QR code...",
            desktop_scan_empty: "The clipboard is empty. Copy a Riot QR image or QR text, then try again.",
            desktop_scan_no_qr: "No QR code found in that image. Try another screenshot or enter the Riot key manually.",
            desktop_scan_bad_image: "Couldn't read that image. Choose a PNG, JPG, or WebP picture of the QR code.",
            desktop_scan_invalid_qr: "That QR code isn't a Riot sign-in code.",
};

pub const ID_ID: Strings = Strings {
    lang: AppLang::IdId,
            back: "Kembali",
            cancel: "Batal",
            retry: "Coba lagi",
            reload: "Muat ulang",
            reload_page: "Muat ulang halaman",
            processing: "Memproses...",
            allow: "Izinkan",
            deny: "Tolak",
            delete: "Hapus",
            copy_action: "Salin",
            default_riot_account: "Akun Riot",
            riot_mobile: "Riot Mobile",
            accounts_title: "Akun",
            tap_code_hint: "Ketuk kode untuk lihat atau salin",
            settings_cd: "Pengaturan",
            add_account_cd: "Tambah akun",
            failed_activate_riot_mobile: "Gagal mengaktifkan Riot Mobile",
            qr_sign_in_title: "Masuk dengan QR Riot",
            qr_sign_in_subtitle: "Setujui login di perangkat lain",
            add_account_title: "Tambah akun Riot",
            add_account_helper: "Login untuk mendaftarkan Riot Mobile otomatis. Kalau Riot Mobile sudah aktif di perangkat lain, Anda bisa menggantinya atau menempel kuncinya.",
            web_login_button: "Login dengan akun Riot",
            add_manual_button: "Tempel kunci dari perangkat lain",
            manual_title: "Tambah dari perangkat lain",
            manual_subtitle: "Tempel kunci Riot Mobile atau kode transfer Tobira dari perangkat lain. Kode transfer sekaligus membawa sesi Riot untuk persetujuan push.",
            account_name: "Nama akun",
            account_name_placeholder: "Contoh: Akun utama",
            seed_label_text: "Kunci Riot Mobile atau kode transfer",
            seed_authenticator_reject: "QR Authenticator app tidak didukung. Tobira cuma untuk Riot Mobile.",
            seed_valid: "Kunci Riot Mobile atau kode transfer valid",
            seed_valid_transfer: "Kode transfer Tobira valid · sesi Riot disertakan",
            seed_invalid: "Bukan kunci Riot Mobile atau kode transfer yang valid",
            totp_params_note: "Riot Mobile memakai SHA256, 6 digit, 30 detik.",
            code_preview: "Pratinjau kode",
            err_paste_seed: "Tempel kunci Riot Mobile atau kode transfer.",
            save_account: "Simpan akun",
            empty_title: "Brankas masih kosong",
            empty_body: "Login dengan akun Riot untuk mendaftarkan Riot Mobile dan mendapatkan kode di sini. Kode berganti setiap 30 detik. Sudah aktif di perangkat lain? Tempel kuncinya.",
            status_active: "Aktif",
            status_needs_attention: "Perlu tindakan",
            status_no_session: "Belum tertaut",
            attention_one: "1 akun perlu tindakan",
            link_session_action: "Tautkan sesi",
            relink_action: "Tautkan",
            activate_action: "Aktifkan",
            link_title_existing: "Tautkan sesi Riot",
            link_title_enroll: "Login dengan Riot",
            enroll_account_label: "Akun baru · Riot Mobile",
            loading_page: "Memuat halaman Riot...",
            sign_in_prompt: "Silakan login dengan akun Riot Anda di bawah.",
            enroll_prompt: "Silakan login di bawah. Tobira akan menyiapkan Riot Mobile otomatis.",
            replace_riot_mobile_prompt: "Riot Mobile sudah aktif di akun ini. Pilih Ganti untuk memindahkannya ke Tobira.",
            replace_riot_mobile_title: "Ganti Riot Mobile?",
            replace_riot_mobile_text: "Riot Mobile sudah aktif di akun ini. Menggantinya memberi Tobira kunci baru dan menonaktifkan pengaturan Riot Mobile lama, termasuk di perangkat lain.",
            replace_riot_mobile_confirm: "Ganti",
            linking_status: "Menautkan sesi & mengaktifkan Riot Mobile...",
            enrolling_status: "Mengaktifkan Riot Mobile & menautkan sesi...",
            link_failed: "Gagal menautkan sesi",
            page_too_slow: "Halaman Riot terlalu lama dimuat. Periksa koneksi lalu muat ulang.",
            web_footer: "Login hanya terjadi sekali di dalam aplikasi. Tobira menyimpan cookie sesi dalam brankas terenkripsi lalu menghapus data browser. Google/Discord tidak didukung di sini; gunakan username dan password Riot.",
            flash_no_linked_session: "Belum ada sesi Riot tertaut. Geser akun ke kiri lalu pilih Tautkan sesi dulu.",
            scan_title_sign_in: "Masuk dengan QR Riot",
            scan_hint_sign_in: "Pindai QR yang ditampilkan di perangkat lain",
            scan_invalid_sign_in: "QR bukan kode masuk Riot.",
            push_dialog_title: "Permintaan login Riot",
            push_account_missing: "Akun untuk permintaan ini tidak ditemukan di brankas.",
            push_approve_question: "Setujui login ini?",
            push_privacy_note: "Menyetujui akan menandatangani masuk di perangkat peminta. Tobira tidak pernah membagikan kunci rahasia Anda.",
            account_not_found: "Akun tidak ditemukan",
            session_not_linked: "Sesi Riot belum tertaut. Tautkan sesi Riot dulu.",
            session_expired_relink: "Sesi Riot kedaluwarsa. Geser akun ke kiri lalu pilih Tautkan.",
            qr_not_confirmed: "Riot tidak mengonfirmasi permintaan masuk.",
            link_rejected: "Riot menolak sesi login. Coba login ulang.",
            err_email_mfa_required: "Verifikasi email (MFA) harus aktif dulu. Buka account.riotgames.com → Security → Multi-factor authentication, aktifkan verifikasi email, lalu coba lagi.",
            err_riot_mobile_already_enabled: "Riot Mobile sudah aktif di akun ini. Ketuk Coba lagi lalu pilih Ganti, atau gunakan “Tempel kunci dari perangkat lain”.",
            err_third_party_mfa_enabled: "Riot menolak menambahkan Riot Mobile selama aplikasi Authenticator aktif. Matikan aplikasi Authenticator di pengaturan akun Riot, lalu coba lagi.",
            err_riot_mobile_disable_failed: "Riot menolak mematikan pengaturan Riot Mobile yang lama. Matikan dulu di pengaturan akun Riot, lalu coba lagi.",
            err_account_session: "Tidak bisa membaca halaman akun Riot. Login lagi dan tunggu halaman akun selesai dimuat.",
            err_csrf_rejected: "Riot menolak token keamanan halaman akun. Login lagi lalu coba sekali lagi.",
            err_account_already_added: "Akun Riot ini sudah ada di brankas. Geser akunnya ke kiri untuk menautkan atau mengaktifkan sesi.",
            unknown_error: "Terjadi kesalahan",
            responder_incomplete: "Data permintaan tidak lengkap",
            responder_account_not_found: "Akun untuk permintaan ini tidak ditemukan",
            responder_approved: "Login disetujui",
            responder_denied: "Login ditolak",
            responder_failed: "Gagal mengirim jawaban ke Riot",
            mcs_unreachable: "Tidak bisa terhubung ke MCS",
            mcs_login_rejected: "Login MCS ditolak",
            mcs_closed: "Server menutup koneksi MCS",
            mcs_frame_timeout: "Timeout di tengah frame MCS",
            mcs_heartbeat_timeout: "Heartbeat MCS tidak dijawab",
            mcs_connection_closed: "Koneksi MCS ditutup",
            checkin_failed: "Check-in Google gagal",
            gcm_register_failed: "Registrasi GCM gagal",
            fcm_install_failed: "Registrasi Firebase Installation gagal",
            fcm_register_failed: "Registrasi FCM gagal",
            settings_title: "Pengaturan",
            preferences_section: "Preferensi",
            push_approval: "Persetujuan push",
            push_approval_sub: "Hanya saat Tobira terbuka, tidak pernah di latar belakang",
            oled_black: "Hitam OLED",
            oled_black_sub: "Latar hitam murni untuk layar OLED",
            launch_at_login: "Jalankan saat login",
            launch_at_login_sub: "Buka Tobira otomatis saat Anda masuk ke komputer ini",
            launch_at_login_pending: "Menunggu persetujuan di pengaturan sistem",
            language_title: "Bahasa",
            language_search: "Cari bahasa",
            language_no_results: "Bahasa tidak ditemukan.",
            app_lock_security_section: "Keamanan",
            app_lock_title: "Kunci aplikasi",
            app_lock_sub_off: "Nonaktif — minta PIN atau kata sandi saat Tobira dibuka",
            app_lock_sub_pin: "Aktif — PIN diperlukan",
            app_lock_sub_password: "Aktif — kata sandi diperlukan",
            app_lock_disable_row: "Matikan kunci aplikasi",
            app_lock_screen_title: "Tobira terkunci",
            app_lock_enter_pin: "Masukkan PIN untuk membuka",
            app_lock_enter_password: "Masukkan kata sandi untuk membuka",
            app_lock_pin: "PIN",
            app_lock_password: "Kata sandi",
            app_lock_unlock: "Buka kunci",
            app_lock_wrong: "PIN atau kata sandi salah",
            app_lock_locked_note: "Kunci brankas dienkripsi dengan PIN atau kata sandi Anda dan tidak disimpan saat terkunci. Tobira terkunci otomatis setelah 5 menit tidak aktif atau saat masuk latar belakang.",
            app_lock_damaged: "Data kunci aplikasi rusak, jadi brankas tidak bisa dibuka.",
            app_lock_enable_title: "Atur kunci aplikasi",
            app_lock_enable_text: "Pilih PIN (4–12 digit) atau kata sandi (minimal 8 karakter). Anda akan memasukkannya saat membuka Tobira dan setelah dibiarkan atau masuk latar belakang.",
            app_lock_change_title: "Ganti kunci aplikasi",
            app_lock_change_text: "Masukkan PIN atau kata sandi saat ini, lalu pilih yang baru. Anda bisa beralih antara PIN dan kata sandi.",
            app_lock_disable_title: "Matikan kunci aplikasi?",
            app_lock_disable_text: "Tobira akan terbuka tanpa meminta PIN atau kata sandi. Kunci perangkat kembali disimpan di penyimpanan kredensial platform.",
            app_lock_disable_confirm: "Matikan",
            app_lock_save: "Aktifkan",
            app_lock_save_change: "Simpan",
            app_lock_current: "PIN atau kata sandi saat ini",
            app_lock_new_pin: "PIN baru (4–12 digit)",
            app_lock_new_password: "Kata sandi baru (8–128 karakter)",
            app_lock_confirm: "Konfirmasi PIN atau kata sandi",
            app_lock_mismatch: "PIN atau kata sandi tidak sama",
            app_lock_pin_invalid: "PIN harus 4–12 digit",
            app_lock_password_invalid: "Gunakan 8–128 karakter",
            app_lock_enabled_toast: "Kunci aplikasi diaktifkan",
            app_lock_changed_toast: "Kunci aplikasi diganti",
            app_lock_disabled_toast: "Kunci aplikasi dimatikan",
            app_lock_error: "Gagal mengubah kunci aplikasi",
            accounts_subtitle: "Kelola akun Riot dan sesi tertaut di perangkat ini.",
            no_accounts: "Belum ada akun tersimpan.",
            danger_zone: "Zona bahaya",
            unlink_all: "Putuskan semua sesi",
            privacy_footer: "Rahasia dienkripsi di perangkat ini.",
            unlink_dialog_title: "Putuskan semua sesi?",
            unlink_dialog_text: "Push dan masuk dengan QR tidak akan berfungsi sampai Anda menautkan sesi lagi. Kode Riot Mobile tetap tersimpan.",
            unlink_confirm: "Putuskan",
            delete_confirm_hint: "Nama akun harus sama persis.",
            copy_key_action: "Salin key",
            copy_key_dialog_title: "Salin key Riot Mobile?",
            copy_key_dialog_text: "Siapa pun yang memegang key ini bisa membuat kode Riot Mobile di perangkat lain dan mengakses 2FA. Lanjutkan hanya jika Anda mengendalikan perangkat tersebut.",
            copy_key_confirm: "Salin key",
            transfer_action: "Kode transfer",
            transfer_dialog_title: "Salin kode transfer?",
            transfer_dialog_text: "Siapa pun yang memegang kode ini bisa membuat kode Riot Mobile dan mengakses sesi Riot yang tertaut di perangkat lain. Lanjutkan hanya jika Anda mengendalikan perangkat tersebut.",
            transfer_confirm: "Salin kode",
            backup_title: "Cadangan",
            backup_subtitle: "Google Drive & file lokal",
            backup_drive_section: "Google Drive",
            backup_password_section: "Kata sandi cadangan",
            backup_local_section: "File lokal",
            backup_drive_not_connected: "Belum terhubung",
            backup_drive_connected: "Terhubung",
            backup_drive_connect: "Hubungkan Google Drive",
            backup_drive_disconnect: "Putuskan Google Drive",
            backup_drive_sync_now: "Sinkronkan sekarang",
            backup_drive_restore: "Pulihkan dari Drive",
            backup_drive_syncing: "Menyinkronkan...",
            backup_drive_never_synced: "Belum pernah disinkronkan",
            backup_drive_need_password: "Atur kata sandi cadangan untuk mulai sinkron.",
            backup_drive_replace_cloud: "Ganti cadangan cloud",
            backup_drive_replace_title: "Ganti cadangan cloud?",
            backup_drive_replace_text: "Cadangan Google Drive yang ada tidak bisa didekripsi dengan kata sandi cadangan saat ini. Ganti dengan data perangkat ini yang dienkripsi memakai kata sandi Anda?",
            backup_drive_disconnect_title: "Putuskan Google Drive?",
            backup_drive_disconnect_text: "Tobira berhenti sinkron di perangkat ini. File cadangan tetap ada di Google Drive Anda.",
            backup_drive_disconnect_confirm: "Putuskan",
            backup_drive_connected_toast: "Google Drive terhubung",
            backup_drive_disconnected_toast: "Google Drive diputuskan",
            backup_local_note: "File terenkripsi manual bernama tobira-backup.tobira. Simpan di tempat aman dan jangan dihapus.",
            backup_local_backup_now: "Cadangkan ke file lokal",
            backup_local_restore_now: "Pulihkan dari file lokal",
            backup_local_never: "Belum ada cadangan lokal",
            backup_local_saved: "Cadangan lokal tersimpan",
            backup_local_save_failed: "Gagal menyimpan cadangan lokal",
            backup_local_read_failed: "Gagal membaca file cadangan",
            backup_password_none: "Kata sandi cadangan belum diatur",
            backup_password_saved: "Kata sandi cadangan tersimpan di perangkat ini",
            backup_password_locked: "Kata sandi tersimpan dilupakan — perlu kata sandi untuk sinkron",
            backup_password_note: "Cadangan dienkripsi dengan kata sandi cadangan Anda. Tobira tidak bisa memulihkannya jika Anda lupa.",
            backup_set_password: "Atur kata sandi cadangan",
            backup_change_password: "Ganti kata sandi cadangan",
            backup_forget_password: "Lupakan kata sandi tersimpan",
            backup_unlock_password: "Masukkan kata sandi cadangan",
            backup_set_new_password: "Atur kata sandi baru",
            backup_forget_title: "Lupakan kata sandi tersimpan?",
            backup_forget_text: "Tobira berhenti sinkron sampai Anda memasukkan kata sandi cadangan lagi. Cadangan di Google Drive dan file lokal tidak dihapus.",
            backup_forget_confirm: "Lupakan",
            backup_forget_toast: "Kata sandi tersimpan dihapus",
            backup_create_password_title: "Atur kata sandi cadangan",
            backup_create_password_text: "Pilih kata sandi untuk cadangan terenkripsi. Tobira tidak bisa memulihkannya jika Anda lupa.",
            backup_create_password_replace_text: "Kata sandi tersimpan di perangkat ini sudah dilupakan. Kata sandi baru akan mengganti cadangan terenkripsi di Google Drive dengan data perangkat ini; cadangan lama tidak bisa didekripsi lagi.",
            backup_change_password_title: "Ganti kata sandi cadangan",
            backup_change_password_text: "Cadangan di Google Drive dienkripsi ulang dengan kata sandi baru. Perangkat lain perlu kata sandi baru.",
            backup_unlock_title: "Masukkan kata sandi cadangan",
            backup_unlock_text: "Masukkan kata sandi cadangan untuk melanjutkan sinkron di perangkat ini.",
            backup_password_current: "Kata sandi cadangan saat ini",
            backup_password_new: "Kata sandi cadangan baru",
            backup_password_confirm: "Konfirmasi kata sandi cadangan",
            backup_password_save: "Simpan kata sandi",
            backup_password_save_new: "Ganti kata sandi",
            backup_password_saved_toast: "Kata sandi cadangan diatur",
            backup_password_changed_toast: "Kata sandi cadangan diganti",
            backup_password_unlocked_toast: "Cadangan terbuka",
            backup_password_too_short: "Gunakan minimal 8 karakter",
            backup_password_mismatch: "Kata sandi tidak sama",
            backup_password_wrong: "Kata sandi salah",
            backup_restore_password_title: "Kata sandi cadangan",
            backup_restore_password_text: "Masukkan kata sandi yang dipakai untuk mengenkripsi cadangan ini.",
            backup_restore_password_confirm: "Buka",
            backup_wrong_password_or_corrupt: "Kata sandi salah atau file cadangan rusak",
            backup_restore_preview_title: "Pulihkan cadangan?",
            backup_restore_merge: "Gabung (simpan lokal + tambah cadangan)",
            backup_restore_replace: "Ganti data lokal",
            backup_restore_confirm: "Pulihkan cadangan",
            backup_restore_done: "Cadangan dipulihkan",
            backup_restore_failed: "Gagal memulihkan cadangan",
            backup_no_backup: "Cadangan tidak ditemukan di Google Drive.",
            backup_sync_synced: "Cadangan tersinkron",
            backup_sync_pulled: "Cadangan dipulihkan dari Google Drive",
            backup_sync_auth_failed: "Otorisasi Google Drive gagal atau dibatalkan.",
            backup_auth_not_configured: "Google Drive belum disiapkan untuk build ini (OAuth client untuk kunci tanda tangan ini belum terdaftar).",
            backup_sync_network_failed: "Tidak bisa terhubung ke Google Drive. Periksa koneksi Anda.",
            backup_sync_password_mismatch: "Cadangan di Google Drive memakai kata sandi cadangan yang berbeda.",
            backup_sync_corrupt: "Cadangan di Google Drive rusak.",
            backup_sync_no_key: "Atur kata sandi cadangan dulu.",
            backup_sync_generic_failed: "Sinkron cadangan gagal.",
            backup_busy: "Memproses...",
            qr_dialog_title: "Setujui masuk dengan QR?",
            qr_dialog_intro: "Komputer atau perangkat lain meminta masuk ke akun Riot Anda. Periksa lokasi dan waktunya sebelum menyetujui.",
            qr_no_linked: "Belum ada akun dengan sesi Riot tertaut. Geser akun ke kiri lalu pilih Tautkan sesi dulu.",
            qr_loading: "Memuat detail permintaan...",
            qr_info_error: "Tidak bisa memuat detail permintaan",
            qr_location_unavailable: "Lokasi tidak tersedia",
            qr_request_time: "Waktu permintaan: ",
            qr_use_account: "Gunakan akun:",
            qr_approved: "Login di perangkat lain disetujui",
            qr_approve_failed: "Gagal menyetujui login",
            scanner_default_invalid: "QR tidak dikenali.",
            scanner_permission_title: "Izin kamera diperlukan",
            scanner_permission_body: "Tobira menggunakan kamera hanya untuk memindai kode QR. Gambar kamera tidak disimpan atau dikirim ke mana pun.",
            scanner_allow_camera: "Izinkan kamera",
            scanner_zoom_hint: "Cubit untuk zoom · ketuk untuk fokus",
            scanner_torch_on: "Matikan senter",
            scanner_torch_off: "Nyalakan senter",
            browser_login_title: "Masuk lewat browser",
            browser_login_body: "Jendela browser sementara terbuka untuk login Riot. Selesaikan login di sana; Tobira lanjut otomatis begitu Anda kembali ke halaman akun Riot, lalu menutup jendelanya.",
            browser_login_busy_title: "Menyelesaikan login",
            browser_login_busy_body: "Tobira sedang menautkan akun Riot Anda. Biarkan jendela ini terbuka sebentar.",
            browser_login_failed_title: "Login belum selesai",
            browser_login_no_browser: "Browser yang didukung tidak ditemukan. Pasang Google Chrome, Chromium, atau Brave, lalu coba lagi.",
            browser_login_failed: "Tidak bisa membuka jendela browser untuk login Riot. Coba lagi, atau tempel kunci dari perangkat lain.",
            browser_login_closed: "Jendela browser ditutup sebelum login selesai.",
            browser_login_open: "Buka browser",
            desktop_drive_unavailable: "Sinkronisasi Google Drive tidak tersedia di build desktop ini. Gunakan cadangan lokal terenkripsi di bawah.",
            desktop_scan_hint: "Tempel QR masuk Riot yang disalin sebagai gambar atau teks, atau pilih file gambar QR dari perangkat ini.",
            desktop_scan_paste_clipboard: "Tempel dari clipboard",
            desktop_scan_choose_file: "Pilih file gambar QR",
            desktop_scan_image_filter: "Gambar",
            desktop_scan_busy: "Membaca kode QR...",
            desktop_scan_empty: "Clipboard kosong. Salin gambar QR atau teks QR Riot, lalu coba lagi.",
            desktop_scan_no_qr: "Kode QR tidak ditemukan di gambar itu. Coba tangkapan layar lain atau masukkan kunci Riot secara manual.",
            desktop_scan_bad_image: "Tidak bisa membaca gambar itu. Pilih gambar QR berformat PNG, JPG, atau WebP.",
            desktop_scan_invalid_qr: "Kode QR itu bukan kode masuk Riot.",
};

pub fn strings_for(lang: AppLang) -> Strings {
    match lang {
        AppLang::EnUs => EN_US,
        AppLang::IdId => ID_ID,
    }
}

impl Strings {
    pub fn accounts_count(&self, n: i64) -> String {
        match self.lang {
            AppLang::EnUs => if n == 1 { "1 account".to_string() } else { format!("{} accounts", n) },
            AppLang::IdId => format!("{} akun", n),
        }
    }

    pub fn next_in(&self, seconds: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("Next in {}s", seconds),
            AppLang::IdId => format!("Berikutnya {}d", seconds),
        }
    }

    pub fn flash_account_added(&self, label: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("{} added", label),
            AppLang::IdId => format!("{} ditambahkan", label),
        }
    }

    pub fn account_deleted(&self, label: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("{} deleted", label),
            AppLang::IdId => format!("{} dihapus", label),
        }
    }

    pub fn attention_many(&self, n: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("{} accounts need attention", n),
            AppLang::IdId => format!("{} akun perlu tindakan", n),
        }
    }

    pub fn loading_page_pct(&self, p: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("Loading Riot page... {}%", p),
            AppLang::IdId => format!("Memuat halaman Riot... {}%", p),
        }
    }

    pub fn page_load_failed(&self, desc: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Failed to load Riot page: {}", desc),
            AppLang::IdId => format!("Gagal memuat halaman Riot: {}", desc),
        }
    }

    pub fn page_http_error(&self, code: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("Riot page returned HTTP {}.", code),
            AppLang::IdId => format!("Halaman Riot membalas HTTP {}.", code),
        }
    }

    pub fn activation_rejected(&self, code: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("Riot rejected activation (HTTP {}).", code),
            AppLang::IdId => format!("Riot menolak aktivasi (HTTP {}).", code),
        }
    }

    pub fn already_active(&self, label: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Riot Mobile is already active for {}", label),
            AppLang::IdId => format!("Riot Mobile sudah aktif untuk {}", label),
        }
    }

    pub fn activated(&self, label: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Riot Mobile active for {}", label),
            AppLang::IdId => format!("Riot Mobile aktif untuk {}", label),
        }
    }

    pub fn linked_active(&self, name: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Linked: {} · Riot Mobile active", name),
            AppLang::IdId => format!("Tertaut: {} · Riot Mobile aktif", name),
        }
    }

    pub fn linked_inactive(&self, name: &str, reason: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Linked: {} · Riot Mobile not active yet ({})", name, reason),
            AppLang::IdId => format!("Tertaut: {} · Riot Mobile belum aktif ({})", name, reason),
        }
    }

    pub fn enrolled_active(&self, name: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Added & linked: {} · Riot Mobile active", name),
            AppLang::IdId => format!("Ditambahkan & tertaut: {} · Riot Mobile aktif", name),
        }
    }

    pub fn enrolled_inactive(&self, name: &str, reason: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Added & linked: {} · Riot Mobile not active yet ({})", name, reason),
            AppLang::IdId => format!("Ditambahkan & tertaut: {} · Riot Mobile belum aktif ({})", name, reason),
        }
    }

    pub fn riot_rejected(&self, code: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("Riot rejected the request (HTTP {})", code),
            AppLang::IdId => format!("Riot menolak permintaan (HTTP {})", code),
        }
    }

    pub fn riot_account_rejected(&self, code: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("Riot account rejected the session (HTTP {})", code),
            AppLang::IdId => format!("Akun Riot menolak sesi (HTTP {})", code),
        }
    }

    pub fn enable_mfa_failed(&self, code: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("Failed to enable Riot Mobile (HTTP {})", code),
            AppLang::IdId => format!("Gagal mengaktifkan Riot Mobile (HTTP {})", code),
        }
    }

    pub fn dns_resolve_failed(&self, host: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Cannot resolve {}", host),
            AppLang::IdId => format!("Tidak bisa me-resolve {}", host),
        }
    }

    pub fn delete_account_title(&self, label: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Delete {}?", label),
            AppLang::IdId => format!("Hapus {}?", label),
        }
    }

    pub fn delete_account_text(&self, label: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("This removes {} and its linked Riot session from this device.", label),
            AppLang::IdId => format!("Ini menghapus {} dan sesi Riot yang tertaut dari perangkat ini.", label),
        }
    }

    pub fn type_to_confirm(&self, label: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Type {} to confirm", label),
            AppLang::IdId => format!("Ketik {} untuk konfirmasi", label),
        }
    }

    pub fn delete_account_cd(&self, label: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Delete {}", label),
            AppLang::IdId => format!("Hapus {}", label),
        }
    }

    pub fn backup_drive_connected_as(&self, email: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Connected as {}", email),
            AppLang::IdId => format!("Terhubung sebagai {}", email),
        }
    }

    pub fn backup_last_sync(&self, time: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Last synced {}", time),
            AppLang::IdId => format!("Terakhir sinkron {}", time),
        }
    }

    pub fn backup_local_last_backup(&self, time: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Last local backup {}", time),
            AppLang::IdId => format!("Cadangan lokal terakhir {}", time),
        }
    }

    pub fn backup_restore_preview_text(&self, accounts: i64, linked: i64, time: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("{} · {} account(s), {} with a linked Riot session.", time, accounts, linked),
            AppLang::IdId => format!("{} · {} akun, {} dengan sesi Riot tertaut.", time, accounts, linked),
        }
    }

    pub fn backup_restore_on_device(&self, count: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("On this device: {} account(s).", count),
            AppLang::IdId => format!("Di perangkat ini: {} akun.", count),
        }
    }

    pub fn backup_restore_adds(&self, count: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("{} account(s) from backup will be added if you merge.", count),
            AppLang::IdId => format!("{} akun dari cadangan akan ditambahkan jika Anda menggabungkan.", count),
        }
    }

    pub fn backup_restore_duplicates(&self, count: i64) -> String {
        match self.lang {
            AppLang::EnUs => format!("{} account(s) already exist on this device. When merging, Tobira checks Riot Mobile to keep the valid entry.", count),
            AppLang::IdId => format!("{} akun sudah ada di perangkat ini. Saat menggabungkan, Tobira mengecek ke Riot Mobile untuk menyimpan entri yang valid.", count),
        }
    }

    pub fn qr_location(&self, lat: f64, lon: f64) -> String {
        match self.lang {
            AppLang::EnUs => format!("Approx. location: {:.2}, {:.2}", lat, lon),
            AppLang::IdId => format!("Lokasi perkiraan: {:.2}, {:.2}", lat, lon),
        }
    }

    pub fn qr_location_place(&self, place: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Approx. location: {}", place),
            AppLang::IdId => format!("Lokasi perkiraan: {}", place),
        }
    }

    pub fn qr_account(&self, name: &str) -> String {
        match self.lang {
            AppLang::EnUs => format!("Account: {}", name),
            AppLang::IdId => format!("Akun: {}", name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_language_codes_match_kotlin() {
        assert_eq!(AppLang::from_stored("id_ID"), Some(AppLang::IdId));
        assert_eq!(AppLang::from_stored("ID"), Some(AppLang::IdId));
        assert_eq!(AppLang::from_stored("en_us"), Some(AppLang::EnUs));
        assert_eq!(AppLang::from_stored("IdId"), Some(AppLang::IdId));
        assert_eq!(AppLang::from_stored("fr_FR"), None);
        assert_eq!(AppLang::from_stored(""), None);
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
