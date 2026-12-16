# Third-party notices

Framewell's own code and assets are © RezzyOwO under the [Framewell License](LICENSE). The components below keep their own licenses. The Framewell License does not restrict any rights they give you.

## Bundled programs

- **FFmpeg and FFprobe** run as separate programs for GIF Studio and AVIF input. Framewell does not link FFmpeg libraries. The bundled FFmpeg is the gyan.dev 6.1.1 "essentials" build, licensed GPL-3.0. Its license and build description are in [notices/FFMPEG-LICENSE.txt](notices/FFMPEG-LICENSE.txt) and [notices/FFMPEG-README.txt](notices/FFMPEG-README.txt), and its matching source is [FFmpeg commit e38092ef93](https://github.com/FFmpeg/FFmpeg/commit/e38092ef93). FFprobe comes from [ffprobe-installer](https://github.com/SavageCore/node-ffprobe-installer), with its notices beside the executable. See [FFmpeg licensing](https://ffmpeg.org/legal.html).
- **ExifTool**, from exiftool-vendored (MIT), with ExifTool under the Perl Artistic License / GPL. Used for metadata inspection and keeping metadata on export.

## vips_compat.dll (LGPL-3.0-or-later)

The image resize, rotate, AVIF color and GIF palette code ships as the separate library `vips_compat.dll`, licensed LGPL-3.0-or-later. Its complete source is in [source/vips-compat](source/vips-compat), with the license texts. You may modify it and replace the DLL next to `Framewell.exe` with your own build. It reproduces arithmetic from:

- libvips 8.18 (LGPL-2.1-or-later, used under LGPL-3.0)
- libheif 1.23.5 YCbCr to RGB conversion (LGPL-3.0), © Dirk Farin and the libheif contributors
- libimagequant 2.4.1 (BSD-2-Clause), © Kornel Lesiński, Jef Poskanzer, Greg Roelofs
- cgif 0.5.4 (MIT), © Daniel Löbl

## Image engine

- **mozjpeg / libjpeg-turbo** (IJG, BSD-3-Clause and zlib licenses). This software is based in part on the work of the Independent JPEG Group.
- **libwebp** 1.6.0 (BSD-3-Clause), © Google Inc.
- **Little CMS 2** (MIT), © Marti Maria Saguer: color management behaviour.
- **resvg** (MIT or Apache-2.0): SVG watermarks, text and captions.
- libvips's built-in CMYK profile by Graeme W. Gill (public domain).
- Other Rust crates, each under its own license (mostly MIT or Apache-2.0).

## App window and interface

- **Tauri** (MIT or Apache-2.0) and the **Microsoft Edge WebView2 Runtime** installed on Windows.
- **Svelte** (MIT), **Lucide** icons (ISC), **Marked** (MIT), **DOMPurify** (Apache-2.0 or MPL-2.0), **fontkit** (MIT).

## Fonts

Outfit (The Outfit Project Authors), Bebas Neue (Dharma Type) and Anton (Vernon Adams), all under the SIL Open Font License 1.1. Their licenses are installed beside the font files.
