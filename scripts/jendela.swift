// Mencetak nomor jendela utama milik sebuah proses, untuk `screencapture -l`.
import CoreGraphics
import Foundation

let pid = Int(CommandLine.arguments[1])!
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as! [[String: Any]]
let ours = windows.filter { ($0[kCGWindowOwnerPID as String] as? Int) == pid && ($0[kCGWindowLayer as String] as? Int) == 0 }
guard let id = ours.first?[kCGWindowNumber as String] as? Int else {
    FileHandle.standardError.write("Jendelanya tidak ditemukan\n".data(using: .utf8)!)
    exit(1)
}
print(id)
