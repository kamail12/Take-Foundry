// Take Foundry, https://github.com/kamail12/Take-Foundry
// Copyright 2026 kamail12 and Take Foundry contributors
// SPDX-License-Identifier: Apache-2.0

// Speaks a text file with a voice of macOS into a WAV and writes when each word starts and ends.
// swift narrate.swift TEXT OUT.wav OUT.json
import AVFoundation

let text = try! String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8)
let u = AVSpeechUtterance(string: text)
u.voice = AVSpeechSynthesisVoice(language: "en-US")
u.rate = 0.48
let synth = AVSpeechSynthesizer()
var file: AVAudioFile?
var marks: [(NSRange, Int)] = []
var frames: AVAudioFramePosition = 0
var rate = 22050.0
var width = 2
// The voice works in pieces: offsets start again in each, and an empty buffer ends it.
var pieces: [AVAudioFramePosition] = [0]
var finished = false
final class Done: NSObject, AVSpeechSynthesizerDelegate {
    func speechSynthesizer(_ s: AVSpeechSynthesizer, didFinish u: AVSpeechUtterance) { finished = true }
}
let done = Done()
synth.delegate = done
synth.write(u, toBufferCallback: { b in
    guard let b = b as? AVAudioPCMBuffer, b.frameLength > 0 else { if frames > pieces.last! { pieces.append(frames) }; return }
    if file == nil {
        rate = b.format.sampleRate
        width = Int(b.format.streamDescription.pointee.mBytesPerFrame)
        file = try! AVAudioFile(forWriting: URL(fileURLWithPath: CommandLine.arguments[2]), settings: b.format.settings, commonFormat: b.format.commonFormat, interleaved: b.format.isInterleaved)
    }
    try! file!.write(from: b)
    frames += AVAudioFramePosition(b.frameLength)
}, toMarkerCallback: { list in
    for m in list where m.mark == .word { marks.append((m.textRange, Int(m.byteSampleOffset))) }
})
while !finished { RunLoop.main.run(until: Date(timeIntervalSinceNow: 0.05)) }
file = nil
let all = text as NSString
var piece = 0
let times = marks.enumerated().map { i, m -> Double in
    if i > 0, m.1 < marks[i - 1].1 { piece += 1 }
    return (Double(pieces[min(piece, pieces.count - 1)]) + Double(m.1) / Double(width)) / rate
}
let words = marks.enumerated().map { i, m -> [String: Any] in
    // Punctuation belongs to the word before it.
    var end = m.0.location + m.0.length
    while end < all.length, let c = all.substring(with: NSRange(location: end, length: 1)).unicodeScalars.first, CharacterSet.punctuationCharacters.contains(c) { end += 1 }
    let next = i + 1 < times.count ? times[i + 1] : Double(frames) / rate
    return ["text": all.substring(with: NSRange(location: m.0.location, length: end - m.0.location)), "start": times[i], "end": min(next, times[i] + 0.9)]
}
try! JSONSerialization.data(withJSONObject: ["language": "en", "words": words], options: [.prettyPrinted, .sortedKeys]).write(to: URL(fileURLWithPath: CommandLine.arguments[3]))
print("words", words.count, "seconds", Double(frames) / rate)
