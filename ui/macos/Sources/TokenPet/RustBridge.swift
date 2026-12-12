import Foundation
import TokenCatFFI

private struct BridgeError: LocalizedError {
    let message: String
    var errorDescription: String? { message }
}

private typealias CStringBuffer = UnsafeMutablePointer<CChar>

private func takeString(_ pointer: CStringBuffer?) -> String? {
    guard let pointer else { return nil }
    defer { tokencat_string_free(pointer) }
    return String(cString: pointer)
}

private func decode<T: Decodable>(_ pointer: CStringBuffer?, error: CStringBuffer? = nil) throws -> T {
    let message = takeString(error)
    guard let pointer else {
        throw BridgeError(message: message ?? "Missing \(T.self)")
    }
    defer { tokencat_string_free(pointer) }
    return try JSONDecoder().decode(T.self, from: Data(bytes: pointer, count: strlen(pointer)))
}

// The Rust callback borrows both pointers. Copy the bytes before returning, then
// decode in order without blocking the collector or waiting behind a download.
private final class SnapshotSink {
    private let queue = DispatchQueue(label: "dev.seuput.TokenCat.snapshots")
    private let receive: (Result<HubSnapshot, Error>) -> Void

    init(_ receive: @escaping (Result<HubSnapshot, Error>) -> Void) {
        self.receive = receive
    }

    func submit(_ data: Data) {
        queue.async { [receive] in
            let result = Result { try JSONDecoder().decode(HubSnapshot.self, from: data) }
            DispatchQueue.main.async { receive(result) }
        }
    }
}

final class RustBridge {
    static var version: String {
        guard let pointer = tokencat_version() else { return "?" }
        return String(cString: pointer) // Static, borrowed.
    }

    static func selfTest() -> Int32 {
        var report: CStringBuffer?
        let status = tokencat_run_self_test(&report)
        print(takeString(report) ?? (status == 0 ? "PASS" : "FAIL"))
        return status
    }

    static func handleStartupArguments() {
        // Pass the original argv, including --after-update and --updated-from.
        let argv = (0..<Int(CommandLine.argc)).map { index -> UnsafePointer<CChar>? in
            guard let argument = CommandLine.unsafeArgv[index] else { return nil }
            return UnsafePointer(argument)
        }
        argv.withUnsafeBufferPointer {
            tokencat_handle_startup_args(CommandLine.argc, $0.baseAddress, Bundle.main.bundlePath)
        }
    }

    // Every handle access, including shutdown, runs on this serial host queue.
    private let host = DispatchQueue(label: "dev.seuput.TokenCat.host", qos: .userInitiated)
    private var handle: OpaquePointer?
    private var sink: SnapshotSink?
    private var stopped = false

    private func perform<T>(_ body: @escaping () throws -> T) async throws -> T {
        try await withCheckedThrowingContinuation { continuation in
            host.async { continuation.resume(with: Result { try body() }) }
        }
    }

    private func liveHandle() throws -> OpaquePointer {
        guard let handle else { throw BridgeError(message: "TokenCat is offline") }
        return handle
    }

    func start(receive: @escaping (Result<HubSnapshot, Error>) -> Void) async throws -> HubConfig {
        try await perform { [self] in
            guard handle == nil, !stopped else { throw BridgeError(message: "Invalid start") }
            var error: CStringBuffer?
            guard let service = tokencat_start(&error) else {
                throw BridgeError(message: takeString(error) ?? "TokenCat failed to start")
            }
            do {
                let config: HubConfig = try decode(tokencat_config_json(service))
                let initial: HubSnapshot = try decode(tokencat_snapshot_json(service))
                DispatchQueue.main.async { receive(.success(initial)) }
                let subscriber = SnapshotSink(receive)
                handle = service
                sink = subscriber
                tokencat_set_snapshot_callback(service, { json, context in
                    guard let json, let context else { return }
                    let target = Unmanaged<SnapshotSink>.fromOpaque(context).takeUnretainedValue()
                    target.submit(Data(bytes: json, count: strlen(json)))
                }, Unmanaged.passUnretained(subscriber).toOpaque())
                return config
            } catch {
                tokencat_shutdown(service)
                throw error
            }
        }
    }

    func metrics() async throws -> SystemMetrics {
        try await perform { try decode(tokencat_metrics_json(self.liveHandle())) }
    }

    func save(_ config: HubConfig) async throws {
        try await perform {
            let json = String(decoding: try JSONEncoder().encode(config), as: UTF8.self)
            var error: CStringBuffer?
            guard try tokencat_save_config_json(self.liveHandle(), json, &error) == 0 else {
                throw BridgeError(message: takeString(error) ?? "Save failed")
            }
        }
    }

    func checkUpdate() async throws -> UpdateInfo {
        try await perform {
            var error: CStringBuffer?
            let result = try tokencat_check_update_json(self.liveHandle(), &error)
            return try decode(result, error: error)
        }
    }

    func applyUpdate() async throws {
        try await perform {
            var error: CStringBuffer?
            let status = try tokencat_apply_update(
                self.liveHandle(), Bundle.main.bundlePath, Self.version, &error
            )
            guard status == 0 else {
                throw BridgeError(message: takeString(error) ?? "Update failed")
            }
        }
    }

    func shutdown(completion: @escaping () -> Void) {
        host.async { [self] in
            stopped = true
            if let service = handle {
                // Unregistration drains all in-flight calls before we release their context.
                tokencat_set_snapshot_callback(service, nil, nil)
                sink = nil
                tokencat_shutdown(service)
                handle = nil
            }
            DispatchQueue.main.async { completion() }
        }
    }
}
