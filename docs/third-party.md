# Other people's work inside the app

The Mac and Windows apps carry `ffmpeg` and `ffprobe` as separate programs, so there is nothing else to install. They are built from unchanged source by [`ffmpeg.sh`](https://github.com/richardoyelabi/lookhere/blob/main/crates/desktop/packaging/ffmpeg.sh):

| | Version | License |
|---|---|---|
| [FFmpeg](https://github.com/FFmpeg/FFmpeg/tree/n8.1.4) | 8.1.4 | [LGPL 2.1 or later](https://github.com/FFmpeg/FFmpeg/blob/n8.1.4/COPYING.LGPLv2.1), with no GPL parts |
| [libvpx](https://github.com/webmproject/libvpx/tree/v1.17.0) | 1.17.0 | [BSD](https://github.com/webmproject/libvpx/blob/v1.17.0/LICENSE) |

You can replace them with your own build: they are in `Lookhere.app/Contents/MacOS`, or beside `lookhere-desktop.exe`.

The models it downloads keep their own licenses: PaddleOCR's are Apache-2.0 and Whisper's is MIT.
