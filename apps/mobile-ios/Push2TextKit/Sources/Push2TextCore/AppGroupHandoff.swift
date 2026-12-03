import Foundation

public struct PendingDictationPayload: Codable, Equatable, Sendable {
    public let text: String
    public let createdAtEpochSeconds: TimeInterval

    public init(text: String, createdAtEpochSeconds: TimeInterval) {
        self.text = text
        self.createdAtEpochSeconds = createdAtEpochSeconds
    }
}

/// Privacy-first one-shot App Group handoff for full-RAM Host App dictation on iOS.
/// Pending text expires after `ttlSeconds` and is deleted immediately on consumption.
public struct AppGroupHandoff {
    public static let appGroupIdentifier = "group.org.push2text.ime"
    public static let defaultTtlSeconds: TimeInterval = 120

    public let fileURL: URL
    public let ttlSeconds: TimeInterval

    public init(fileURL: URL, ttlSeconds: TimeInterval = defaultTtlSeconds) {
        self.fileURL = fileURL
        self.ttlSeconds = ttlSeconds
    }

    public func writePendingResult(
        text: String,
        now: Date = Date()
    ) throws {
        let dir = fileURL.deletingLastPathComponent()
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let payload = PendingDictationPayload(
            text: text,
            createdAtEpochSeconds: now.timeIntervalSince1970
        )
        let data = try JSONEncoder().encode(payload)
        try data.write(to: fileURL, options: [.atomic])
    }

    public func consumePendingResult(now: Date = Date()) -> String? {
        guard FileManager.default.fileExists(atPath: fileURL.path) else {
            return nil
        }
        defer {
            try? FileManager.default.removeItem(at: fileURL)
        }
        guard let data = try? Data(contentsOf: fileURL),
              let payload = try? JSONDecoder().decode(PendingDictationPayload.self, from: data) else {
            return nil
        }
        let age = now.timeIntervalSince1970 - payload.createdAtEpochSeconds
        guard age >= 0 && age <= ttlSeconds else {
            return nil
        }
        return payload.text
    }
}
