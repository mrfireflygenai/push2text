package org.push2text.ime

import org.junit.Assert.assertEquals
import org.junit.Test
import org.push2text.ime.core.ReplacementStore
import org.push2text.ime.model.MobileReplacementRule
import java.io.File

class ReplacementStoreTest {

    @Test
    fun roundTripsCyrillicQuotesAndFlags() {
        val tempFile = File.createTempFile("p2t-rules", ".json")
        tempFile.deleteOnExit()
        val store = ReplacementStore(tempFile)
        val rules = listOf(
            MobileReplacementRule(
                pattern = "гигаам",
                replacement = "GigaAM",
                caseSensitive = false,
                stripTrailingPeriod = true,
            ),
            MobileReplacementRule(
                pattern = "цитата \"А\"",
                replacement = "C:\\\\Path",
                caseSensitive = true,
                stripTrailingPeriod = false,
            ),
        )
        store.save(rules)
        val loaded = store.load()
        assertEquals(rules, loaded)
    }
}
