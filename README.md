<div align="center">

<img src=".github/readme/logo.svg" width="88" alt="">

# explite

**English** · [한국어](README-ko.md)

**A light file explorer for Windows that shows four folders on one screen**

One `explite.exe`, nothing to install. Free, with no ads.

[Quick start](#-quick-start) · [Features](#-features) · [Search words](#-search-words) · [Shortcuts](#-shortcuts) · [License](#-license)

<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/tour-still.svg"><img src=".github/readme/tour.svg" width="900" alt="A tour of explite that lights up split view, tabs in every pane, the folder tree, file search and Spotlight search in turn"></picture>

</div>

## 🚀 Quick start

1. Download the `.zip` from [Releases](https://github.com/Logoib/explite/releases/latest).
2. Unzip it wherever you like and run `explite.exe`.

The exe is not code-signed, so Windows may show "Windows protected your PC" the first time. Choose **More info → Run anyway**.

A short tour opens on the first run, and the `?` button at the top right brings it back.

## ✨ Features

<table>
<tr>
<td width="50%" valign="top">
<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/groups-still.svg"><img src=".github/readme/groups.svg" width="100%" alt="A tab becomes a group with a name and a color, more tabs join it, and a click on its label folds it down to a tab count"></picture>
</td>
<td width="50%" valign="middle">
<b>Tab groups, as in Chrome</b><br>
Right-click a tab to start a group, then name it and pick one of nine colors. Click the group's label to fold it down to a count of its tabs, and click it again to open it.
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/tree-still.svg"><img src=".github/readme/tree.svg" width="100%" alt="As the folder tree scrolls, parent folders stack up at the top"></picture>
<br><b>A folder tree that keeps your place</b><br>
Scroll as far as you like: the parent folders stay at the top. Click one to go there.
</td>
<td valign="top">
<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/search-still.svg"><img src=".github/readme/search.svg" width="100%" alt="Four searches typed in turn, each leaving only the files that match"></picture>
<br><b>Find any file by name</b><br>
<a href="https://www.voidtools.com">Everything</a> is built in and searches the whole PC quickly. Narrow results by type, such as pdf or docx, or by date modified: today, the last 7 days, or a range of days on a calendar.
</td>
</tr>
<tr>
<td valign="top">
<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/anywhere-still.svg"><img src=".github/readme/anywhere.svg" width="100%" alt="A search box opens over another program and finds a file"></picture>
<br><b>Spotlight search, from any program</b><br>
As with Spotlight on a Mac, press <kbd>Ctrl</kbd>+<kbd>Alt</kbd>+<kbd>Space</kbd> in any program and a search box opens over it.
</td>
<td valign="top">
<picture><source media="(prefers-reduced-motion: reduce)" srcset=".github/readme/themes-still.svg"><img src=".github/readme/themes.svg" width="100%" alt="The window changes through 13 color themes"></picture>
<br><b>13 color themes</b><br>
Five light and eight dark, Neo-Brutalism among them. Switch in Settings, where tab corners can be round or square too.
</td>
</tr>
</table>

- **The menus and icons you know**: folder views come from Windows itself, so the right-click menu is the one you already use.
- **WSL and network folders**: type the address to open one. Register network and cloud folders in Settings to search them too; the first index takes longer the more folders there are.
- **9 languages**: English, Korean, Japanese, Chinese (Simplified and Traditional), French, German, Spanish and Italian

<details>
<summary><b>See the real window</b></summary>
<br>

The moving pictures above are drawings made for this page. This is the program itself, in Korean:

![The explite window split into four panes, with file search on the right](.github/readme/screenshot.png)

</details>

## 🔎 Search words

| Type | To find |
|---|---|
| `pipe stress` | names with both words |
| `pipe \| stress` | names with either word |
| `pipe !draft` | names with "pipe" but not "draft" |
| `"pipe stress"` | that exact phrase, space included |
| `path:project pipe` | "project" in the path, "pipe" in the name |
| `*.dwg` | files ending in .dwg |

`|` and `path:` do not work in network folders you have not registered.

## ⚡ Shortcuts

| Keys | Action |
|---|---|
| `Alt+1` to `Alt+4` | Split into 1 to 4 panes |
| `Alt+Arrow` | Move to the next pane |
| `Ctrl+T` / `Ctrl+W` | New tab / close tab |
| `Ctrl+Shift+T` | Reopen a closed tab |
| `Ctrl+B` | Show or hide the folder tree |
| `Ctrl+Shift+F` | File search |
| `Ctrl+L` | Address bar |
| `Ctrl+Alt+Space` | Search from any program |

You can change all of them in Settings.

<details>
<summary><b>Where settings live, and how to remove explite</b></summary>
<br>

- Settings: `%APPDATA%\explite`
- Search index and Everything: `%LOCALAPPDATA%\explite`

If you turned on "Start with Windows", turn it off in Settings first. Then exit explite from the tray and delete `explite.exe` and the two folders above.

</details>

## 🛠 Build it yourself

On Windows, install [Rust](https://rustup.rs) (MSVC) and run this in the repository folder:

```
cargo build --release
```

You get `target\release\explite.exe`.

## 📄 License

explite is released under the [MIT License](LICENSE). The licenses of Everything and the libraries inside the exe are in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt). Please include both files when you pass the exe on.

explite is a personal project and is not affiliated with voidtools.
