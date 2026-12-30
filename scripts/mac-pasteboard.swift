import AppKit

// Use an independent AppKit client so two matching bugs in Amba's reader
// and writer cannot pass a round trip. Never log unrelated clipboard data.
let board = NSPasteboard.general
let paths = CommandLine.arguments.dropFirst(2).sorted()
precondition(!paths.isEmpty)

func filePaths() -> [String] {
    let options: [NSPasteboard.ReadingOptionKey: Any] = [.urlReadingFileURLsOnly: true]
    let files = board.readObjects(forClasses: [NSURL.self], options: options) as? [URL]
    return files?.map { $0.path }.sorted() ?? []
}

switch CommandLine.arguments[1] {
case "write":
    // Materialize each public.file-url before this short-lived writer exits.
    let items = paths.map { path in
        let item = NSPasteboardItem()
        let url = URL(fileURLWithPath: path)
        precondition(item.setString(url.absoluteString, forType: .fileURL))
        return item
    }
    board.clearContents()
    guard board.writeObjects(items) else { exit(1) }
case "check":
    let deadline = Date().addingTimeInterval(10)
    while filePaths() != paths {
        if Date() > deadline {
            let actual = filePaths()
            let matches = actual.filter { paths.contains($0) }.count
            fputs("Expected \(paths.count) test file URLs, got \(actual.count) with \(matches) matches.\n", stderr)
            exit(1)
        }
        Thread.sleep(forTimeInterval: 0.1)
    }
case "clear":
    if filePaths() == paths { board.clearContents() }
default:
    exit(2)
}
