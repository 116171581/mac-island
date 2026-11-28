# MediaRemote helper

The music page reads the system's now-playing session from the private
`MediaRemote.framework`. Since macOS 15.4 the framework refuses that read from ordinary
apps — it answers `Operation not permitted`, so every player (网易云音乐, Spotify,
Music, browsers) looked like nothing was playing.

The system's own `/usr/bin/perl` is allowed to read it, so the island starts it and loads
our `MediaRemoteHelper.dylib` into that process. `bridge.pl` does the loading and prints
one session as `KEY=value` lines, which the Rust side (`src-tauri/src/mac/media_remote_helper.rs`)
parses. If the bridge is missing or fails, the island falls back to the direct
`MediaRemote` read it used before.

Files:

- `bridge.pl` — the Perl entry point the app runs.
- `MediaRemoteHelper.dylib` — universal (arm64 + x86_64) build of `MediaRemoteHelper.m`.
- `MediaRemoteHelper.m` — the source; rebuild the dylib with:

  ```sh
  clang -fobjc-arc -dynamiclib -framework Foundation -mmacosx-version-min=11.0 \
    -arch arm64 -arch x86_64 -o MediaRemoteHelper.dylib MediaRemoteHelper.m
  ```

The technique (an entitled system binary hosting a helper library) follows
[ungive/mediaremote-adapter](https://github.com/ungive/mediaremote-adapter), BSD 3-Clause;
this implementation is our own, written for the keys the island needs.
