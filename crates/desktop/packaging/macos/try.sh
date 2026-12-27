#!/bin/bash
# Record with the built app on a GitHub Mac, as a person would: ./try.sh <dmg> <folder for results>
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

volume=$(hdiutil attach -nobrowse "$1" | grep -o '/Volumes/.*')
cp -R "$volume/Lookhere.app" /Applications/
hdiutil detach -quiet "$volume"
codesign --verify --deep --strict /Applications/Lookhere.app
swiftc -O -o "$results/act" "$here/act.swift"

# The app has to manage with its own ffmpeg.
PATH=/usr/bin:/bin /Applications/Lookhere.app/Contents/MacOS/lookhere-desktop \
  >"$results/app.log" 2>&1 &
app=$!
trap 'kill $app 2>/dev/null || true; cat "$results/app.log"' EXIT
sleep 8
screencapture -x "$results/1-start.png"
(sleep 5 && afplay "$results/talk.aiff") &
"$results/act" &
actor=$!
sleep 10
screencapture -x "$results/2-recording.png"
wait $actor

for _ in $(seq 90); do
  made=$(find "$HOME/Documents/Lookhere" -name index.md 2>/dev/null | head -1)
  [ -n "$made" ] && break
  sleep 1
done
sleep 2
screencapture -x "$results/3-review.png"
[ -n "$made" ] || { echo "No bundle was made."; exit 1; }
cp -R "$(dirname "$made")" "$results/bundle"
cat "$made"
for expected in "4471" "ostcode is not valid" "waiting" "receipt" "ighlighted"; do
  grep -qi "$expected" "$made" || { echo "The bundle does not mention: $expected"; exit 1; }
done
