package com.lucide.viewmodel

import android.content.SharedPreferences
import com.lucide.data.Chat
import com.lucide.data.ChatKind
import com.lucide.ui.theme.LucideExpressiveAccent
import com.lucide.ui.theme.LucideUiStyle
import uniffi.lucide_core.TransportMode

/** Ana yuzen alt gezinme cubugunun 4 sekmesi (Nagram X referans duzeni). */
enum class MainTab {
    CHATS,
    CONTACTS,
    SETTINGS,
    PROFILE,
}

/**
 * SharedPreferences tabanli uygulama ayar deposu (AppViewModel'den ayristirildi).
 */
internal class AppSettingsStore(private val prefs: SharedPreferences) {
    fun loadSecureScreen(): Boolean = prefs.getBoolean(KEY_SECURE_SCREEN, true)
    fun saveSecureScreen(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_SECURE_SCREEN, enabled).apply()
    }

    fun loadIncognitoKeyboard(): Boolean = prefs.getBoolean(KEY_INCOGNITO_KEYBOARD, true)
    fun saveIncognitoKeyboard(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_INCOGNITO_KEYBOARD, enabled).apply()
    }

    fun loadPresence(): Boolean = prefs.getBoolean(KEY_PRESENCE_ENABLED, true)
    fun savePresence(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_PRESENCE_ENABLED, enabled).apply()
    }

    fun loadUiStyle(): LucideUiStyle = prefs.getString(KEY_UI_STYLE, null)
        ?.let { runCatching { LucideUiStyle.valueOf(it) }.getOrNull() }
        ?: LucideUiStyle.LIQUID_GLASS

    fun saveUiStyle(style: LucideUiStyle) {
        prefs.edit().putString(KEY_UI_STYLE, style.name).apply()
    }

    fun loadExpressiveAccent(): LucideExpressiveAccent = prefs.getString(KEY_EXPRESSIVE_ACCENT, null)
        ?.let { runCatching { LucideExpressiveAccent.valueOf(it) }.getOrNull() }
        ?: LucideExpressiveAccent.AZURE

    fun saveExpressiveAccent(accent: LucideExpressiveAccent) {
        prefs.edit().putString(KEY_EXPRESSIVE_ACCENT, accent.name).apply()
    }

    fun loadNotificationsEnabled(): Boolean = prefs.getBoolean(KEY_NOTIFICATIONS_ENABLED, true)
    fun saveNotificationsEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_NOTIFICATIONS_ENABLED, enabled).apply()
    }

    fun loadNotificationPreviewEnabled(): Boolean = prefs.getBoolean(KEY_NOTIFICATION_PREVIEW, false)
    fun saveNotificationPreviewEnabled(enabled: Boolean) {
        prefs.edit().putBoolean(KEY_NOTIFICATION_PREVIEW, enabled).apply()
    }

    fun loadTransportMode(): TransportMode = prefs.getString(KEY_TRANSPORT_MODE, null)
        ?.let { runCatching { TransportMode.valueOf(it) }.getOrNull() }
        ?: TransportMode.DIRECT_P2P

    fun saveTransportMode(mode: TransportMode) {
        prefs.edit().putString(KEY_TRANSPORT_MODE, mode.name).apply()
    }

    fun loadServiceNodes(): List<String> = normalizeServiceNodeIds(
        prefs.getString(KEY_SERVICE_NODES, "").orEmpty().split(','),
    )

    fun saveServiceNodes(nodes: List<String>) {
        prefs.edit().putString(KEY_SERVICE_NODES, nodes.joinToString(",")).apply()
    }

    fun loadRegisteredUsername(): String? = prefs.getString(KEY_REGISTERED_USERNAME, null)
        ?.trim()
        ?.takeIf { it.isNotEmpty() }

    fun saveRegisteredUsername(name: String?) {
        prefs.edit().putString(KEY_REGISTERED_USERNAME, name).apply()
    }

    companion object {
        const val PREFS_NAME = "lucide_prefs"
        private const val KEY_SECURE_SCREEN = "secure_screen_enabled"
        private const val KEY_INCOGNITO_KEYBOARD = "incognito_keyboard_enabled"
        private const val KEY_PRESENCE_ENABLED = "presence_enabled"
        private const val KEY_UI_STYLE = "ui_style"
        private const val KEY_EXPRESSIVE_ACCENT = "expressive_accent"
        private const val KEY_NOTIFICATIONS_ENABLED = "notifications_enabled"
        private const val KEY_NOTIFICATION_PREVIEW = "notification_preview_enabled"
        private const val KEY_TRANSPORT_MODE = "transport_mode"
        private const val KEY_SERVICE_NODES = "service_nodes"
        private const val KEY_REGISTERED_USERNAME = "registered_username"
        internal val ACCOUNT_ID_REGEX = Regex("^[0-9a-fA-F]{64}$")
    }
}

internal fun normalizeServiceNodeIds(rawIds: Iterable<String>): List<String> = rawIds
    .map { it.trim().lowercase() }
    .filter { AppSettingsStore.ACCOUNT_ID_REGEX.matches(it) }
    .distinct()

internal fun formatSendErrorMessage(error: Throwable): String {
    val raw = (error.message ?: error.javaClass.simpleName)
        .replace('\n', ' ')
        .trim()
    val lower = raw.lowercase()
    return when {
        "timed out" in lower || "timeout" in lower ->
            "Eş yanıt vermedi (çevrimdışı olabilir). Mesaj kuyruğa alındı; tekrar deneyebilirsiniz."
        "unreachable" in lower || "connect" in lower ->
            "Eşe ulaşılamıyor. Mesaj kuyruğa alındı; eş çevrimiçi olunca tekrar deneyin."
        "channel" in lower && "owner" in lower ->
            "Bu kanalda yalnızca kanal sahibi yayın yapabilir."
        "topic not joined" in lower ->
            "Grup/kanal topic oturumu açık değil; lütfen yeniden katılın."
        raw.isBlank() -> "Gönderim başarısız oldu; mesaj kuyrukta bekliyor."
        else -> "Gönderilemedi: ${raw.take(140)}"
    }
}

internal fun validateNewChatInput(
    kind: ChatKind,
    input: String,
    chats: List<Chat>,
    ownAccountId: String?,
): String? = when (kind) {
    ChatKind.CONTACT -> {
        val hex = input.lowercase()
        when {
            hex.length != 64 || !AppSettingsStore.ACCOUNT_ID_REGEX.matches(hex) ->
                "Account ID 64 karakterlik hex (0-9, a-f) veya @kullanıcıadı olmalıdır."
            ownAccountId != null && hex == ownAccountId.lowercase() ->
                "Kendi Account ID'nizi ekleyemezsiniz; notlarınız için Kayıtlı Mesajlar'ı kullanın."
            chats.any { it.kind == ChatKind.CONTACT && it.accountId.equals(hex, ignoreCase = true) } ->
                "Bu Account ID zaten sohbet listenizde."
            else -> null
        }
    }
    ChatKind.GROUP -> when {
        input.isEmpty() -> "Grup adı boş olamaz."
        input.length > 64 -> "Grup adı en fazla 64 karakter olabilir."
        else -> null
    }
    ChatKind.CHANNEL -> when {
        input.isEmpty() -> "Kanal adı boş olamaz."
        input.length > 64 -> "Kanal adı en fazla 64 karakter olabilir."
        else -> null
    }
    ChatKind.SAVED -> null
}
