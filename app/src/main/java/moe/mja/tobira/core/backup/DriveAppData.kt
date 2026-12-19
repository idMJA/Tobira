package moe.mja.tobira.core.backup

import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import java.io.IOException
import java.util.concurrent.TimeUnit

sealed class DriveException(message: String, cause: Throwable? = null) : Exception(message, cause) {
    class Unauthorized : DriveException("Google Drive authorization expired")
    class Http(val code: Int, message: String) : DriveException(message)
    class Network(cause: Throwable) : DriveException(cause.message ?: "Network error", cause)
    class NotFound : DriveException("Backup not found")
}

data class DriveFile(
    val id: String,
    val name: String,
    val modifiedTime: String?,
)

data class DriveDownload(
    val file: DriveFile,
    val text: String,
)

/**
 * Minimal Google Drive v3 REST client for the hidden `appDataFolder` space. Only the
 * `drive.appdata` scope is needed, so Tobira never sees the rest of the user's Drive.
 */
class DriveAppData(token: String) {
    private val auth = "Bearer $token"
    private val jsonMedia = "application/json; charset=utf-8".toMediaType()
    private val binMedia = "application/octet-stream".toMediaType()

    fun findBackup(): DriveFile? {
        val url = "$API/files".toHttpUrl().newBuilder()
            .addQueryParameter("spaces", "appDataFolder")
            .addQueryParameter("q", "name = '$FILE_NAME' and trashed = false")
            .addQueryParameter("orderBy", "modifiedTime desc")
            .addQueryParameter("pageSize", "10")
            .addQueryParameter("fields", "files(id,name,modifiedTime)")
            .build()
        val request = Request.Builder().url(url).header("Authorization", auth).get().build()
        val body = execute(request)
        val files = JSONObject(body).optJSONArray("files") ?: return null
        for (i in 0 until files.length()) {
            val f = files.optJSONObject(i) ?: continue
            val id = f.optString("id")
            if (id.isEmpty()) continue
            return DriveFile(
                id = id,
                name = f.optString("name", FILE_NAME),
                modifiedTime = f.optString("modifiedTime").takeIf { it.isNotBlank() },
            )
        }
        return null
    }

    fun download(fileId: String): DriveDownload {
        val url = "$API/files/${fileId.encodePath()}".toHttpUrl().newBuilder()
            .addQueryParameter("alt", "media")
            .build()
        val request = Request.Builder().url(url).header("Authorization", auth).get().build()
        val text = execute(request)
        return DriveDownload(DriveFile(fileId, FILE_NAME, null), text)
    }

    fun downloadWithMeta(file: DriveFile): DriveDownload {
        val dl = download(file.id)
        return DriveDownload(file, dl.text)
    }

    fun upload(fileId: String?, content: String): DriveFile {
        var id = fileId
        if (id == null) {
            val metaUrl = "$API/files".toHttpUrl().newBuilder()
                .addQueryParameter("fields", "id,name,modifiedTime")
                .build()
            val meta = JSONObject().apply {
                put("name", FILE_NAME)
                put("parents", org.json.JSONArray().put("appDataFolder"))
            }.toString()
            val create = Request.Builder()
                .url(metaUrl)
                .header("Authorization", auth)
                .post(meta.toRequestBody(jsonMedia))
                .build()
            val created = JSONObject(execute(create))
            id = created.optString("id")
            if (id.isEmpty()) throw DriveException.Http(500, "Google Drive did not return a file id")
        }
        val uploadUrl = "$UPLOAD/files/${id.encodePath()}".toHttpUrl().newBuilder()
            .addQueryParameter("uploadType", "media")
            .addQueryParameter("fields", "id,name,modifiedTime")
            .build()
        val request = Request.Builder()
            .url(uploadUrl)
            .header("Authorization", auth)
            .patch(content.toByteArray(Charsets.UTF_8).toRequestBody(binMedia))
            .build()
        val uploaded = JSONObject(execute(request))
        return DriveFile(
            id = uploaded.optString("id", id),
            name = uploaded.optString("name", FILE_NAME),
            modifiedTime = uploaded.optString("modifiedTime").takeIf { it.isNotBlank() },
        )
    }

    fun delete(fileId: String) {
        val url = "$API/files/${fileId.encodePath()}".toHttpUrl()
        val request = Request.Builder().url(url).header("Authorization", auth).delete().build()
        execute(request)
    }

    private fun String.encodePath(): String = java.net.URLEncoder.encode(this, "UTF-8").replace("+", "%20")

    private fun execute(request: Request): String {
        val response = try {
            http.newCall(request).execute()
        } catch (e: IOException) {
            throw DriveException.Network(e)
        }
        response.use { resp ->
            val body = resp.body?.string().orEmpty()
            if (resp.code == 401) throw DriveException.Unauthorized()
            if (!resp.isSuccessful) {
                val message = runCatching { JSONObject(body).optString("error") }.getOrNull()
                    ?.takeIf { it.isNotBlank() } ?: "HTTP ${resp.code}"
                throw DriveException.Http(resp.code, message)
            }
            return body
        }
    }

    companion object {
        const val FILE_NAME = "tobira-backup.tobira"
        private const val API = "https://www.googleapis.com/drive/v3"
        private const val UPLOAD = "https://www.googleapis.com/upload/drive/v3"
        const val ABOUT_URL = "https://www.googleapis.com/drive/v3/about?fields=user(emailAddress)"

        internal val http: OkHttpClient = OkHttpClient.Builder()
            .connectTimeout(15, TimeUnit.SECONDS)
            .readTimeout(30, TimeUnit.SECONDS)
            .writeTimeout(30, TimeUnit.SECONDS)
            .build()
    }
}
