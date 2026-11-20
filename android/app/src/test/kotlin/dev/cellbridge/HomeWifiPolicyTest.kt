package dev.cellbridge

import android.content.Context
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

@RunWith(RobolectricTestRunner::class)
class HomeWifiPolicyTest {
    @Test fun wildcard_list_is_case_insensitive_and_other_characters_are_literal() {
        assertTrue(HomeWifiPolicy.matches("spud*", "SPUD_5"))
        assertTrue(HomeWifiPolicy.matches("spud*", "spud"))
        assertTrue(HomeWifiPolicy.matches(" spud*, , other-home ", "other-home"))
        assertFalse(HomeWifiPolicy.matches("spud*", "public"))
        assertFalse(HomeWifiPolicy.matches("spud", "spud_5"))
        assertTrue(HomeWifiPolicy.matches("home.[5]", "home.[5]"))
        assertFalse(HomeWifiPolicy.matches("home.[5]", "homeX5"))
    }

    @Test fun blank_or_unknown_names_never_match_even_a_wildcard() {
        for (ssid in listOf(null, "", "<unknown ssid>", "\"<unknown ssid>\"")) {
            assertFalse(HomeWifiPolicy.matches("*", ssid))
        }
        assertFalse(HomeWifiPolicy.matches(" , ", "spud"))
        assertTrue(HomeWifiPolicy.matches("spud*", "\"spud_5\""))
    }

    @Test fun separate_preferences_preserve_explicit_blank_and_default_only_when_missing() {
        val context = RuntimeEnvironment.getApplication()
        val prefs = context.getSharedPreferences("home-policy-test", Context.MODE_PRIVATE)
        prefs.edit().clear().commit()
        val store = HomeWifiStore(prefs)
        assertEquals("spud*", store.patterns)
        store.patterns = ""
        assertEquals("", HomeWifiStore(prefs).patterns)
        store.patterns = "spud*, cabin"
        assertEquals("spud*, cabin", HomeWifiStore(prefs).patterns)
    }
}
