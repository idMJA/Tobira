package moe.mja.tobira.core.riot

/**
 * Client identifiers used to register for push as the official Riot Mobile client. They are
 * extracted from Riot's Android app and contain no user secrets; if Riot rotates them, update
 * this file. Tobira is not affiliated with or endorsed by Riot Games.
 */
object RiotConfig {
    const val FIREBASE_PROJECT_ID = "leagueconnect-1f13a"
    const val FIREBASE_APP_ID = "1:595870631183:android:cdbf60becd73557e"
    const val FIREBASE_API_KEY = "AIzaSyCxhfh9jZtDD2KBUUO6d7HySuzG4xjdR4o"
    const val FIREBASE_SENDER_ID = "595870631183"
    const val ANDROID_PACKAGE = "com.riotgames.mobile.leagueconnect"
    const val ANDROID_CERT_SHA1 = "BB8C141D6E2CCE36551021FB3CD05188EF4D03F2"

    const val CHROME_VERSION = "94.0.4606.51"
    const val BROWSER_PACKAGE = "org.chromium.linux"
    const val SDK_VERSION = "w:0.6.6"
    const val AUTH_VERSION = "FIS_v2"

    const val MCS_HOST = "mtalk.google.com"
    const val MCS_PORTS = "5228,5229,5230"
    const val MCS_VERSION = 41

    const val GCM_SERVER_KEY_B64 =
        "BDOU99-h67HcA6JeFXHbSNMu7e2yNNu3RzoMj8TM4W88jITfq7ZmPvIM1Iv-4_l2LxQcYwhqby2xGpWwzjfAnG4"
}
