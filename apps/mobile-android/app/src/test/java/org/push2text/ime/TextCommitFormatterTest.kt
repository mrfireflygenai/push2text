package org.push2text.ime

import org.junit.Assert.assertEquals
import org.junit.Test
import org.push2text.ime.model.TextCommitFormatter

class TextCommitFormatterTest {

    @Test
    fun addsLeadingSpaceOnlyWhenNeeded() {
        assertEquals("Привет", TextCommitFormatter.formatForInsertion("", "Привет"))
        assertEquals("Привет", TextCommitFormatter.formatForInsertion("Текст ", "Привет"))
        assertEquals("Привет", TextCommitFormatter.formatForInsertion("(", "Привет"))
        assertEquals(" мир", TextCommitFormatter.formatForInsertion("Привет", "мир"))
        assertEquals(".", TextCommitFormatter.formatForInsertion("Привет", "."))
        assertEquals("", TextCommitFormatter.formatForInsertion("Привет", "   "))
    }
}
