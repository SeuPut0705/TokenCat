import CoreServices
import Foundation

/// Wakes token sampling as soon as a read client's log changes. Paths and lost-event signals are delivered;
/// TokenTracker still reads the files. The adaptive sampling timer remains the fallback.
final class LogWatcher {
    private let queue = DispatchQueue(label: "dev.seuput.TokenCat.logs", qos: .utility)
    private let queueKey = DispatchSpecificKey<Void>()
    private let stateLock = NSLock()
    private let handler: ([String], Bool) -> Void
    private var stream: FSEventStreamRef?
    private var watchedStamps: [String: String] = [:]
    private var rootChanged = false

    init(handler: @escaping ([String], Bool) -> Void) {
        self.handler = handler
        queue.setSpecific(key: queueKey, value: ())
    }
    deinit { stop() }

    /// True after a watched root was renamed, replaced or deleted (`kFSEventStreamEventFlagRootChanged`) until the next `start`.
    var needsRestart: Bool {
        stateLock.lock()
        defer { stateLock.unlock() }
        return rootChanged
    }

    /// True when the existing watched folders or their inode identities changed, or a root-change event fired.
    func needsRestart(for directories: [URL]) -> Bool {
        let current = Self.directoryStamps(directories)
        stateLock.lock()
        defer { stateLock.unlock() }
        return rootChanged || current != watchedStamps
    }

    private static func directoryStamps(_ directories: [URL]) -> [String: String] {
        var result: [String: String] = [:]
        for url in directories {
            let path = url.standardizedFileURL.path
            guard result[path] == nil else { continue }
            var info = stat()
            if stat(path, &info) == 0, (info.st_mode & mode_t(S_IFMT)) == mode_t(S_IFDIR) {
                result[path] = "\(info.st_dev)-\(info.st_ino)"
            }
        }
        return result
    }

    static func requiresRediscovery(_ flags: FSEventStreamEventFlags) -> Bool {
        let lost = FSEventStreamEventFlags(kFSEventStreamEventFlagMustScanSubDirs
            | kFSEventStreamEventFlagUserDropped | kFSEventStreamEventFlagKernelDropped | kFSEventStreamEventFlagRootChanged)
        return flags & lost != 0
    }

    /// Watches the existing directories; returns false when none could be watched.
    @discardableResult
    func start(directories: [URL]) -> Bool {
        stop()
        let stamps = Self.directoryStamps(directories)
        let paths = Array(stamps.keys).sorted()
        guard !paths.isEmpty else { return false }
        var context = FSEventStreamContext(version: 0, info: Unmanaged.passUnretained(self).toOpaque(),
                                           retain: nil, release: nil, copyDescription: nil)
        let callback: FSEventStreamCallback = { _, info, count, paths, eventFlags, _ in
            guard let info else { return }
            let watcher = Unmanaged<LogWatcher>.fromOpaque(info).takeUnretainedValue()
            let flagBuffer = UnsafeBufferPointer(start: eventFlags, count: count)
            let rediscover = flagBuffer.contains(where: LogWatcher.requiresRediscovery)
            if flagBuffer.contains(where: { $0 & FSEventStreamEventFlags(kFSEventStreamEventFlagRootChanged) != 0 }) {
                watcher.stateLock.lock()
                watcher.rootChanged = true
                watcher.stateLock.unlock()
            }
            watcher.handler(unsafeBitCast(paths, to: NSArray.self) as? [String] ?? [], rediscover)
        }
        let flags = FSEventStreamCreateFlags(kFSEventStreamCreateFlagUseCFTypes
            | kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagNoDefer | kFSEventStreamCreateFlagWatchRoot)
        guard let created = FSEventStreamCreate(nil, callback, &context, paths as CFArray,
                                                FSEventStreamEventId(kFSEventStreamEventIdSinceNow), 0.1, flags) else { return false }
        FSEventStreamSetDispatchQueue(created, queue)
        guard FSEventStreamStart(created) else {
            FSEventStreamInvalidate(created)
            FSEventStreamRelease(created)
            return false
        }
        stateLock.lock()
        watchedStamps = stamps
        rootChanged = false
        stateLock.unlock()
        stream = created
        return true
    }

    /// Waits for an in-flight callback, so the handler never runs after this returns.
    func stop() {
        let release = { [self] in
            guard let stream else { return }
            FSEventStreamStop(stream)
            FSEventStreamInvalidate(stream)
            FSEventStreamRelease(stream)
            self.stream = nil
            self.stateLock.lock()
            self.watchedStamps = [:]
            self.rootChanged = false
            self.stateLock.unlock()
        }
        if DispatchQueue.getSpecific(key: queueKey) != nil { release() } else { queue.sync(execute: release) }
    }
}
