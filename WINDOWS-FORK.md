# Windows voice build

The complete fork lives on this branch. The upstream subset is [PR #128](https://github.com/RoxasYTB/project-phoenix/pull/128), including the Rustls login fix from [PR #124](https://github.com/RoxasYTB/project-phoenix/pull/124).

## Included changes

- Windows notification navigation, tray controls, explicit voice reconnect, smaller caches and variable-duration Opus playback.
- The soundboard displays all catalog entries. A rejected sound with HTTP 403 can be heard by others over the outgoing voice stream. This can also happen when the server restricts soundboards. Use only where permitted.
- In Voice & Video, choose an entrance sound for all servers or one server. Without the premium feature, Phoenix stores the selection locally by account. Joining unmuted sends the selected clip over voice. Clearing a server selection restores the global choice. To disable it everywhere, clear both global and per-server choices. Mute, deafen, suppression and push-to-talk remain active.
- Custom streaming settings pass the selected resolution and frame rate to the encoder. Network, hardware and server constraints still apply.

## Build

Use the repository's standard Windows build steps. To embed the pinned Windows x64 FFmpeg 7.1 executable, run these commands from the checkout in a disposable Python environment before building.

```powershell
python -m pip install imageio-ffmpeg==0.6.0
python packaging/prepare_encoder.py
cargo build --release --locked -p phoenix-app --bin discord-phoenix
```

The packaging script checks the encoder digest. Phoenix extracts it into a per-user cache on first use. Without the optional packaging step Phoenix looks for FFmpeg on PATH. The encoder binary is excluded from Git. Anyone redistributing a bundled build should review the FFmpeg build's GPL licensing and corresponding source requirements.
