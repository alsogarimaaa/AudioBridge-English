# iOS port status

## First milestone: receive-only

The shared Rust core already owns pairing-code parsing, iroh transport, authenticated
sessions, Opus decoding, jitter buffering and multi-PC mixing. The new
`audiobridge-ios` crate exposes a small C ABI so a Swift host can start the Hub,
add a pairing URI, disconnect and pull interleaved 48 kHz stereo samples.

Swift should connect `audiobridge_ios_render` to an AVAudioSourceNode (or equivalent
real-time render callback), configure AVAudioSession for playback, and keep the
audio engine alive while the app is backgrounded using the Audio background mode.
The callback must not perform networking, allocate, log or wait on a contended lock.
The current C ABI is a bring-up scaffold: its global mutex is acceptable for initial
functional integration but must be replaced by a lock-free/single-producer audio
handoff before claiming production-grade glitch-free rendering.

## Remaining work

- Add a Tauri v2 iOS project and Swift plugin/host, then bridge pairing, saved peers,
  status updates and app lifecycle into the existing UI contract.
- Replace the initial mutex-protected render bridge with a real-time-safe handoff.
- Add AVAudioSession route/interruption handling, Bluetooth output and background mode.
- Add iOS CI on macOS and test on physical iPhones; this repository cannot validate
  iOS compilation on a non-macOS runner.
- Microphone support is intentionally not enabled in this milestone. It needs a
  separate AVAudioEngine input path, permission handling and background recording
  policy, plus a native API to feed mono 48 kHz samples into the shared core.

## Build prerequisites

Install Xcode and Rust iOS targets on macOS, initialize the Tauri iOS project with
the Tauri v2 CLI, then integrate the static Rust library and generated C header into
the Xcode target. Do not ship this scaffold as a finished iOS app before those steps
and device tests pass.
