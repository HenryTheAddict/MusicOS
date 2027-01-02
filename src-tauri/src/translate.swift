import Foundation
import NaturalLanguage
#if canImport(Translation)
import Translation
#endif

private struct Input: Decodable { let lines: [String]; let target: String }
private struct Output: Encodable {
    var state: String
    var source: String?
    var lines: [String] = []
    var message: String?
}

private final class Box: @unchecked Sendable {
    let done = DispatchSemaphore(value: 0)
    let lock = NSLock()
    var output: Output?
    func finish(_ value: Output) {
        lock.lock(); output = value; lock.unlock()
        done.signal()
    }
}

/// Every line votes. Reading a whole song at once lets a few names or ad-libs
/// decide, which once turned an English song into a Croatian one.
private func detect(_ lines: [String]) -> String? {
    let recognizer = NLLanguageRecognizer()
    var votes: [NLLanguage: Double] = [:]
    for line in lines where line.count >= 8 {
        recognizer.reset()
        recognizer.processString(line)
        for (language, share) in recognizer.languageHypotheses(withMaximum: 3) {
            votes[language, default: 0] += share * Double(min(line.count, 60))
        }
    }
    if let best = votes.max(by: { $0.value < $1.value }) { return best.key.rawValue }
    recognizer.reset()
    recognizer.processString(lines.joined(separator: "\n"))
    guard let language = recognizer.dominantLanguage, language != .undetermined else { return nil }
    return language.rawValue
}

// The initializer for already-downloaded languages arrived with macOS 26. Older
// SDKs and systems report "unavailable" and the app offers an extension instead.
private func run(_ input: Input) async -> Output {
    guard let source = detect(input.lines) else { return Output(state: "unknown_language") }
    let from = Locale.Language(identifier: source), to = Locale.Language(identifier: input.target)
    if from.languageCode == to.languageCode && from.script == to.script {
        return Output(state: "same_language", source: source)
    }
    #if compiler(>=6.2) && canImport(Translation)
    if #available(macOS 26.0, *) {
        switch await LanguageAvailability().status(from: from, to: to) {
        case .installed: break
        case .supported: return Output(state: "needs_language", source: source)
        default: return Output(state: "unsupported", source: source)
        }
        do {
            let session = TranslationSession(installedSource: from, target: to)
            let requests = input.lines.enumerated().map {
                TranslationSession.Request(sourceText: $1, clientIdentifier: String($0))
            }
            var lines = Array(repeating: "", count: input.lines.count)
            for response in try await session.translations(from: requests) {
                if let index = response.clientIdentifier.flatMap(Int.init), lines.indices.contains(index) {
                    lines[index] = response.targetText
                }
            }
            return Output(state: "ready", source: source, lines: lines)
        } catch {
            return Output(state: "failed", source: source, message: error.localizedDescription)
        }
    }
    #endif
    return Output(state: "unavailable", source: source)
}

private func encode(_ output: Output) -> UnsafeMutablePointer<CChar>? {
    guard let data = try? JSONEncoder().encode(output) else { return nil }
    return strdup(String(decoding: data, as: UTF8.self))
}

/// Blocks the calling worker thread. Never call it on the main thread.
@_cdecl("musicos_translate")
public func musicosTranslate(_ json: UnsafePointer<CChar>) -> UnsafeMutablePointer<CChar>? {
    guard let input = try? JSONDecoder().decode(Input.self, from: Data(String(cString: json).utf8)) else { return nil }
    let box = Box()
    let task = Task.detached { box.finish(await run(input)) }
    if box.done.wait(timeout: .now() + 45) == .timedOut {
        task.cancel()
        return encode(Output(state: "failed", message: "Translation took too long."))
    }
    box.lock.lock(); defer { box.lock.unlock() }
    return box.output.flatMap(encode)
}
