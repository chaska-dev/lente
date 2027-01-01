<div align="center">

<img src="assets/lente.svg" width="88" alt="">

# Lente

Several accounts of any website in one window, each with its own session.<br>Lightweight, written in Rust, for Windows.

**English** · [Español](README.es.md) · [Português](README.pt.md)

<a href="https://github.com/chaska-dev/lente/releases/latest/download/Lente-Setup.exe"><img src="docs/en/download.svg" alt="Download for Windows"></a>

Free and open source · 64-bit Windows 10 and 11 · [All versions](https://github.com/chaska-dev/lente/releases/latest)

<img src="docs/en/four-accounts.png" width="860" alt="Four accounts at once in Lente">

</div>

## What it does

- **Separate sessions.** Several accounts of the same site, without signing out of one to use another. You sign in once to each.
- **Up to four at once.** Drag an account over the page and the others make room wherever you take it.
- **Desktop or phone format** for each account, with no emulator.
- **Lightweight.** The app uses about 13 MB of memory, plus what each page needs. Accounts you are not looking at are suspended after 5 minutes and stay signed in; you choose the time. They load again only when you press Start.
- **Links go to the right account.** A link to X opens in your X account. If several accounts fit, a menu asks which one; if none does, your browser opens it. Ctrl + click always uses the browser.
- **Messages in the corner you choose.** A notice shows who wrote, in which account, and the message. Click it to open the conversation. If a site only plays a sound or counts unread messages, the notice just says there is something new. For WhatsApp to show the message, turn on notifications in its own settings. **Private notices** in Settings shows only the name and the photo you gave the account. Suspended accounts send none.
- **Lock with a PIN or password**, if you want it. Lente asks for it when it opens, when you press Ctrl + L, or after a while without using it. Meanwhile, no account is in sight.
- **Sound for each account.** Mute it or set its volume, and see which ones are playing.
- **A list your way.** Colored folders, separators, your own pictures, and the logo of the site in the corner you prefer.
- **Light or dark theme**, or the one Windows uses.
- **In English, Spanish, and Portuguese.** It follows the language of Windows, and you can change it in the settings.
- **Updates itself** when you say so: it tells you at the top, and it takes two clicks.

<table>
<tr>
<td width="50%"><img src="docs/en/drag.png" alt="Drag an account and the others make room for it"></td>
<td width="50%"><img src="docs/en/add.png" alt="Add an account of any website"></td>
</tr>
<tr>
<td align="center">Drag an account and the others make room for it</td>
<td align="center">Add an account of any website</td>
</tr>
</table>

<div align="center"><img src="docs/en/dark.png" width="720" alt="Dark theme"><br>Dark theme</div>

*The accounts and pages in the screenshots are made up.*

## Install

1. Download [`Lente-Setup.exe`](https://github.com/chaska-dev/lente/releases/latest/download/Lente-Setup.exe) and open it. It does not ask for administrator rights.
2. Choose the folder. The installer checks for WebView2, the Microsoft component that shows the pages, and installs it only if it is missing.

Rather not install anything? [`lente.exe`](https://github.com/chaska-dev/lente/releases/latest/download/lente.exe) works on its own, from any folder.

Lente is not digitally signed yet, so Windows may show "Windows protected your PC". To continue, choose **More info** and **Run anyway**. Each version publishes the SHA-256 of its files.

An update replaces only the program: your accounts and sessions stay as they were, and nothing you already have is installed again.

## Your data

Everything stays on your computer, in `%LOCALAPPDATA%\Lente`. Lente does not see or store your passwords, and it has no server. To find new versions it asks GitHub when it opens and once a day; you can turn that off in the settings. Anyone who can open your Windows user can open your sessions, as in a browser. The lock of Lente stops a curious person, but it does not encrypt the data: it does not stop someone who copies the files. Cookies are stored encrypted with Windows data protection, tied to your user; that does not protect you from a virus running in your own session.

SmartScreen, Microsoft's protection against dangerous sites, is on, and for that it may check the addresses you visit with Microsoft.

It automates nothing: it is not a bot, and it does not hide your IP address.

## Limits

- Windows only.
- Phone format shows the mobile website, not the app.
- Going back to a suspended account reloads the page: unsent text is lost, and it gets no notifications in the meantime.
- Some sites, such as Google, may refuse to sign you in inside another app.

## Build

You need [Rust](https://rustup.rs) 1.92 or later and the Visual Studio Build Tools with C++.

```powershell
cargo run --release
```

Want to help? Read [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE). The interface uses [Slint](https://slint.dev) under its Royalty-free License 2.0, which asks for its attribution to be shown: it is in the settings, do not remove it. The names and logos of the sites belong to their owners; Lente is not affiliated with them.
