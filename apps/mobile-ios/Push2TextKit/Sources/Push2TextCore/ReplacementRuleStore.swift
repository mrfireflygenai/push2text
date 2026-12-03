import Foundation

/// Local JSON persistence for user replacement rules inside the private App Group container.
public struct ReplacementRuleStore {
    public let fileURL: URL

    public init(fileURL: URL) {
        self.fileURL = fileURL
    }

    public func load() -> [MobileReplacementRule] {
        guard FileManager.default.fileExists(atPath: fileURL.path) else {
            return []
        }
        do {
            let data = try Data(contentsOf: fileURL)
            return try JSONDecoder().decode([MobileReplacementRule].self, from: data)
        } catch {
            return []
        }
    }

    public func save(_ rules: [MobileReplacementRule]) throws {
        let dir = fileURL.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.prettyPrinted, .sortedKeys]
        let data = try encoder.encode(rules)
        try data.write(to: fileURL, options: [.atomic])
    }
}
