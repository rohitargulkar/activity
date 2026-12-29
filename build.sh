#!/bin/bash
# Builds or tests, one at a time so that memory doesn't run out. build-queue.txt can name a folder to share the queue with other projects: bash build.sh test | build --release
cd "$(dirname "$0")"; export PATH="$HOME/.cargo/bin:$PATH"
q="$(cat build-queue.txt 2>/dev/null)"; [ -n "$q" ] && [ -d "$q" ] || q="$PWD/target"; mkdir -p "$q"; lock="$q/.build-lock"; waited=0
until mkdir "$lock" 2>/dev/null; do
  owner="$(cat "$lock/pid" 2>/dev/null)"
  if [ -n "$owner" ] && ! kill -0 "$owner" 2>/dev/null; then mv "$lock" "$lock.old.$$" 2>/dev/null && rm -rf "$lock.old.$$"; continue; fi
  # This build is small. After two minutes of waiting it goes ahead if there is plenty of memory.
  if [ $waited -ge 120 ]; then free=$(awk '/MemFree/{print int($2/1048576)}' /proc/meminfo); [ "$free" -ge 10 ] && { lock=""; break; }; fi
  sleep 2; waited=$((waited+2))
done
[ -n "$lock" ] && { echo $$ > "$lock/pid"; echo activity > "$lock/who"; trap 'rm -rf "$lock"' EXIT; trap 'exit 130' INT TERM HUP; }
[ $waited -gt 0 ] && echo "(waited $waited s for the queue)"
CARGO_BUILD_JOBS=4 cargo "$@"
