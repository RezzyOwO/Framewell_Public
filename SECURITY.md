# 🔐 Security

## Reporting a problem

If you find a security problem in Framewell, its installer, its updates or the license check, please report it privately so it can be fixed before anyone misuses it:

- Use **[Report a vulnerability](https://github.com/RezzyOwO/Framewell_Public/security/advisories/new)** in this repo's Security tab, or
- Send me a direct message on [Discord](https://discord.gg/yU4qyZxZmV).

Please don't open a public issue for security problems, and never post a license key anywhere public. I'll reply as soon as I can and let you know when it's fixed.

## Supported versions

Only the latest release gets fixes. Framewell updates itself, so staying on the latest version is usually automatic.

## How downloads are protected

- Every update is signed. Framewell checks the signature against a key built into the app before installing anything, and refuses an update that doesn't match.
- Each release lists the SHA-256 checksum of the installer, so you can confirm your download is the original. In PowerShell:

  ```powershell
  Get-FileHash .\Framewell-0.16.0-Setup.exe -Algorithm SHA256
  ```

  The result should match the checksum in the release notes and in `SHA256SUMS.txt`.

## What the app sends

See [What Framewell sends, and why](README.md#-what-framewell-sends-and-why) in the README.
