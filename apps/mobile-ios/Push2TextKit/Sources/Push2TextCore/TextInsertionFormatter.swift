import Foundation

/// Formats dictated text for insertion relative to existing text before the cursor.
public enum TextInsertionFormatter {
    private static let noLeadingSpaceChars: Set<Character> = [
        ".", ",", "!", "?", ":", ";", ")", "]", "}", "»", "…",
    ]
    private static let noTrailingSpaceAfterChars: Set<Character> = [
        "(", "[", "{", "«", "\"", "'", "\n", "\r", "\t",
    ]

    public static func formatForInsertion(beforeCursor: String?, newText: String) -> String {
        let trimmed = newText.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let first = trimmed.first else {
            return ""
        }
        if noLeadingSpaceChars.contains(first) {
            return trimmed
        }
        guard let prev = beforeCursor?.last else {
            return trimmed
        }
        if prev.isWhitespace || noTrailingSpaceAfterChars.contains(prev) {
            return trimmed
        }
        return " " + trimmed
    }
}
