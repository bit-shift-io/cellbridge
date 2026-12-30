package dev.cellbridge

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** The request the app's core sends is checked once here and again by the core. */
@RunWith(RobolectricTestRunner::class)
class SetupInputTest {
    private val key = "A".repeat(43) + "="

    private fun register(extra: String = "") =
        """{"username":"root","password":"pw","priority":2,"phonePublicKey":"$key","phoneChoice":null$extra}"""

    private fun parse(json: String, host: String = "192.168.1.1", port: Int = 22) = SetupInput.parse(host, port, json)

    @Test fun a_register_request_is_accepted_with_or_without_a_name() {
        parse(register())
        parse(register(""","phoneName":"Pixel-8""""))
    }

    @Test fun a_name_the_router_cannot_store_is_refused() {
        assertThrows(IllegalArgumentException::class.java) { parse(register(""","phoneName":"bad name!"""")) }
        assertThrows(IllegalArgumentException::class.java) { parse(register(""","phoneName":"${"a".repeat(65)}"""")) }
    }

    @Test fun add_replace_and_repair_choices_are_accepted_and_anything_else_is_not() {
        for (choice in listOf("new", "wg0", "wg7", "repair-wg1")) {
            parse(register().replace("\"phoneChoice\":null", "\"phoneChoice\":\"$choice\""))
        }
        for (choice in listOf("wg8", "repair-wg9", "repair-", "repair-eth0", "../wg0")) {
            assertThrows(choice, IllegalArgumentException::class.java) {
                parse(register().replace("\"phoneChoice\":null", "\"phoneChoice\":\"$choice\""))
            }
        }
    }

    @Test fun a_register_request_still_needs_a_key_and_a_priority() {
        assertThrows(IllegalArgumentException::class.java) { parse("""{"username":"root","password":"pw","priority":2,"phonePublicKey":"short"}""") }
        assertThrows(IllegalArgumentException::class.java) { parse("""{"username":"root","password":"pw","priority":11,"phonePublicKey":"$key"}""") }
    }

    @Test fun the_phones_screen_needs_neither_a_key_nor_a_priority_but_still_a_login() {
        val input = parse("""{"username":"root","password":"pw","mode":"phones","edit":null,"expectedFingerprint":null}""")
        assertEquals("phones", input.request.getString("mode"))
        assertThrows(IllegalArgumentException::class.java) { parse("""{"username":"","password":"pw","mode":"phones"}""") }
    }

    @Test fun the_request_reaches_the_core_with_every_field_it_was_given() {
        val sent = parse("""{"username":"root","password":"pw","mode":"phones","edit":{"kind":"update","interface":"wg1","priority":3,"name":"Tablet"}}""")
        assertEquals("wg1", sent.request.getJSONObject("edit").getString("interface"))
    }

    @Test fun a_bad_router_address_or_port_is_refused() {
        assertThrows(IllegalArgumentException::class.java) { parse(register(), host = "bad host") }
        assertThrows(IllegalArgumentException::class.java) { parse(register(), port = 70000) }
    }
}
