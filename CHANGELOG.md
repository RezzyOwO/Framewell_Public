# 📝 Changelog

## 0.17.1 · December 2026

- Updates keep working after the download page moves to a new address. Install this one before then so future updates reach you automatically.

## 0.17.0 · December 2026

- 🐞 **Report a problem.** A new button in Settings and on every error message, and an offer to send a report after a crash. You can see exactly what's sent.
- 📣 **Messages from the website.** News and update reminders show as a small banner.
- 📊 **Anonymous usage counts.** Time in the app and export counts, never files or pictures. You can turn it off in Settings.

## 0.16.0 · December 2026

The big one: Framewell is rebuilt from the ground up in Rust.

- 🦀 **New engine.** A native Rust engine in a lightweight window replaces Electron. The download is about 3x smaller (55 MiB), it takes 65% less disk space and uses about 25% less memory. Exports come out the same as before.
- 🎨 **New look.** An icon rail with a right-side inspector, side panels that show one section at a time, and smooth animations everywhere.
- 🖼️ **Faster gallery.** Tiles appear at their final size right away and sharpen as they load.
- 🔑 **License keys.** Framewell asks for your personal key on first start. Your Discord name and avatar show in the account card, and the app works offline for up to 7 days.
- 🔄 **Signed updates.** Every update is signature-checked before it installs.
- 🔤 **Open fonts.** Captions and text watermarks use Outfit, Bebas Neue and Anton. Projects that used the old fonts open with these instead.

## 0.14.1

- Updates show download progress, and a status window stays visible while the update installs and Framewell restarts.
- Only one copy of Framewell runs at a time.
- An update only counts as done once the new version has actually opened. If an update fails, automatic retries pause and Settings lets you retry by hand.

## 0.14.0

- GIFs are encoded when you open Export, so editing stays quick.
- Framewell starts with a clean workspace. Closing with unsaved work asks whether to save, and File → Recover previous workspace brings back your last session.
- Gallery rows fill the full width, keep portrait and landscape framing, and use sharper thumbnails.
- Exports go to `Pictures\Framewell Pictures` and `Videos\Framewell Videos` by default, in a folder per month.
- Resizable side panels, a platform preset browser for GIFs, saved looks and recipes with thumbnails, color swatches, and extra caption layers with their own backgrounds.
- Reverse, ping-pong, speed and end-to-start blending for GIF loops.
- Paired Discord and X GIF export.
- Watermark positions are remembered separately for portrait, landscape and square photos.

## 0.10.1

- Fixed automatic updates that could fail silently before installing.

## 0.10.0

- Uploaded watermarks apply to every photo and to future imports.
- Captions support mixed case, alignment, and separate top and bottom background bars.
- Save GIF recipes and caption styles and reuse them.
- GIF export shows real progress with cancel and retry.

## 0.9.1

- Fixed the installer for install folders that don't exist yet.

## 0.9.0

- Gallery listings appear right away, with thumbnails that load progressively and a cache on disk.
- Starting fresh gives you 30 seconds to undo.
- GIF previews loop within the selected range. Drag the selection, snap to frames and edges, and hold Shift to skip snapping.
- Top and bottom captions with font, size, outline, color, alignment and shadow controls.
- Framewell data lives in `%APPDATA%\Framewell\Data` by default.
- New installer with a custom install folder that keeps your data when you uninstall.
