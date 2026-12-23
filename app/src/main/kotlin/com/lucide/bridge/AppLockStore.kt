package com.lucide.bridge

import android.content.Context
import android.util.Base64
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.PBEKeySpec

/**
 * Faz 8.1: Sifir Play Services / sifir harici kutuphane ile cihaz ici 6 haneli gizlilik PIN deposu.
 * PBKDF2WithHmacSHA256 (120.000 iterasyon, 16-bayt rastgele tuz, sabit zamanli karsilastirma).
 */
object AppLockStore {
    private const val PREFS_NAME = "lucide_app_lock_prefs"
    private const val KEY_SALT = "pin_salt_b64"
    private const val KEY_HASH = "pin_hash_b64"
    private const val ITERATIONS = 120_000
    private const val KEY_BITS = 256

    fun isPinConfigured(context: Context): Boolean {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return !prefs.getString(KEY_SALT, null).isNullOrBlank() &&
            !prefs.getString(KEY_HASH, null).isNullOrBlank()
    }

    fun setPin(context: Context, pin: String) {
        require(pin.length == 6 && pin.all { it.isDigit() }) { "PIN 6 rakam olmalıdır" }
        val salt = ByteArray(16).also { SecureRandom().nextBytes(it) }
        val hash = derive(pin, salt)
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_SALT, Base64.encodeToString(salt, Base64.NO_WRAP))
            .putString(KEY_HASH, Base64.encodeToString(hash, Base64.NO_WRAP))
            .apply()
        hash.fill(0)
    }

    fun verifyPin(context: Context, pin: String): Boolean {
        if (pin.length != 6 || !pin.all { it.isDigit() }) return false
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val saltB64 = prefs.getString(KEY_SALT, null) ?: return false
        val hashB64 = prefs.getString(KEY_HASH, null) ?: return false
        val salt = runCatching { Base64.decode(saltB64, Base64.NO_WRAP) }.getOrNull() ?: return false
        val expected = runCatching { Base64.decode(hashB64, Base64.NO_WRAP) }.getOrNull() ?: return false
        val candidate = derive(pin, salt)
        return try {
            MessageDigest.isEqual(candidate, expected)
        } finally {
            candidate.fill(0)
        }
    }

    fun clearPin(context: Context) {
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .remove(KEY_SALT)
            .remove(KEY_HASH)
            .apply()
    }

    private fun derive(pin: String, salt: ByteArray): ByteArray {
        val chars = pin.toCharArray()
        val spec = PBEKeySpec(chars, salt, ITERATIONS, KEY_BITS)
        return try {
            SecretKeyFactory.getInstance("PBKDF2WithHmacSHA256")
                .generateSecret(spec)
                .encoded
        } finally {
            spec.clearPassword()
            chars.fill('\u0000')
        }
    }
}
