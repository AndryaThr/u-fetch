---
summary: Settings apply from the computer to the request, and each value says where it comes from. Themes and shortcuts are set in the same place.
next: authentication.md, plugins.md, cli/settings.md
---

# Settings and shortcuts

`Ctrl+,` opens the settings. Under each value, u-fetch shows where it comes from and offers to go back to the inherited one.

## Levels

From weakest to strongest:

1. The defaults of the application.
2. The computer: `config\settings.default.yaml` in the installation folder on Windows, `/etc/u-fetch/settings.yaml` on Linux. An administrator can set a proxy or an authority there.
3. You: `%APPDATA%\u-fetch\settings.yaml` on Windows, `~/.config/u-fetch/settings.yaml` on Linux.
4. The collection, then the folder, then the request, for what concerns requests.
5. The options of the command line.

The file can be edited by hand: a change is applied at once, and an invalid value is ignored with a warning. [`ufetch settings`](cli/settings.md) does the same in a terminal.

## Network accesses

u-fetch contacts no server of its own accord. Automatic fetch and the search for updates are off by default. There is no telemetry: a feedback leaves only when you write one and click “Send”.

## Appearance

The **Appearance** page shows a preview that follows your choices:

- **Color mode**: light, dark, or the one of the system.
- **Color scheme**: more than twenty schemes, each with a light and a dark version. Two are made for color blindness and high contrast.
- **Accent color**: replaces the one of the scheme.
- **Design style**: flat, cards, soft, outline or sharp.
- **Borders between areas** and **method labels**.

**Edit the schemes** opens the editor. Duplicate a built-in scheme, change its colors, and check the preview and the contrasts shown next to them. You can also import a VS Code theme. Each version is a file, `<name>-light.yaml` or `<name>-dark.yaml`, in the `themes` folder of your settings.

## Shortcuts

| Shortcut                     | Action                         |
| ---------------------------- | ------------------------------ |
| `Ctrl+K`                     | Command palette                |
| `Ctrl+Enter`                 | Send the request               |
| `Ctrl+S`                     | Save                           |
| `Ctrl+T`, `Ctrl+W`           | New tab, close the tab         |
| `Ctrl+Shift+T`               | Reopen the closed tab          |
| `Ctrl+Tab`, `Ctrl+Shift+Tab` | Next tab, previous tab         |
| `Ctrl+Shift+F`               | Search in all the collections  |
| `Ctrl+1` to `Ctrl+9`         | Favourite collection           |
| `Ctrl+B`                     | Show or hide the sidebar       |
| `Ctrl+Alt+L`                 | Response below or beside       |
| `Ctrl+=`, `Ctrl+-`, `Ctrl+0` | Zoom in, zoom out, normal size |
| `Ctrl+Shift+N`               | New window                     |
| `Ctrl+,`                     | Settings                       |

Shortcuts can be changed in **Settings > Keyboard shortcuts**.
