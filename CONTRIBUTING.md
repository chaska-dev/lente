# Contributing to Lente

Thank you for helping make Lente better. Bug reports, translations, documentation, and code are all welcome, in English, Spanish, or Portuguese.

- [Reporting a bug](#reporting-a-bug)
- [Suggesting a feature](#suggesting-a-feature)
- [Setting up](#setting-up)
- [Sending a change](#sending-a-change)
- [Translations](#translations)
- [Bird's-eye view of the code](#birds-eye-view-of-the-code)
- [Publishing a version](#publishing-a-version)

## Reporting a bug

Look through the [open issues](https://github.com/chaska-dev/lente/issues) first. If yours is not there, [open one](https://github.com/chaska-dev/lente/issues/new) with:

- the version of Lente, shown in the settings, and your version of Windows
- the steps that cause it, what you expected, and what happened instead
- the site, if it happens on only one
- a screenshot, if it is something you can see

Hide names, messages, and anything else private in your screenshots, and never share the `%LOCALAPPDATA%\Lente` folder: it holds your sessions.

## Suggesting a feature

Open an issue and describe the problem before writing the code, so we can agree on the solution and you don't work for nothing.

**Good places to start**

- Fixing a bug you can reproduce
- Making something that exists clearer, faster, or easier to use with the keyboard or a screen reader
- Improving a translation or the documentation

**What will probably not be merged**

- Bots, automatic actions on accounts, or ways to hide from a site
- Anything that sends the user's data somewhere else
- Heavy dependencies or a second web engine: Lente has to stay light
- Large rewrites or style-only changes that nobody asked for

## Setting up

You need Windows, [Rust](https://rustup.rs) 1.92 or later, and the Visual Studio Build Tools with C++.

```powershell
git clone https://github.com/chaska-dev/lente.git
cd lente
cargo run
```

To keep your own accounts out of your tests, point `LENTE_DATA_DIR` to an empty folder:

```powershell
$env:LENTE_DATA_DIR = "$env:TEMP\lente-dev"
cargo run
```

If the linker fails with `LNK1104`, the path of the project is too long. Move it to a shorter one.

## Sending a change

1. Fork the repository and create a branch.
2. Make the change. Keep each pull request about one thing.
3. Add a test if the change can be tested without the window.
4. Run the same checks as GitHub:

   ```powershell
   cargo fmt --check
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```

5. Try it in the app, in the light and dark themes if it can be seen.
6. Open the pull request. Say what changes and why, and add before and after screenshots if it can be seen.

Commit messages start with a verb and say what the commit does: "Add English and Portuguese to the interface". Code and comments are in English.

If you use AI tools, review and test the result yourself. You should be able to explain every line you send.

Your contribution is published under the [MIT license](LICENSE) of the project.

## Translations

The interface is written in Spanish and translated into English and Portuguese.

- **Texts of the window** are in `ui/app.slint`, as `@tr("…")`. Their translations are in `ui/lang/en/LC_MESSAGES/lente.po` and `ui/lang/pt/LC_MESSAGES/lente.po`. `cargo test` fails if one is missing.
- **Messages from Rust** carry the three languages together, in this order: `tr(["Spanish", "English", "Portuguese"])`.

To improve a translation, edit its text and send the change. To add a language, open an issue first: it also needs changes in `src/language.rs` and in the messages from Rust.

## Bird's-eye view of the code

Lente is one Rust program. [Slint](https://slint.dev) draws the window, and WebView2, which comes with Windows, shows the pages. Each account has its own WebView2 profile, and that is what keeps the sessions apart.

| File | What it does |
|---|---|
| `ui/app.slint` | The interface |
| `src/app.rs` | Joins the window, the accounts, and their pages; decides what to suspend |
| `src/split.rs` | How the window is divided among several pages |
| `src/browser.rs` | Everything specific to WebView2 |
| `src/volume.js` | Runs inside the pages to scale their sound, as WebView2 can only mute |
| `src/sight.rs` | Whether the window can be seen, so the pages rest when it cannot |
| `src/config.rs` | Accounts, settings, and how they are saved |
| `src/picture.rs` | Account pictures and site logos |
| `src/language.rs` | The language of the interface |
| `src/links.rs` | Where a link that asks for a new window goes |
| `src/lock.rs` | The PIN or password of the lock |
| `src/picture.js` | How a page hands over the picture of a message |
| `src/notice.rs` | The notices in a corner of the screen |
| `src/menu.rs` | The menus of the rows of the list and of the links, in a window of their own |
| `src/runtime.rs` | Installs WebView2 if it is missing |
| `src/update.rs` | Finds, downloads, and installs new versions |
| `installer/lente.iss` | The installer, made with Inno Setup 6 |

## Publishing a version

For maintainers.

1. Raise the version in `Cargo.toml` and build, so `Cargo.lock` is updated.
2. Write what is new in `docs/releases/v0.2.0.md`, using the previous version as a model. Without that file, GitHub lists the changes.
3. Push everything to `main`. To rehearse without publishing, run the **Release** workflow by hand from the Actions tab.
4. Create the tag with the same number and push it:

   ```powershell
   git tag v0.2.0
   git push origin v0.2.0
   ```

GitHub builds the program, tests the installer, and publishes `Lente-Setup.exe` and `lente.exe`. If something fails, nothing is published.

Do not rename `lente.exe`: installed versions look for that file. They accept updates only from the releases of this repository, and check the SHA-256 that GitHub publishes.
