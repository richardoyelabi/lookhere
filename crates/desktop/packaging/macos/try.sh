#!/bin/bash
# Record with the built app on a GitHub Mac, as a person would: ./try.sh <zip> <folder for results>
#
# It needs permission to record the screen, which those have. It changes the sound settings, so do
# not run it on a Mac you use.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
results=$2
mkdir -p "$results"

# A pretend microphone that hears what the Mac plays.
brew install --quiet --cask blackhole-2ch
brew install --quiet switchaudio-osx
sudo killall coreaudiod || true
sleep 3
SwitchAudioSource -t output -s "BlackHole 2ch"
SwitchAudioSource -t input -s "BlackHole 2ch"
say -o "$results/talk.aiff" "This is the order that is waiting. When I check out, it says my \
postcode is not valid. After the second try, the receipt is there."

ditto -x -k "$1" /Applications
codesign --verify --deep --strict /Applications/Lookhere.app
swiftc -O -o "$results/act" "$here/act.swift"

# TEMPORARY: when do pictures stop?
cat > /tmp/flip.swift <<'S'
import AppKit
let app = NSApplication.shared
app.setActivationPolicy(.regular)
let w = NSWindow(contentRect: NSScreen.main!.frame, styleMask: .borderless, backing: .buffered, defer: false)
w.orderFrontRegardless()
for i in 0..<14 {
  w.backgroundColor = i % 2 == 0 ? .white : .gray
  RunLoop.main.run(until: Date(timeIntervalSinceNow: 2))
}
S
swiftc -o /tmp/flip /tmp/flip.swift
bin=/Applications/Lookhere.app/Contents/MacOS/lookhere-desktop
for trial in quiet talk nomic; do
  log=$results/trial-$trial.log
  [ $trial = nomic ] && export LOOKHERE_NOMIC=1
  "$bin" --hidden >"$log" 2>&1 & pid=$!
  sleep 8; /tmp/flip & flip=$!
  sleep 1; "$bin" toggle
  [ $trial = talk ] && { sleep 3; afplay "$results/talk.aiff"; }
  wait $flip; "$bin" toggle; sleep 2; kill $pid; sleep 1
  echo "TRIAL $trial"; cat "$log"
done
unset LOOKHERE_NOMIC
rm -rf "$HOME/Documents/Lookhere"

# The app has to manage with its own ffmpeg.
PATH=/usr/bin:/bin /Applications/Lookhere.app/Contents/MacOS/lookhere-desktop \
  >"$results/app.log" 2>&1 &
app=$!
trap 'kill $app 2>/dev/null || true; cat "$results/app.log"' EXIT
for _ in $(seq 60); do grep -q "Listening for" "$results/app.log" && break; sleep 1; done
sleep 3
screencapture -x "$results/1-start.png"
(sleep 5 && afplay "$results/talk.aiff") &
"$results/act" "$results/3-last-page.png" &
actor=$!
[ "$(uname -m)" = arm64 ] || { sleep 10; screencapture -x "$results/2-recording.png"; }
wait $actor

for _ in $(seq 90); do
  made=$(find "$HOME/Documents/Lookhere" -name index.md 2>/dev/null | head -1 || true)
  [ -n "$made" ] && break
  sleep 1
done
sleep 2
screencapture -x "$results/4-review.png"
[ -n "$made" ] || { echo "No bundle was made."; exit 1; }
cp -R "$(dirname "$made")" "$results/bundle"
cat "$made"
# TEMPORARY: what the screen showed
cargo build -q --release --locked
for shot in "$results"/[23]*.png; do
  ffmpeg -v error -y -loop 1 -i "$shot" -t 2 -r 5 -c:v ffv1 /tmp/shot.mkv
  target/release/lookhere make --out "/tmp/$(basename "$shot")" /tmp/shot.mkv >/dev/null 2>&1 || true
  echo "$shot"; grep "^- " "/tmp/$(basename "$shot")/index.md" || true
done
for expected in "Order 4471 is waiting" "receipt is there" "Checkout\" became \"Receipt" \
  "ighlighted by the speaker: \"[^\"]*ostcode is not valid"; do
  grep -qi "$expected" "$made" || { echo "The bundle does not mention: $expected"; exit 1; }
done
