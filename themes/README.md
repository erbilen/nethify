# Nethify themes

Three color themes come with Nethify and work offline. Select one under **Themes** to apply it to your current layout.

- [Nar](nar.css) pairs cherry backgrounds with rose accents and a peach play button.
- [Boğaz](bogaz.css) brings turquoise controls to a deep blue background.
- [Kehribar](kehribar.css) combines warm walnut, honey gold and sage green.

| | What it is | Who gets it |
| --- | --- | --- |
| **A theme** | A whole look, like Spotify, Liquid Glass and Apple Music. Written in Rust, a part of the app | Everyone, with the next version of Nethify |
| **A color theme** | One CSS file in this folder that only names colors. It changes the colors of the theme it is used with; every theme keeps the one chosen for it. | Everyone, in the gallery of the app |
| **A change for yourself** | The settings of the theme in use, and Custom CSS over every theme | Only you |

CSS does not make a theme. A file that gives Liquid Glass other corners and colors stays with you, and a pull
request with one is not merged. Its colors alone can become a color theme.

## Suggest a theme

A theme decides where things are, how they are drawn and how they move. It is a pull request with Rust code,
and [AGENTS.md](AGENTS.md#part-one-a-theme) says where it goes and what it has to do. It can have
[settings of its own](AGENTS.md#settings-of-its-own). It is a lot of work, so show the idea in an
[issue](https://github.com/erbilen/nethify/issues) first.

[`spotify.css`](spotify.css), [`liquid-glass.css`](liquid-glass.css) and [`apple-music.css`](apple-music.css)
are not the themes themselves. They say who made them and what their sizes are.

## Suggest a color theme

**With an AI assistant.** Open **Themes** in Nethify, press **Copy guide for an AI** under **Suggest a
theme**, and paste it into the assistant you use. It asks what you would like, writes the file, tries it
with you and opens the pull request. The guide is [AGENTS.md](AGENTS.md), and an assistant that can read
links only needs its address.

**By hand.**

1. Press **New color theme** on the Themes page. It begins with the colors you have now, and you change them on
   its page. **Open file** there shows its file, which can do more: [AGENTS.md](AGENTS.md#all-colors) lists all
   colors.
2. Put your user name on GitHub after `@author` in the file. It is shown under the color theme, with your
   picture.
3. Press **Suggest for everyone** on its page. GitHub opens with the file filled in, and it is on your
   clipboard too, in case the page comes up empty. Press **Commit changes**, and GitHub guides you to a pull
   request. You can also add `themes/<name>.css` in a pull request yourself, with the title
   `Color theme: <name>`.

The theme tests check the file for missing values and unused colors. To update a color theme,
raise its `@version` and submit the changed file.

## Only for yourself

- **Settings of the theme in use** are under **Themes > Appearance**: the glass, corners, sizes and whatever else
  the theme offers. Every theme keeps its own.
- **A color theme** of your own does not have to be suggested to anybody.
- **Custom CSS** lies over every theme. A color or two that should always be so belong there, and
  [CUSTOM_CSS.md](CUSTOM_CSS.md) is the guide.

## How it works

Nethify loads the bundled colors first. It also reads community colors and screenshots from
the shared gallery. A gallery refresh keeps the three bundled colors at the top and skips duplicate IDs.

A color file supplies only recognized color values. It cannot run code or reach the network.
