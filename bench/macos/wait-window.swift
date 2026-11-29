// Prints the milliseconds until a process owns an on-screen window.
// usage: wait-window <pid> [timeout-seconds]
// Reads the window list only, so it needs no screen recording permission.
import CoreGraphics
import Foundation

let args = CommandLine.arguments
guard args.count >= 2, let pid = Int32(args[1]) else {
    FileHandle.standardError.write("usage: wait-window <pid> [timeout-seconds]\n".data(using: .utf8)!)
    exit(2)
}
let timeout = args.count >= 3 ? (Double(args[2]) ?? 30) : 30
let start = Date()

func hasWindow(_ pid: Int32) -> Bool {
    guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else {
        return false
    }
    return list.contains { info in
        (info[kCGWindowOwnerPID as String] as? Int32) == pid
            && (info[kCGWindowLayer as String] as? Int) == 0
            && ((info[kCGWindowBounds as String] as? [String: Double])?["Height"] ?? 0) > 100
    }
}

while Date().timeIntervalSince(start) < timeout {
    if hasWindow(pid) {
        print(Int(Date().timeIntervalSince(start) * 1000))
        exit(0)
    }
    usleep(5_000)
}
FileHandle.standardError.write("no window after \(timeout)s\n".data(using: .utf8)!)
exit(1)
