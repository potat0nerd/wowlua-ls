package com.tradeskillmaster.wowluals.lsp4ij

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class WowUiXmlMatcherTest {
    @Test
    fun matchesAddonFiles() {
        assertTrue(WowUiXmlMatcher.isWowUiXml("<Ui xmlns=\"http://www.blizzard.com/wow/ui/\">\n</Ui>"))
        assertTrue(WowUiXmlMatcher.isWowUiXml("\uFEFF<?xml version=\"1.0\"?>\n<!-- <project> -->\n<Ui>"))
        assertTrue(WowUiXmlMatcher.isWowUiXml("<Bindings>"))
    }

    @Test
    fun leavesOtherXmlAlone() {
        assertFalse(WowUiXmlMatcher.isWowUiXml("<project><Ui/></project>"))
        assertFalse(WowUiXmlMatcher.isWowUiXml("<!-- <Ui> --><manifest/>"))
        assertFalse(WowUiXmlMatcher.isWowUiXml("<Uix/>"))
        assertFalse(WowUiXmlMatcher.isWowUiXml(""))
    }
}
