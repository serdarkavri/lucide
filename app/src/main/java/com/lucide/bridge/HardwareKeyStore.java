package com.lucide.bridge;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;

import java.nio.charset.StandardCharsets;
import java.security.KeyStore;
import java.util.Arrays;

import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/**
 * Wraps the BIP-39 recovery seed with an Android Keystore backed AES-256-GCM key.
 *
 * <p>The 256-bit AES key never leaves the {@code AndroidKeyStore} (hardware
 * backed when the device offers StrongBox/TEE). Only the AES-GCM ciphertext of
 * the seed is persisted; the plaintext seed is never written to
 * {@link SharedPreferences} or logs.
 */
public final class HardwareKeyStore {
    private static final String ANDROID_KEYSTORE = "AndroidKeyStore";
    private static final String KEY_ALIAS = "lucide_master_seed_key";
    private static final String PREFS_NAME = "lucide_secure_store";
    private static final String SEED_CIPHERTEXT_KEY = "seed_ciphertext";
    private static final int GCM_TAG_BITS = 128;
    private static final int IV_BYTES = 12;

    private final Context context;

    public HardwareKeyStore(Context context) {
        this.context = context.getApplicationContext();
    }

    /** Returns true when an encrypted seed is present. */
    public boolean hasSeed() {
        return prefs().contains(SEED_CIPHERTEXT_KEY);
    }

    /**
     * Encrypts the mnemonic with the Keystore AES key and stores the
     * {@code iv || ciphertext} blob (Base64) in private prefs.
     *
     * @return true on success, false on any Keystore/crypto failure
     */
    public boolean saveEncryptedSeed(String mnemonic) {
        try {
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
            cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey());
            byte[] iv = cipher.getIV();
            byte[] ciphertext = cipher.doFinal(mnemonic.getBytes(StandardCharsets.UTF_8));
            byte[] payload = new byte[iv.length + ciphertext.length];
            System.arraycopy(iv, 0, payload, 0, iv.length);
            System.arraycopy(ciphertext, 0, payload, iv.length, ciphertext.length);
            String encoded = Base64.encodeToString(payload, Base64.NO_WRAP);
            prefs().edit().putString(SEED_CIPHERTEXT_KEY, encoded).apply();
            return true;
        } catch (Exception e) {
            return false;
        }
    }

    /** Decrypts and returns the stored mnemonic, or null when absent/corrupt. */
    public String loadEncryptedSeed() {
        String encoded = prefs().getString(SEED_CIPHERTEXT_KEY, null);
        if (encoded == null) {
            return null;
        }
        try {
            byte[] payload = Base64.decode(encoded, Base64.NO_WRAP);
            byte[] iv = Arrays.copyOfRange(payload, 0, IV_BYTES);
            byte[] ciphertext = Arrays.copyOfRange(payload, IV_BYTES, payload.length);
            Cipher cipher = Cipher.getInstance("AES/GCM/NoPadding");
            cipher.init(
                    Cipher.DECRYPT_MODE,
                    getOrCreateKey(),
                    new GCMParameterSpec(GCM_TAG_BITS, iv)
            );
            return new String(cipher.doFinal(ciphertext), StandardCharsets.UTF_8);
        } catch (Exception e) {
            return null;
        }
    }

    /** Removes the stored encrypted seed (used before an account restore). */
    public boolean deleteSeed() {
        return prefs().edit().remove(SEED_CIPHERTEXT_KEY).commit();
    }

    private SecretKey getOrCreateKey() throws Exception {
        KeyStore keyStore = KeyStore.getInstance(ANDROID_KEYSTORE);
        keyStore.load(null);
        SecretKey existing = (SecretKey) keyStore.getKey(KEY_ALIAS, null);
        if (existing != null) {
            return existing;
        }
        KeyGenerator generator =
                KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE);
        generator.init(
                new KeyGenParameterSpec.Builder(
                        KEY_ALIAS,
                        KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT
                )
                        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                        .setKeySize(256)
                        .build()
        );
        return generator.generateKey();
    }

    private SharedPreferences prefs() {
        return context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE);
    }
}
