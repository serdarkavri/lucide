package com.lucide.bridge

import android.content.Context
import android.util.Base64
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.SecretKeyFactory
import javax.crypto.spec.PBEKeySpec

/** PIN doğrulama ve kaba kuvvet bekleme sonucu. */
data class PinVerifyResult(
    val success: Boolean,
    val lockoutRemainingMs: Long = 0L,
    val failedAttempts: Int = 0,
)

/**
 * Faz 8.1 / 9: Sifir Play Services / sifir harici kutuphane ile cihaz ici 6 haneli gizlilik PIN deposu.
 * PBKDF2WithHmacSHA256 (120.000 iterasyon, 16-bayt rastgele tuz, sabit zamanli karsilastirma)
 * ve ardisik hatali denemelerde ustel bekleme (brute-force korumasi).
 */
object AppLockStore {
    private const val PREFS_NAME = "lucide_app_lock_prefs"
    private const val KEY_SALT = "pin_salt_b64"
    private const val KEY_HASH = "pin_hash_b64"
    private const val KEY_FAILED_ATTEMPTS = "pin_failed_attempts"
    private const val KEY_LOCKOUT_UNTIL_MS = "pin_lockout_until_ms"
    private const val ITERATIONS = 120_000
    private const val KEY_BITS = 256
    private const val MAX_LOCKOUT_MS = 15L * 60L * 1000L

    fun isPinConfigured(context: Context): Boolean {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        return !prefs.getString(KEY_SALT, null).isNullOrBlank() &&
            !prefs.getString(KEY_HASH, null).isNullOrBlank()
    }

    fun getLockoutRemainingMs(context: Context): Long {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val until = prefs.getLong(KEY_LOCKOUT_UNTIL_MS, 0L)
        if (until <= 0L) return 0L
        val now = System.currentTimeMillis()
        val remaining = until - now
        if (remaining <= 0L) return 0L
        if (remaining > MAX_LOCKOUT_MS) {
            prefs.edit().putLong(KEY_LOCKOUT_UNTIL_MS, now + MAX_LOCKOUT_MS).apply()
            return MAX_LOCKOUT_MS
        }
        return remaining
    }

    fun setPin(context: Context, pin: String) {
        require(pin.length == 6 && pin.all { it.isDigit() }) { "PIN 6 rakam olmalıdır" }
        val salt = ByteArray(16).also { SecureRandom().nextBytes(it) }
        val hash = derive(pin, salt)
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_SALT, Base64.encodeToString(salt, Base64.NO_WRAP))
            .putString(KEY_HASH, Base64.encodeToString(hash, Base64.NO_WRAP))
            .remove(KEY_FAILED_ATTEMPTS)
            .remove(KEY_LOCKOUT_UNTIL_MS)
            .apply()
        hash.fill(0)
    }

    fun verifyPinWithLockout(context: Context, pin: String): PinVerifyResult {
        val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val existingAttempts = prefs.getInt(KEY_FAILED_ATTEMPTS, 0)
        val lockoutRemaining = getLockoutRemainingMs(context)
        if (lockoutRemaining > 0L) {
            return PinVerifyResult(
                success = false,
                lockoutRemainingMs = lockoutRemaining,
                failedAttempts = existingAttempts,
            )
        }
        if (pin.length != 6 || !pin.all { it.isDigit() }) {
            return PinVerifyResult(success = false, lockoutRemainingMs = 0L, failedAttempts = existingAttempts)
        }
        val saltB64 = prefs.getString(KEY_SALT, null) ?: return PinVerifyResult(false)
        val hashB64 = prefs.getString(KEY_HASH, null) ?: return PinVerifyResult(false)
        val salt = runCatching { Base64.decode(saltB64, Base64.NO_WRAP) }.getOrNull() ?: return PinVerifyResult(false)
        val expected = runCatching { Base64.decode(hashB64, Base64.NO_WRAP) }.getOrNull() ?: return PinVerifyResult(false)
        val candidate = derive(pin, salt)
        val matched = try {
            MessageDigest.isEqual(candidate, expected)
        } finally {
            candidate.fill(0)
        }
        if (matched) {
            prefs.edit()
                .remove(KEY_FAILED_ATTEMPTS)
                .remove(KEY_LOCKOUT_UNTIL_MS)
                .apply()
            return PinVerifyResult(success = true)
        }
        val attempts = existingAttempts + 1
        val cooldownMs = lockoutDurationMs(attempts)
        val editor = prefs.edit().putInt(KEY_FAILED_ATTEMPTS, attempts)
        if (cooldownMs > 0L) {
            editor.putLong(KEY_LOCKOUT_UNTIL_MS, System.currentTimeMillis() + cooldownMs)
        }
        editor.apply()
        return PinVerifyResult(
            success = false,
            lockoutRemainingMs = cooldownMs,
            failedAttempts = attempts,
        )
    }

    fun verifyPin(context: Context, pin: String): Boolean =
        verifyPinWithLockout(context, pin).success

    fun clearPin(context: Context) {
        context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .remove(KEY_SALT)
            .remove(KEY_HASH)
            .remove(KEY_FAILED_ATTEMPTS)
            .remove(KEY_LOCKOUT_UNTIL_MS)
            .apply()
    }

    internal fun isValidPin(pin: String): Boolean =
        pin.length == 6 && pin.all { it.isDigit() }

    internal fun lockoutDurationMs(attempts: Int): Long = when {
        attempts >= 8 -> MAX_LOCKOUT_MS
        attempts == 7 -> 5L * 60L * 1000L
        attempts == 6 -> 60L * 1000L
        attempts == 5 -> 30L * 1000L
        else -> 0L
    }

    internal fun deriveKey(pin: String, salt: ByteArray): ByteArray = derive(pin, salt)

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
