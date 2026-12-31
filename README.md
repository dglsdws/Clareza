<div align="center">

<!-- The ending of each link makes GitHub show only the image of its own theme. -->
<a href="https://dglsdws.github.io/clareza-docs/#gh-light-mode-only"><img src="images/clareza/png/clareza-logotype-light.png" alt="Clareza" width="360"></a>
<a href="https://dglsdws.github.io/clareza-docs/#gh-dark-mode-only"><img src="images/clareza/png/clareza-logotype-dark.png" alt="Clareza" width="360"></a>

**Open your IFC models together and see what needs fixing**

[Download](https://github.com/dglsdws/clareza/releases/latest) · [Documentation](https://dglsdws.github.io/clareza-docs/) · [Documentação em português](https://dglsdws.github.io/clareza-docs/pt-BR/) · [Report a problem](https://github.com/dglsdws/clareza/issues)

</div>

Clareza is a free and open source BIM coordination tool. It opens the models of all disciplines in one place, checks their information, finds the clashes and keeps track of each problem until it is solved.

It runs on Windows, macOS and Linux, in English and Brazilian Portuguese. It needs no account, and your models stay on your computer.

This is an early version, and problems may still appear. If you find one, please [report it](https://github.com/dglsdws/clareza/issues): every report is welcome.

![The architecture, structure and air conditioning of a clinic, open together in Clareza](https://dglsdws.github.io/clareza-docs/screens/en/models-open.png)

## Features

| Feature | What it does |
|---|---|
| **Federation** | Opens several IFC models together (IFC2x3, IFC4 and IFC4.3) and [aligns](https://dglsdws.github.io/clareza-docs/view/models-and-alignment) the ones that are out of place. |
| **Information** | Checks the models against the [IDS](https://dglsdws.github.io/clareza-docs/check/ids) of the contract and against [your own rules](https://dglsdws.github.io/clareza-docs/check/rules), such as the minimum width of a door or the name of the files. |
| **Integrity** | Finds [errors in the IFC file itself](https://dglsdws.github.io/clareza-docs/check/integrity), and fixes many of them. |
| **Clashes** | Finds [what crosses and what is too close](https://dglsdws.github.io/clareza-docs/coordinate/clashes), and [what was modeled twice](https://dglsdws.github.io/clareza-docs/check/duplicates), which you can remove. The next run shows what is new and what has been resolved. |
| **Revisions** | [Compares two versions](https://dglsdws.github.io/clareza-docs/coordinate/revisions) of a model and shows in color what was added, removed, moved or changed. |
| **Issues** | Turns each problem into an [issue](https://dglsdws.github.io/clareza-docs/coordinate/issues) with an image, a person and a date, and exchanges them in BCF with the other disciplines. |
| **Report** | Puts the results on [one page](https://dglsdws.github.io/clareza-docs/check/report) to send or print. |
| **Data** | Shows the properties in a [table](https://dglsdws.github.io/clareza-docs/data/table), [edits](https://dglsdws.github.io/clareza-docs/data/editing) many elements at once and [cleans](https://dglsdws.github.io/clareza-docs/data/cleaning) what the file does not need. |

You can also [walk through the model](https://dglsdws.github.io/clareza-docs/home/walk-and-fly), cut it, measure it and color it by any property.

For those who want to go further, there are [scripts and extensions](https://dglsdws.github.io/clareza-docs/extensions/scripts) in Lua, a [command line](https://dglsdws.github.io/clareza-docs/mcp/commands) for automatic checks, and a [connection to the AI program](https://dglsdws.github.io/clareza-docs/mcp/connect-an-ai) that you already use.

![A beam in red and a duct in blue, with a mark where they meet](https://dglsdws.github.io/clareza-docs/screens/en/clash.png)

## Getting started

1. [Download](https://github.com/dglsdws/clareza/releases/latest) the file for your system. The page [Install](https://dglsdws.github.io/clareza-docs/getting-started/install) shows the steps, and what to do if the system shows a warning.
2. Follow the [first project](https://dglsdws.github.io/clareza-docs/getting-started/first-project), which goes from opening the models to the report.

Inside the program, **Help** or `F1` opens the page about what is on the screen.

## Contributing

You do not need to know how to program to help: [reporting a problem](CONTRIBUTING.md#3-problems), suggesting an idea or translating the program makes a difference. For the code, read [CONTRIBUTING.md](CONTRIBUTING.md) first.

## For developers

Clareza is written in Rust. To build it, you need [Rust](https://www.rust-lang.org/tools/install), in its current stable version, and a C compiler. On Windows, the Rust installer offers to install the latter.

```
cargo run --release -p clareza-app
cargo run --release -p clareza-cli -- --help
```

The first command opens the window, and the second runs the command line, whose program is called `clareza`.

| Folder | What it has |
|---|---|
| `crates` | The program, divided into libraries. The window is `clareza-app`, and what it does is in `clareza-core` |
| `images/clareza` | The name and the images |
| `installer` | What the installers need |
| `vendor` | Libraries that Clareza had to change |
| `xtask` | Development commands |

<details>
<summary>Building the installers</summary>

`cargo xtask pack` builds the files for distribution in `target/dist`:

- **Windows:** the installer and the zip. It needs [Inno Setup 6](https://jrsoftware.org/isinfo.php).
- **Linux:** the AppImage. It needs `strip`, `sha256sum`, `mksquashfs` and, in `APPIMAGE_RUNTIME`, the path of the [AppImage runtime](https://github.com/AppImage/type2-runtime/releases) and, in `APPIMAGE_SOURCE`, a git repository with its source. Without them, the error says what to download.
- **macOS:** the `.dmg`, for both kinds of processor. It needs the Xcode command line tools and `rustup target add aarch64-apple-darwin x86_64-apple-darwin`.

GitHub Actions builds the three, installs them and opens a model in each one: see `.github/workflows/downloads.yml`.

</details>

## License

GNU General Public License, version 3 or later, with an additional permission for extensions: see [COPYRIGHT.md](COPYRIGHT.md). The name and the images are governed by [TRADEMARKS.md](TRADEMARKS.md).
