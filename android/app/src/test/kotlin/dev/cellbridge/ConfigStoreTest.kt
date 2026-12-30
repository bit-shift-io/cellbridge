package dev.cellbridge

import android.content.Context
import android.content.SharedPreferences
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/**
 * The record <-> key/value mapping of [SharedPrefsConfigStore], which the
 * encrypted store delegates to. The keys are the ones every earlier version
 * wrote, so a phone upgraded in place keeps its saved configuration.
 *
 * `EncryptedSharedPreferences` needs the real Keystore and cannot run under
 * Robolectric, so only the mapping is tested here; the encryption wrapper is a
 * device matter.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35])
class ConfigStoreTest {

    // ------------------------------------------------------------------
    // SharedPrefsConfigStore: the mapping the encrypted store delegates to
    // ------------------------------------------------------------------

    @Test
    fun sharedPrefs_store_reads_null_when_empty() {
        assertNull(prefsStore("empty").read())
    }

    @Test
    fun sharedPrefs_store_round_trips_a_full_record() {
        val prefs = plainPrefs("round-trip")
        val store = SharedPrefsConfigStore(prefs)

        store.write(fullRecord(preshared = true))

        assertEquals(
            mapOf(
                "privateKey" to PRIVATE_KEY,
                "address" to "10.7.0.2/24",
                "peerPublicKey" to PEER_PUBLIC_KEY,
                "presharedKey" to PRESHARED_KEY,
                "endpoint" to "192.0.2.1:51820",
                "mtu" to 1420,
            ),
            store.read(),
        )
    }

    @Test
    fun sharedPrefs_store_omits_an_unset_preshared_key() {
        val store = prefsStore("omit-psk")

        store.write(fullRecord(preshared = false))

        val record = store.read()!!
        assertFalse("the key must be absent, not an empty string", record.containsKey("presharedKey"))
    }

    /**
     * The exact regression the "replace, not append" rule guards: a second write
     * without a preshared key must remove the first write's key, and change every
     * other field in place.
     */
    @Test
    fun sharedPrefs_store_write_replaces_the_record() {
        val store = prefsStore("replace")
        store.write(fullRecord(preshared = true))

        val replacement = mapOf(
            "privateKey" to PRIVATE_KEY,
            "address" to "10.9.0.2/24",
            "peerPublicKey" to PEER_PUBLIC_KEY,
            "endpoint" to "198.51.100.7:51820",
            "mtu" to 1280,
        )
        store.write(replacement)

        assertEquals(replacement, store.read())
    }

    @Test
    fun sharedPrefs_store_keeps_mtu_an_integer_on_read() {
        val store = prefsStore("mtu-int")
        store.write(fullRecord())

        assertTrue("mtu must read back as an Int", store.read()!!["mtu"] is Int)
    }

    // ------------------------------------------------------------------
    // Fixtures
    // ------------------------------------------------------------------

    private fun fullRecord(preshared: Boolean = true): Map<String, Any?> = buildMap {
        put("privateKey", PRIVATE_KEY)
        put("address", "10.7.0.2/24")
        put("peerPublicKey", PEER_PUBLIC_KEY)
        if (preshared) {
            put("presharedKey", PRESHARED_KEY)
        }
        put("endpoint", "192.0.2.1:51820")
        put("mtu", 1420)
    }

    private fun plainPrefs(name: String): SharedPreferences =
        RuntimeEnvironment.getApplication().getSharedPreferences(name, Context.MODE_PRIVATE)

    private fun prefsStore(name: String): SharedPrefsConfigStore {
        val prefs = plainPrefs(name)
        prefs.edit().clear().commit()
        return SharedPrefsConfigStore(prefs)
    }

    private companion object {
        val PRIVATE_KEY = "A".repeat(43) + "="
        val PEER_PUBLIC_KEY = "B".repeat(43) + "="
        val PRESHARED_KEY = "C".repeat(43) + "="
    }
}
