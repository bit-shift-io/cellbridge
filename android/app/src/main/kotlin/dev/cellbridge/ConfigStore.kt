package dev.cellbridge

import android.content.Context
import android.content.SharedPreferences
import android.util.Log
import androidx.security.crypto.EncryptedSharedPreferences
import androidx.security.crypto.MasterKey
import java.io.IOException
import java.security.GeneralSecurityException

/**
 * Persists the bridge configuration as a single record.
 *
 * [read] returns the whole record, or `null` when nothing is stored. [write]
 * *replaces* the record. Implementations are deliberately small so the channel
 * handler can be tested against an in-memory fake: production uses
 * [EncryptedConfigStore], which needs the Android Keystore.
 */
interface ConfigStore {
    /** The stored record, or `null` when the store is empty. */
    fun read(): Map<String, Any?>?

    /** Replaces the stored record with [value]. */
    fun write(value: Map<String, Any?>)
}

/**
 * A [ConfigStore] over a [SharedPreferences] instance.
 *
 * This is the record <-> key/value mapping, separated from *how* the
 * preferences are created. Production hands it the encrypted store
 * ([EncryptedConfigStore]); tests hand it a plain in-memory instance so the
 * mapping can be exercised without the Keystore.
 *
 * It stores each field under its own key. The preshared key is written only when
 * non-blank and removed otherwise, so "unset" round-trips as an *absent* key
 * rather than an empty string. [write] replaces every known key, so a second
 * write never leaves a previous write's field behind.
 */
class SharedPrefsConfigStore(private val prefs: SharedPreferences) : ConfigStore {

    override fun read(): Map<String, Any?>? {
        if (!prefs.contains(KEY_PRIVATE_KEY)) {
            return null
        }
        val record = mutableMapOf<String, Any?>()
        record["privateKey"] = prefs.getString(KEY_PRIVATE_KEY, null)
        record["address"] = prefs.getString(KEY_ADDRESS, null)
        record["peerPublicKey"] = prefs.getString(KEY_PEER_PUBLIC_KEY, null)
        prefs.getString(KEY_PRESHARED_KEY, null)
            ?.takeIf { it.isNotEmpty() }
            ?.let { record["presharedKey"] = it }
        record["endpoint"] = prefs.getString(KEY_ENDPOINT, null)
        record["mtu"] = prefs.getInt(KEY_MTU, 0)
        return record
    }

    override fun write(value: Map<String, Any?>) {
        val editor = prefs.edit()
        editor.putString(KEY_PRIVATE_KEY, value["privateKey"] as? String)
        editor.putString(KEY_ADDRESS, value["address"] as? String)
        editor.putString(KEY_PEER_PUBLIC_KEY, value["peerPublicKey"] as? String)
        editor.putString(KEY_ENDPOINT, value["endpoint"] as? String)

        val presharedKey = value["presharedKey"] as? String
        if (presharedKey.isNullOrEmpty()) {
            editor.remove(KEY_PRESHARED_KEY)
        } else {
            editor.putString(KEY_PRESHARED_KEY, presharedKey)
        }

        editor.putInt(KEY_MTU, (value["mtu"] as? Number)?.toInt() ?: 0)
        editor.commit()
    }

    companion object {
        const val KEY_PRIVATE_KEY = "privateKey"
        const val KEY_ADDRESS = "address"
        const val KEY_PEER_PUBLIC_KEY = "peerPublicKey"
        const val KEY_PRESHARED_KEY = "presharedKey"
        const val KEY_ENDPOINT = "endpoint"
        const val KEY_MTU = "mtu"
    }
}

/**
 * The production [ConfigStore]: a [SharedPrefsConfigStore] over
 * `EncryptedSharedPreferences`, so the WireGuard private key is not readable at
 * rest.
 *
 * There is deliberately **no plaintext fallback**. If the encrypted store cannot
 * be opened (no Keystore, corrupt master key), construction throws rather than
 * degrading to an unencrypted file: a bridge that silently stored its private
 * key in the clear would be worse than one that refuses to start.
 *
 * The Keystore means this cannot be constructed under Robolectric; only the
 * mapping it delegates to is unit-tested (see `ConfigStoreTest`).
 */
class EncryptedConfigStore(context: Context) : ConfigStore {

    private val delegate = SharedPrefsConfigStore(openEncryptedPreferences(context))

    override fun read(): Map<String, Any?>? = delegate.read()

    override fun write(value: Map<String, Any?>) = delegate.write(value)
}

/** The stable file backing the encrypted store. */
private const val ENCRYPTED_PREFS_FILE = "dev.cellbridge.settings"

/**
 * Open the encrypted preferences, or fail loudly.
 *
 * No `catch` falls back to an unencrypted store; the only handling is to wrap
 * the platform exception in one that names the failure. The wrapped message
 * carries no configuration values.
 */
internal fun openEncryptedPreferences(context: Context): SharedPreferences {
    try {
        @Suppress("DEPRECATION") // EncryptedSharedPreferences is the ruled-in store.
        val masterKey =
            MasterKey.Builder(context)
                .setKeyScheme(MasterKey.KeyScheme.AES256_GCM)
                .build()

        @Suppress("DEPRECATION")
        return EncryptedSharedPreferences.create(
            context,
            ENCRYPTED_PREFS_FILE,
            masterKey,
            EncryptedSharedPreferences.PrefKeyEncryptionScheme.AES256_SIV,
            EncryptedSharedPreferences.PrefValueEncryptionScheme.AES256_GCM,
        )
    } catch (e: GeneralSecurityException) {
        throw IllegalStateException("could not open the encrypted settings store", e)
    } catch (e: IOException) {
        throw IllegalStateException("could not open the encrypted settings store", e)
    }
}
