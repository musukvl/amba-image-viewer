import AppKit

// Use an independent AppKit client so two matching bugs in Amba's reader
// and writer cannot pass a round trip. Never log unrelated clipboard data.
let board = NSPasteboard.general
let paths = CommandLine.arguments.dropFirst(2).sorted()
precondition(!paths.isEmpty)

func matches() -> Bool {
    let options: [NSPasteboard.ReadingOptionKey: Any] = [.urlReadingFileURLsOnly: true]
    let files = board.readObjects(forClasses: [NSURL.self], options: options) as? [URL]
    return files?.map { $0.path }.sorted() == paths
}

switch CommandLine.arguments[1] {
case "write":
    board.clearContents()
    guard board.writeObjects(paths.map { NSURL(fileURLWithPath: $0) }) else {
        exit(1)
    }
case "check":
    let deadline = Date().addingTimeInterval(10)
    while !matches() {
        if Date() > deadline {
            fputs("Expected the complete set of test file URLs on the pasteboard.\n", stderr)
            exit(1)
        }
        Thread.sleep(forTimeInterval: 0.1)
    }
case "clear":
    if matches() { board.clearContents() }
default:
    exit(2)
}
