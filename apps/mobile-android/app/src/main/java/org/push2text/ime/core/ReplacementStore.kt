package org.push2text.ime.core

import org.push2text.ime.model.MobileReplacementRule
import java.io.File

/**
 * Pure-Kotlin private JSON persistence for replacement rules (zero external dependencies).
 */
class ReplacementStore(private val file: File) {

    fun load(): List<MobileReplacementRule> {
        if (!file.isFile) return emptyList()
        val raw = runCatching { file.readText(Charsets.UTF_8) }.getOrNull() ?: return emptyList()
        return decodeJson(raw)
    }

    fun save(rules: List<MobileReplacementRule>) {
        file.parentFile?.mkdirs()
        file.writeText(encodeJson(rules), Charsets.UTF_8)
    }

    companion object {
        fun encodeJson(rules: List<MobileReplacementRule>): String {
            val sb = StringBuilder()
            sb.append("[\n")
            rules.forEachIndexed { idx, r ->
                sb.append("  {\"pattern\":\"").append(escape(r.pattern)).append('"')
                sb.append(",\"replacement\":\"").append(escape(r.replacement)).append('"')
                sb.append(",\"caseSensitive\":").append(r.caseSensitive)
                sb.append(",\"stripTrailingPeriod\":").append(r.stripTrailingPeriod).append('}')
                if (idx + 1 < rules.size) sb.append(',')
                sb.append('\n')
            }
            sb.append(']')
            return sb.toString()
        }

        fun decodeJson(raw: String): List<MobileReplacementRule> {
            val trimmed = raw.trim()
            if (trimmed.isEmpty() || trimmed == "[]") return emptyList()
            val out = mutableListOf<MobileReplacementRule>()
            var pos = 0
            while (pos < trimmed.length) {
                val objStart = trimmed.indexOf('{', pos)
                if (objStart < 0) break
                val objEnd = findMatchingBrace(trimmed, objStart)
                if (objEnd < 0) break
                val obj = trimmed.substring(objStart + 1, objEnd)
                val pattern = extractStringField(obj, "pattern")
                val replacement = extractStringField(obj, "replacement")
                if (pattern != null && replacement != null) {
                    out += MobileReplacementRule(
                        pattern = pattern,
                        replacement = replacement,
                        caseSensitive = extractBooleanField(obj, "caseSensitive", false),
                        stripTrailingPeriod = extractBooleanField(obj, "stripTrailingPeriod", false),
                    )
                }
                pos = objEnd + 1
            }
            return out
        }

        private fun findMatchingBrace(s: String, start: Int): Int {
            var inQuotes = false
            var escaped = false
            for (i in start + 1 until s.length) {
                val c = s[i]
                if (escaped) {
                    escaped = false
                    continue
                }
                if (c == '\\' && inQuotes) {
                    escaped = true
                    continue
                }
                if (c == '"') {
                    inQuotes = !inQuotes
                } else if (!inQuotes && c == '}') {
                    return i
                }
            }
            return -1
        }

        private fun extractStringField(obj: String, key: String): String? {
            val token = "\"$key\""
            val idx = obj.indexOf(token)
            if (idx < 0) return null
            var i = idx + token.length
            while (i < obj.length && (obj[i] == ' ' || obj[i] == ':')) i++
            if (i >= obj.length || obj[i] != '"') return null
            i++
            val sb = StringBuilder()
            var escaped = false
            while (i < obj.length) {
                val c = obj[i]
                if (escaped) {
                    when (c) {
                        'n' -> sb.append('\n')
                        'r' -> sb.append('\r')
                        't' -> sb.append('\t')
                        '"' -> sb.append('"')
                        '\\' -> sb.append('\\')
                        else -> sb.append(c)
                    }
                    escaped = false
                } else if (c == '\\') {
                    escaped = true
                } else if (c == '"') {
                    return sb.toString()
                } else {
                    sb.append(c)
                }
                i++
            }
            return null
        }

        private fun extractBooleanField(obj: String, key: String, defaultValue: Boolean): Boolean {
            val token = "\"$key\""
            val idx = obj.indexOf(token)
            if (idx < 0) return defaultValue
            var i = idx + token.length
            while (i < obj.length && (obj[i] == ' ' || obj[i] == ':')) i++
            return when {
                obj.startsWith("true", i) -> true
                obj.startsWith("false", i) -> false
                else -> defaultValue
            }
        }

        private fun escape(value: String): String {
            val sb = StringBuilder(value.length)
            for (c in value) {
                when (c) {
                    '\\' -> sb.append("\\\\")
                    '"' -> sb.append("\\\"")
                    '\n' -> sb.append("\\n")
                    '\r' -> sb.append("\\r")
                    '\t' -> sb.append("\\t")
                    else -> sb.append(c)
                }
            }
            return sb.toString()
        }
    }
}
