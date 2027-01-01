package com.tradeskillmaster.wowluals.lsp4ij

import com.intellij.openapi.project.Project
import com.intellij.openapi.vfs.VirtualFile
import com.redhat.devtools.lsp4ij.AbstractDocumentMatcher
import java.io.IOException

/**
 * Picks the `.xml` files that are a WoW addon's (`<Ui>` or `<Bindings>`): mapping
 * every one to the server would start it for any project with a `pom.xml` or an
 * Android manifest.
 */
class WowUiXmlMatcher : AbstractDocumentMatcher() {
    override fun match(file: VirtualFile, project: Project): Boolean = try {
        file.inputStream.use { isWowUiXml(String(it.readNBytes(HEAD_SIZE), Charsets.UTF_8)) }
    } catch (_: IOException) {
        false
    }

    companion object {
        /** Enough for a declaration and a license comment above the root element. */
        private const val HEAD_SIZE = 8192
        private val BEFORE_ROOT = Regex("""\A\uFEFF?(?:\s+|<\?.*?\?>|<!--.*?-->|<!DOCTYPE[^>]*>)*""", RegexOption.DOT_MATCHES_ALL)
        private val ROOT = Regex("""\A<(?:Ui|Bindings)[\s/>]""", RegexOption.IGNORE_CASE)

        fun isWowUiXml(head: String): Boolean = ROOT.find(head.substring(BEFORE_ROOT.find(head)?.value?.length ?: 0)) != null
    }
}
