import Foundation

public enum DictationExecutionRoute: Equatable, Sendable {
    case inExtension
    case hostAppHandoff
}

/// Evaluates whether an offline ASR model fits inside an iOS Keyboard Extension's strict Jetsam RAM limit.
public struct MemoryBudgetGuard: Sendable {
    /// Conservative safe model-size budget inside iOS Keyboard Extensions (~48-64 MiB total process limit).
    public static let defaultExtensionMaxModelBytes: UInt64 = 42 * 1024 * 1024

    public let maxExtensionModelBytes: UInt64

    public init(maxExtensionModelBytes: UInt64 = defaultExtensionMaxModelBytes) {
        self.maxExtensionModelBytes = maxExtensionModelBytes
    }

    public func route(forTotalModelBytes totalBytes: UInt64) -> DictationExecutionRoute {
        if totalBytes > 0 && totalBytes <= maxExtensionModelBytes {
            return .inExtension
        }
        return .hostAppHandoff
    }

    public func route(forModelDirectory modelDir: URL) -> DictationExecutionRoute {
        let fm = FileManager.default
        let onnxPath = modelDir.appendingPathComponent("model.onnx").path
        let weightsPath = modelDir.appendingPathComponent("model.weights").path

        let onnxSize = (try? fm.attributesOfItem(atPath: onnxPath)[.size] as? NSNumber)?.uint64Value ?? 0
        let weightsSize = (try? fm.attributesOfItem(atPath: weightsPath)[.size] as? NSNumber)?.uint64Value ?? 0
        return route(forTotalModelBytes: onnxSize + weightsSize)
    }
}
