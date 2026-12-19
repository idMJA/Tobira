package moe.mja.tobira.i18n

interface Strings {
    // Generic
    val back: String
    val cancel: String
    val retry: String
    val reload: String
    val reloadPage: String
    val processing: String
    val allow: String
    val deny: String
    val delete: String
    val copyAction: String
    val defaultRiotAccount: String
    val riotMobile: String

    // Home
    val accountsTitle: String
    fun accountsCount(n: Int): String
    fun nextIn(seconds: Int): String
    val tapCodeHint: String
    val settingsCd: String
    val addAccountCd: String
    fun flashAccountAdded(label: String): String
    fun accountDeleted(label: String): String
    val failedActivateRiotMobile: String
    val qrSignInTitle: String
    val qrSignInSubtitle: String
    val addAccountTitle: String
    val addAccountHelper: String
    val webLoginButton: String
    val addManualButton: String
    val manualTitle: String
    val manualSubtitle: String
    val accountName: String
    val accountNamePlaceholder: String
    val seedLabelText: String
    val seedAuthenticatorReject: String
    val seedValid: String
    val seedValidTransfer: String
    val seedInvalid: String
    val totpParamsNote: String
    val codePreview: String
    val errPasteSeed: String
    val saveAccount: String
    val emptyTitle: String
    val emptyBody: String
    val statusActive: String
    val statusNeedsAttention: String
    val statusNoSession: String
    val attentionOne: String
    fun attentionMany(n: Int): String
    val linkSessionAction: String
    val relinkAction: String
    val activateAction: String

    // WebView login / link
    val linkTitleExisting: String
    val linkTitleEnroll: String
    val enrollAccountLabel: String
    val loadingPage: String
    fun loadingPagePct(p: Int): String
    val signInPrompt: String
    val enrollPrompt: String
    val replaceRiotMobilePrompt: String
    val replaceRiotMobileTitle: String
    val replaceRiotMobileText: String
    val replaceRiotMobileConfirm: String
    val linkingStatus: String
    val enrollingStatus: String
    val linkFailed: String
    fun pageLoadFailed(desc: String): String
    fun pageHttpError(code: Int): String
    val pageTooSlow: String
    val webFooter: String

    // App root / push dialog
    val flashNoLinkedSession: String
    val scanTitleSignIn: String
    val scanHintSignIn: String
    val scanInvalidSignIn: String
    val pushDialogTitle: String
    val pushAccountMissing: String
    val pushApproveQuestion: String
    val pushPrivacyNote: String

    // Core / Riot API & controller
    val accountNotFound: String
    val sessionNotLinked: String
    val sessionExpiredRelink: String
    val qrNotConfirmed: String
    val linkRejected: String
    fun activationRejected(code: Int): String
    fun alreadyActive(label: String): String
    fun activated(label: String): String
    fun linkedActive(name: String): String
    fun linkedInactive(name: String, reason: String): String
    fun enrolledActive(name: String): String
    fun enrolledInactive(name: String, reason: String): String
    fun riotRejected(code: Int): String
    fun riotAccountRejected(code: Int): String
    val errEmailMfaRequired: String
    val errRiotMobileAlreadyEnabled: String
    val errThirdPartyMfaEnabled: String
    val errRiotMobileDisableFailed: String
    val errAccountSession: String
    val errCsrfRejected: String
    fun enableMfaFailed(code: Int): String
    val errAccountAlreadyAdded: String
    val unknownError: String

    // Push approvals
    val responderIncomplete: String
    val responderAccountNotFound: String
    val responderApproved: String
    val responderDenied: String
    val responderFailed: String
    val mcsUnreachable: String
    val mcsLoginRejected: String
    val mcsClosed: String
    val mcsFrameTimeout: String
    val mcsHeartbeatTimeout: String
    val mcsConnectionClosed: String
    fun dnsResolveFailed(host: String): String
    val checkinFailed: String
    val gcmRegisterFailed: String
    val fcmInstallFailed: String
    val fcmRegisterFailed: String

    // Settings
    val settingsTitle: String
    val preferencesSection: String
    val pushApproval: String
    val pushApprovalSub: String
    val oledBlack: String
    val oledBlackSub: String
    val languageTitle: String
    val languageSearch: String
    val languageNoResults: String
    val accountsSubtitle: String
    val noAccounts: String
    val dangerZone: String
    val unlinkAll: String
    val privacyFooter: String
    val unlinkDialogTitle: String
    val unlinkDialogText: String
    val unlinkConfirm: String
    fun deleteAccountTitle(label: String): String
    fun deleteAccountText(label: String): String
    fun typeToConfirm(label: String): String
    val deleteConfirmHint: String
    fun deleteAccountCd(label: String): String
    val copyKeyAction: String
    val copyKeyDialogTitle: String
    val copyKeyDialogText: String
    val copyKeyConfirm: String
    val transferAction: String
    val transferDialogTitle: String
    val transferDialogText: String
    val transferConfirm: String

    // Backup
    val backupTitle: String
    val backupSubtitle: String
    val backupDriveSection: String
    val backupPasswordSection: String
    val backupLocalSection: String
    val backupDriveNotConnected: String
    val backupDriveConnected: String
    fun backupDriveConnectedAs(email: String): String
    val backupDriveConnect: String
    val backupDriveDisconnect: String
    val backupDriveSyncNow: String
    val backupDriveRestore: String
    val backupDriveSyncing: String
    val backupDriveNeverSynced: String
    fun backupLastSync(time: String): String
    val backupDriveNeedPassword: String
    val backupDriveReplaceCloud: String
    val backupDriveReplaceTitle: String
    val backupDriveReplaceText: String
    val backupDriveDisconnectTitle: String
    val backupDriveDisconnectText: String
    val backupDriveDisconnectConfirm: String
    val backupDriveConnectedToast: String
    val backupDriveDisconnectedToast: String
    val backupLocalNote: String
    val backupLocalBackupNow: String
    val backupLocalRestoreNow: String
    val backupLocalNever: String
    fun backupLocalLastBackup(time: String): String
    val backupLocalSaved: String
    val backupLocalSaveFailed: String
    val backupLocalReadFailed: String
    val backupPasswordNone: String
    val backupPasswordSaved: String
    val backupPasswordLocked: String
    val backupPasswordNote: String
    val backupSetPassword: String
    val backupChangePassword: String
    val backupForgetPassword: String
    val backupUnlockPassword: String
    val backupSetNewPassword: String
    val backupForgetTitle: String
    val backupForgetText: String
    val backupForgetConfirm: String
    val backupForgetToast: String
    val backupCreatePasswordTitle: String
    val backupCreatePasswordText: String
    val backupCreatePasswordReplaceText: String
    val backupChangePasswordTitle: String
    val backupChangePasswordText: String
    val backupUnlockTitle: String
    val backupUnlockText: String
    val backupPasswordCurrent: String
    val backupPasswordNew: String
    val backupPasswordConfirm: String
    val backupPasswordSave: String
    val backupPasswordSaveNew: String
    val backupPasswordSavedToast: String
    val backupPasswordChangedToast: String
    val backupPasswordUnlockedToast: String
    val backupPasswordTooShort: String
    val backupPasswordMismatch: String
    val backupPasswordWrong: String
    val backupRestorePasswordTitle: String
    val backupRestorePasswordText: String
    val backupRestorePasswordConfirm: String
    val backupWrongPasswordOrCorrupt: String
    val backupRestorePreviewTitle: String
    fun backupRestorePreviewText(accounts: Int, linked: Int, time: String): String
    fun backupRestoreOnDevice(count: Int): String
    fun backupRestoreAdds(count: Int): String
    fun backupRestoreDuplicates(count: Int): String
    val backupRestoreMerge: String
    val backupRestoreReplace: String
    val backupRestoreConfirm: String
    val backupRestoreDone: String
    val backupRestoreFailed: String
    val backupNoBackup: String
    val backupSyncSynced: String
    val backupSyncPulled: String
    val backupSyncAuthFailed: String
    val backupAuthNotConfigured: String
    val backupSyncNetworkFailed: String
    val backupSyncPasswordMismatch: String
    val backupSyncCorrupt: String
    val backupSyncNoKey: String
    val backupSyncGenericFailed: String
    val backupBusy: String

    // QR sign-in dialog
    val qrDialogTitle: String
    val qrDialogIntro: String
    val qrNoLinked: String
    val qrLoading: String
    val qrInfoError: String
    fun qrLocation(lat: Double, lon: Double): String
    val qrLocationUnavailable: String
    val qrRequestTime: String
    val qrUseAccount: String
    fun qrAccount(name: String): String
    val qrApproved: String
    val qrApproveFailed: String

    // Scanner
    val scannerDefaultInvalid: String
    val scannerPermissionTitle: String
    val scannerPermissionBody: String
    val scannerAllowCamera: String
    val scannerZoomHint: String
    val scannerTorchOn: String
    val scannerTorchOff: String
}
