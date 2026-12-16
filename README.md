![Framewell](assets/banner.png)

<h1 align="center">Framewell</h1>

<p align="center">
  Photo editing and GIF making for VRChat pictures and clips, in one Windows app.<br>
  <a href="https://vrchat.rezzyowo.net/projects/framewell"><b>⬇️ Get Framewell</b></a> · <a href="https://discord.gg/yU4qyZxZmV">💬 Discord</a>
</p>

<p align="center">
  <a href="https://github.com/RezzyOwO/Framewell_Public/releases/latest"><img alt="Latest version" src="https://img.shields.io/github/v/release/RezzyOwO/Framewell_Public?label=version&color=79d8ba&labelColor=0a0a0a"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-79d8ba?labelColor=0a0a0a">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-79d8ba?labelColor=0a0a0a&logo=rust&logoColor=white">
  <a href="https://discord.gg/yU4qyZxZmV"><img alt="Discord" src="https://img.shields.io/badge/Discord-join-79d8ba?labelColor=0a0a0a&logo=discord&logoColor=white"></a>
</p>

<!-- SCREENSHOT: Photos editor with a real VRChat picture -->

I made Framewell because finishing a batch of VRChat photos used to take four tools: an editor, a watermark step, a GIF website and something to strip metadata. Then I'd export everything again because Discord said the file was too big. Now it's one app, and it handles most of that busywork for you.

## ⚡ Where it saves time

| Before | With Framewell |
| --- | --- |
| Editing and watermarking every photo one at a time | Edit one and apply it to the rest. The watermark goes in the right spot on portrait and landscape shots |
| Export, too big for Discord, lower the quality, export again | Pick a size like 10 MB and it finds the best quality that fits before you save |
| Fighting a GIF website and getting a blurry 40 MB file back | Trim, add captions and export with a Discord or X preset that already knows the limits |
| Forgetting to remove GPS and camera info before posting | Metadata is removed by default, and you can see what was in there |
| Clicking through `Pictures\VRChat` one month at a time | The gallery finds all your VRChat photos on every drive |
| Losing your edits when the app closes | Autosave brings the whole session back |

## 📸 Photos

<!-- SCREENSHOT: Photos editor -->

You get light, color, detail and 8-color HSL controls, and every slider has its own reset. Each photo keeps its own edits, or you can copy one look onto the whole set. There's a before/after slider and a 100% zoom at full resolution, and you can save a before/after image or a small slider page to share. Save the looks you like and reuse them on the next batch.

## 🏷️ Watermarks

Use an image (PNG, JPEG, or SVG, which stays sharp at any size) or plain text. Drag it where you want it or snap it to one of 9 positions, then set the margin, size and opacity. Framewell remembers where you put it on portrait, landscape and square photos, so new imports come in already placed. Your logos stay in a library for next time.

## 🎞️ GIF Studio

<!-- SCREENSHOT: GIF Studio with timeline and captions -->

Drop in MP4, MOV, WebM, MKV or AVI files, GIFs or photos and put them on a timeline. You can trim, split, reorder and undo, and clips snap into place. For loops there's reverse, ping-pong, speed and end-to-start blending, which hides the jump back to the start.

Captions get top and bottom bars plus up to 8 extra text layers, and the text sizes itself to fit. You also choose the canvas size, crop, FPS and palette. The Discord and X presets know their size limits, and paired export makes a Discord version and an X version at once. You can save your own GIF recipes and caption styles, and the preview plays the actual encoded GIF.

## 📤 Export

Save as PNG, JPEG or WebP. The preview shows the real file, its size and how it compares to the original. Set a size limit (1, 5, 10 MB or your own) and Framewell picks the best quality under it, shrinking the picture only if it has to. Batch naming covers prefixes, suffixes, numbered names and subfolders, and existing files are never overwritten. You can also keep a second copy without the watermark.

## 🔒 Privacy

GPS, camera, date and software tags are stripped unless you turn that off. The metadata inspector lists anything that could identify you, with its value, so you can check before you post. All editing happens on your PC, and your photos and videos are never uploaded.

## 🖼️ VRChat Gallery

<!-- SCREENSHOT: VRChat Gallery -->

The gallery finds your VRChat picture folders on any drive. Tiles appear at their final size right away and sharpen as they load, so the layout doesn't jump around. Pick photos from different months and send them to the editor together.

## 💾 Projects and recovery

Save a `.framewell` project with your edits, watermarks and GIF timelines and open it again later. If the app closes unexpectedly, autosave brings everything back. Starting fresh gives you 30 seconds to undo, and if you moved your original files, you can relink them.

## ✨ Everything else

- 🌙 Dark interface with an icon rail, one panel section at a time and smooth animations
- 🔄 Updates install themselves, are signature-checked and wait until your work is saved
- 👤 Your Discord name and avatar in the account card
- 📴 Works offline for up to 7 days

## 🦀 Rewritten in Rust

Version 0.16 is a full rewrite. The old version was an Electron app with a whole browser bundled in. The new one runs on a Rust engine in a much lighter window. All the features came over, and I tested the new engine against the old one on hundreds of images to make sure exports come out the same.

Measured on the same Windows PC, median of 5 runs:

| | 0.14.1 (Electron) | 0.16.0 (Rust) |
| --- | --- | --- |
| Download | 167 MiB | 55 MiB |
| Installed size | 609 MiB | 213 MiB |
| Memory 30 s after start | 116 MB | 87 MB |
| Startup | 0.75 s | 0.97 s |
| GIF export, 10 s 1080p clip, Discord HQ | 25 s | 26.5 s |

It's about a third of the size and uses a quarter less memory, though it starts a little slower. GIF export takes about as long because both versions use the same FFmpeg, and the GIFs come out identical.

## 🚀 Getting started

1. Request access and download the installer at [vrchat.rezzyowo.net/projects/framewell](https://vrchat.rezzyowo.net/projects/framewell)
2. Run the installer
3. Paste your key when Framewell opens

Exports go to `Pictures\Framewell Pictures` and `Videos\Framewell Videos`, in a folder per month, unless you pick somewhere else. Your original files are never changed.

You need Windows 10 or 11 (64-bit) and the Microsoft Edge WebView2 Runtime. Windows 11 already has it, and the installer tells you if it's missing.

## ❓ FAQ

<details>
<summary><b>Windows says "Windows protected your PC" when I run the installer</b></summary>

The installer isn't code-signed yet, so SmartScreen warns about it. Click **More info**, then **Run anyway**. Only download Framewell from the project page or this repo's releases.
</details>

<details>
<summary><b>How do I know my download is the real one?</b></summary>

Every release lists the installer's SHA-256 checksum. Run `Get-FileHash .\Framewell-0.16.0-Setup.exe` in PowerShell and compare. Updates are also signature-checked by the app before they install. More in [SECURITY.md](SECURITY.md).
</details>

<details>
<summary><b>Can I use my key on another PC?</b></summary>

Each key works on a limited number of PCs. If you hit the limit, remove an old PC from your account on vrchat.rezzyowo.net or ask me on Discord.
</details>

<details>
<summary><b>Does it work offline?</b></summary>

Yes. Framewell checks your key about once a day when you're online. Without internet it keeps working for up to 7 days, then it needs to go online once to check again.
</details>

<details>
<summary><b>I'm on an older version. Do I lose my settings?</b></summary>

No. Framewell updates itself, and your settings, presets, watermarks and projects stay where they are.
</details>

<details>
<summary><b>Where are my files?</b></summary>

Exports go to `Pictures\Framewell Pictures` and `Videos\Framewell Videos` unless you picked other folders. Settings, presets and recovery files are in `%APPDATA%\Framewell\Data`. Uninstalling keeps that folder.
</details>

<details>
<summary><b>Mac or Linux?</b></summary>

Not right now. Framewell runs on Windows 10 and 11 (64-bit).
</details>

<details>
<summary><b>I found a bug or have an idea</b></summary>

Open an [issue](https://github.com/RezzyOwO/Framewell_Public/issues/new/choose) or tell me on [Discord](https://discord.gg/yU4qyZxZmV). The full release history is in the [changelog](CHANGELOG.md).
</details>

## 🤝 Who gets access

Framewell is my personal program and I don't sell it. It's free and non-commercial, and I share it with friends and people I pick. Supporting me on [Patreon](https://www.patreon.com/cw/RezzyOwO) makes it more likely you'll get access, but it isn't a guarantee. Please keep your key to yourself.

## 🔐 What Framewell sends, and why

Framewell never uploads your photos, videos, projects or anything you make with it. It only talks to two places.

**vrchat.rezzyowo.net, to check your key.** Keys are personal and work on a limited number of PCs, so the app needs a way to tell PCs apart. When you enter your key, and then about once a day while you're online, it sends:

| What | Why |
| --- | --- |
| Your license key | To check that it's valid |
| A PC ID | So your key stays tied to your own PCs. It's a scrambled one-way code made from your Windows installation ID, and it can't be turned back into anything about you |
| Your PC's name (for example "GAMING-PC") | So you can tell your PCs apart if you ever need to free a slot |
| The Framewell version | So I know which versions are still in use and when it's safe to drop old ones |

Like any website, the server also sees your IP address while it answers. What comes back is a small signed pass that lets Framewell run offline for up to 7 days, plus the Discord name and avatar linked to your key for the account card. There are no ads, and nothing is sold or shared.

**vrchat.rezzyowo.net, anonymous usage counts.** While Framewell is open, it checks in when it starts, every 15 minutes, and when it closes. Each check-in carries your signed pass (so it counts for your key), a random ID for that launch, the Framewell and Windows version, which workspace is open, how long the window was in front, and counts like how many photos or GIFs you exported and in which format. It never includes file names, folders or pictures. You can turn it off in Settings → License → **Send anonymous usage counts**. The reply can carry a short message from me, like news or an update reminder, which shows as a banner.

**vrchat.rezzyowo.net, problem reports, only when you send one.** A report holds what you write, the error you saw, the Framewell and Windows version, and, if you leave **Include technical details** on, the recent errors and crash details. Your Windows user folder name and PC name are hidden. Reports are only sent automatically if you turn on **Send error reports automatically** in Settings (off by default).

**GitHub, to check for updates.** Framewell asks this repo's releases page whether a newer version exists and downloads it from there. GitHub handles that request like any other download.

If you want your key and PCs removed, ask me on [Discord](https://discord.gg/yU4qyZxZmV).

---

<p align="center">
  Made by <a href="https://x.com/RezzyOwO">RezzyOwO</a> · © RezzyOwO, all rights reserved · <a href="LICENSE">License</a> · <a href="THIRD-PARTY-NOTICES.md">Third-party notices</a>
</p>
