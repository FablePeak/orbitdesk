// The words in a picture and where they are, by macOS' own reader: line, x, y, width, height, word; tabs between.
import AppKit
import Vision

let image = NSImage(contentsOfFile: CommandLine.arguments[1])!.cgImage(forProposedRect: nil, context: nil, hints: nil)!
let request = VNRecognizeTextRequest()
request.recognitionLevel = .accurate
request.usesLanguageCorrection = false
try VNImageRequestHandler(cgImage: image).perform([request])
let (w, h) = (CGFloat(image.width), CGFloat(image.height))
for (n, line) in (request.results ?? []).enumerated() {
    guard let text = line.topCandidates(1).first else { continue }
    var at = text.string.startIndex
    for word in text.string.split(separator: " ") {
        guard let range = text.string.range(of: word, range: at..<text.string.endIndex) else { continue }
        at = range.upperBound
        guard let box = try? text.boundingBox(for: range)?.boundingBox else { continue }
        print(n, Int(box.minX * w), Int((1 - box.maxY) * h), Int(box.width * w), Int(box.height * h), word, separator: "\t")
    }
}
