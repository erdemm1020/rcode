#!/usr/bin/env python3
"""Writes the themes of the market (market/*.toml and market/index.toml).

Each theme is a palette after a well-known colour scheme; the mapping from the
palette to rcode's elements is the same for all of them.
usage: python3 -I scripts/themes.py
"""
from pathlib import Path

MARKET = Path(__file__).resolve().parent.parent / "market"

# background, panel, current line, selection, text, gutter, comment, accent,
# red, orange, yellow, green, cyan, blue, purple
COLOURS = "bg panel line sel fg gutter comment accent red orange yellow green cyan blue purple"
# Palette names used by: keyword string number function type property operator
SYNTAX = "keyword string number function type property operator"
USUAL = "purple green orange blue yellow red cyan"

# name | title | after | licence | colours | syntax roles
DARK = """
dracula|Dracula|Dracula Theme|MIT|282a36 21222c 313442 44475a f8f8f2 6272a4 6272a4 bd93f9 ff5555 ffb86c f1fa8c 50fa7b 8be9fd 6aa9ff bd93f9|accent_pink yellow purple green cyan cyan accent_pink
nord|Nord|Arctic Ice Studio|MIT|2e3440 272c36 3b4252 434c5e d8dee9 4c566a 616e88 88c0d0 bf616a d08770 ebcb8b a3be8c 8fbcbb 81a1c1 b48ead|blue green purple accent cyan cyan blue
gruvbox-dark|Gruvbox sombre|morhetz|MIT|282828 1d2021 32302f 504945 ebdbb2 665c54 928374 fabd2f fb4934 fe8019 fabd2f b8bb26 8ec07c 83a598 d3869b|red green purple green yellow blue orange
solarized-dark|Solarized sombre|Ethan Schoonover|MIT|002b36 00212b 073642 0a4a5c 93a1a1 4a6670 586e75 268bd2 dc322f cb4b16 b58900 859900 2aa198 268bd2 6c71c4|green cyan accent_pink blue yellow blue green
monokai|Monokai|Wimer Hazenberg, version de VS Code|MIT|272822 1e1f1c 3e3d32 49483e f8f8f2 75715e 75715e a6e22e f92672 fd971f e6db74 a6e22e 66d9ef 66d9ef ae81ff|red yellow purple green cyan orange red
tokyo-night|Tokyo Night|enkia|MIT|1a1b26 16161e 292e42 33467c c0caf5 3b4261 565f89 7aa2f7 f7768e ff9e64 e0af68 9ece6a 7dcfff 7aa2f7 bb9af7|purple green orange blue cyan red cyan
tokyo-night-storm|Tokyo Night Storm|enkia|MIT|24283b 1f2335 292e42 364a82 c0caf5 3b4261 565f89 7aa2f7 f7768e ff9e64 e0af68 9ece6a 7dcfff 7aa2f7 bb9af7|purple green orange blue cyan red cyan
catppuccin-mocha|Catppuccin Mocha|Catppuccin|MIT|1e1e2e 181825 2a2b3c 45475a cdd6f4 585b70 6c7086 cba6f7 f38ba8 fab387 f9e2af a6e3a1 94e2d5 89b4fa cba6f7|purple green orange blue yellow blue cyan
catppuccin-macchiato|Catppuccin Macchiato|Catppuccin|MIT|24273a 1e2030 303347 494d64 cad3f5 5b6078 6e738d c6a0f6 ed8796 f5a97f eed49f a6da95 8bd5ca 8aadf4 c6a0f6|purple green orange blue yellow blue cyan
catppuccin-frappe|Catppuccin Frappé|Catppuccin|MIT|303446 292c3c 3b3f52 51576d c6d0f5 626880 737994 ca9ee6 e78284 ef9f76 e5c890 a6d189 81c8be 8caaee ca9ee6|purple green orange blue yellow blue cyan
rose-pine|Rosé Pine|Rosé Pine|MIT|191724 1f1d2e 26233a 403d52 e0def4 524f67 6e6a86 c4a7e7 eb6f92 ebbcba f6c177 9ccfd8 9ccfd8 31748f c4a7e7|blue yellow orange orange cyan purple comment
rose-pine-moon|Rosé Pine Moon|Rosé Pine|MIT|232136 2a273f 2f2b47 44415a e0def4 56526e 6e6a86 c4a7e7 eb6f92 ea9a97 f6c177 9ccfd8 9ccfd8 3e8fb0 c4a7e7|blue yellow orange orange cyan purple comment
kanagawa-wave|Kanagawa Wave|rebelot|MIT|1f1f28 16161d 2a2a37 2d4f67 dcd7ba 54546d 727169 7e9cd8 c34043 ffa066 e6c384 98bb6c 7aa89f 7e9cd8 957fb8|purple green accent_pink blue cyan yellow orange
kanagawa-dragon|Kanagawa Dragon|rebelot|MIT|181616 12120f 282727 2d4f67 c5c9c5 625e5a 737c73 8ba4b0 c4746e b6927b c4b28a 8a9a7b 8ea4a2 8ba4b0 8992a7|purple green accent_pink blue cyan yellow orange
everforest-dark|Everforest sombre|sainnhe|MIT|2d353b 232a2e 343f44 475258 d3c6aa 59666c 859289 a7c080 e67e80 e69875 dbbc7f a7c080 83c092 7fbbb3 d699b6|red green purple green yellow blue orange
ayu-dark|Ayu sombre|dempfi|MIT|0b0e14 0f131a 131721 273747 bfbdb6 464b57 626a73 e6b450 f07178 ff8f40 ffb454 aad94c 95e6cb 59c2ff d2a6ff|orange green purple yellow blue blue orange
ayu-mirage|Ayu Mirage|dempfi|MIT|1f2430 1c212b 242936 34455a cccac2 515966 6c7a8b ffcc66 f28779 ffad66 ffd173 d5ff80 95e6cb 73d0ff dfbfff|orange green purple yellow blue blue orange
github-dark|GitHub sombre|Primer|MIT|0d1117 010409 161b22 264f78 e6edf3 6e7681 8b949e 58a6ff ff7b72 ffa657 d29922 7ee787 a5d6ff 79c0ff d2a8ff|red cyan blue purple orange blue red
night-owl|Night Owl|Sarah Drasner|MIT|011627 01111d 0b2942 1d3b53 d6deeb 4b6479 637777 82aaff ef5350 f78c6c ecc48d addb67 7fdbca 82aaff c792ea|purple yellow orange blue green cyan purple
palenight|Palenight|Material Theme|MIT|292d3e 232635 32374d 3c435e a6accd 4e5579 676e95 82aaff f07178 f78c6c ffcb6b c3e88d 89ddff 82aaff c792ea|purple green orange blue yellow red cyan
horizon|Horizon|jolaleye|MIT|1c1e26 16161c 232530 2e303e d5d8da 4c4e5c 6c6f93 e95678 e95678 f09483 fab795 29d398 59e3e3 26bbd9 b877db|purple orange orange blue yellow red cyan
synthwave-84|SynthWave '84|Robb Owen|MIT|262335 241b2f 34294f 463465 f0eff1 5a5377 848bbd ff7edb fe4450 f97e72 fede5d 72f1b8 36f9f6 03edf9 c792ea|yellow orange orange cyan red accent_pink yellow
iceberg|Iceberg|cocopon|MIT|161821 0f1117 1e2132 272c42 c6c8d1 444b71 6b7089 84a0c6 e27878 e2a478 e2a478 b4be82 89b8c2 84a0c6 a093c7|blue cyan purple orange green cyan blue
"""

LIGHT = """
gruvbox-light|Gruvbox clair|morhetz|MIT|fbf1c7 f2e5bc ebdbb2 d5c4a1 3c3836 a89984 928374 b57614 9d0006 af3a03 b57614 79740e 427b58 076678 8f3f71|red green purple green yellow blue orange
solarized-light|Solarized clair|Ethan Schoonover|MIT|fdf6e3 eee8d5 f3ecd9 ddd6c1 586e75 93a1a1 93a1a1 268bd2 dc322f cb4b16 b58900 718c00 1f8a82 1c6fb0 6c71c4|green cyan accent_pink blue yellow blue green
catppuccin-latte|Catppuccin Latte|Catppuccin|MIT|eff1f5 e6e9ef e4e7ee bcc0cc 4c4f69 9ca0b0 8c8fa1 8839ef d20f39 fe640b b8730f 358a24 138088 1e66f5 8839ef|purple green orange blue yellow blue cyan
rose-pine-dawn|Rosé Pine Dawn|Rosé Pine|MIT|faf4ed fffaf3 f2e9e1 dfdad9 464261 9893a5 8a86a0 907aa9 b4637a c0605c b0730e 286983 3f7f8c 286983 7e659c|blue yellow orange orange cyan purple comment
ayu-light|Ayu clair|dempfi|MIT|fcfcfc f3f4f5 eceef0 d1e4f4 4f545a a6acb3 8a9199 f2ae49 e65050 d9701a b8860b 5c8f00 2f8f78 2476c4 8a5bbd|orange green purple yellow blue blue orange
github-light|GitHub clair|Primer|MIT|ffffff f6f8fa f0f2f4 b6d7ff 1f2328 8c959f 6e7781 0969da cf222e 953800 9a6700 116329 0a3069 0550ae 8250df|red cyan blue purple orange blue red
everforest-light|Everforest clair|sainnhe|MIT|fdf6e3 f4f0d9 efebd4 e0dcc7 4f5b62 a6b0a0 829181 6f8f00 c9403d c0611a a67700 6f8100 2b8a6e 2a78a0 b0538c|red green purple green yellow blue orange
tokyo-night-day|Tokyo Night Day|enkia|MIT|e1e2e7 d0d5e3 d4d6e4 b7c1e3 343b58 8990b3 6b72a0 2e7de9 c0305f a8520a 7d5c26 4d6b2c 00698c 2264c4 7a3fd0|purple green orange blue cyan red cyan
kanagawa-lotus|Kanagawa Lotus|rebelot|MIT|f2ecbc e5ddb0 e7dba0 c9cbd1 45455c 8a8980 716e61 4d699b c84053 b35b00 77713f 5a7a3c 4e7d70 4d699b 624c83|purple green accent_pink blue cyan yellow orange
"""

# Pinks, for the few palettes whose scheme has one distinct from red.
PINK = {"dracula": "ff79c6", "solarized-dark": "d33682", "solarized-light": "d33682",
        "kanagawa-wave": "d27e99", "kanagawa-dragon": "a292a3", "kanagawa-lotus": "b35b79",
        "synthwave-84": "ff7edb"}


def mix(top, bottom, amount):
    """`amount` of `top` over `bottom`."""
    channels = (round(int(top[i:i + 2], 16) * amount + int(bottom[i:i + 2], 16) * (1 - amount))
                for i in (0, 2, 4))
    return "".join(f"{c:02x}" for c in channels)


def theme(name, title, after, colours, roles, dark):
    c = dict(zip(COLOURS.split(), colours.split(), strict=True))
    c["accent_pink"] = PINK.get(name, c["red"])
    s = {k: c[v] for k, v in zip(SYNTAX.split(), roles.split(), strict=True)}
    strong = mix("ffffff" if dark else "000000", c["fg"], 0.35)
    focus = mix(c["accent"], c["bg"], 0.30 if dark else 0.25)
    match = mix(c["yellow"], c["bg"], 0.35)
    rule = mix(c["gutter"], c["bg"], 0.6)
    border = c["comment"]
    h = lambda key: f'"#{c[key]}"'
    pair = lambda fg, bg, extra="": f'{{ fg = "#{fg}", bg = "#{bg}"{extra} }}'
    only = lambda value, extra="": f'{{ fg = "#{value}"{extra} }}'
    lines = [
        f"# {title}, d'après {after}. Écrit par scripts/themes.py.",
        f'inherits = "{"one-dark" if dark else "one-light"}"',
        "",
        "[ui]",
        f"text = {pair(c['fg'], c['bg'])}",
        f'current_line = {{ bg = "#{c["line"]}" }}',
        f"gutter = {h('gutter')}",
        f"gutter_current = {h('fg')}",
        f'selection = {{ bg = "#{c["sel"]}" }}',
        f'search_match = {{ bg = "#{match}" }}',
        f"status = {pair(c['fg'], c['line'])}",
        f"label = {only(strong, ', bold = true')}",
        f"hint = {h('comment')}",
        f"ghost = {only(c['comment'], ', italic = true')}",
        f"link = {only(c['blue'], ', underline = true')}",
        f"separator = {pair(rule, c['bg'])}",
        f"tab_bar = {pair(c['comment'], c['panel'])}",
        f"tab_shown = {pair(c['fg'], c['bg'])}",
        f"tab_focused = {pair(strong, c['bg'], ', bold = true')}",
        f"panel = {pair(c['fg'], c['panel'])}",
        f"panel_root = {pair(strong, c['panel'], ', bold = true')}",
        f"panel_selected = {pair(c['fg'], c['line'])}",
        f"panel_focused = {pair(strong, focus)}",
        f"popup = {pair(c['fg'], c['panel'])}",
        f"popup_border = {pair(border, c['panel'])}",
        f"error = {only(c['red'], ', underline = true')}",
        f"error_gutter = {only(c['red'], ', bold = true')}",
        f"warning = {only(c['yellow'], ', underline = true')}",
        f"warning_gutter = {only(c['yellow'], ', bold = true')}",
        f"information = {only(c['blue'], ', underline = true')}",
        f"git_added = {h('green')}",
        f"git_modified = {h('orange')}",
        f"git_deleted = {h('red')}",
        "",
        "[syntax]",
        f"comment = {only(c['comment'], ', italic = true')}",
        f'keyword = "#{s["keyword"]}"',
        f'string = "#{s["string"]}"',
        f'"string.escape" = {h("cyan")}',
        f'"string.special" = {h("cyan")}',
        f"escape = {h('cyan')}",
        f'number = "#{s["number"]}"',
        f'boolean = "#{s["number"]}"',
        f'constant = "#{s["number"]}"',
        f'function = "#{s["function"]}"',
        f'"function.macro" = {h("cyan")}',
        f'constructor = "#{s["type"]}"',
        f'type = "#{s["type"]}"',
        f'property = "#{s["property"]}"',
        f'"variable.builtin" = {h("red")}',
        f'"variable.parameter" = {only(c["orange"], ", italic = true")}',
        f'operator = "#{s["operator"]}"',
        f"punctuation = {h('fg')}",
        f'"punctuation.special" = {h("red")}',
        f"delimiter = {h('fg')}",
        f"attribute = {h('orange')}",
        f"tag = {h('red')}",
        f"label = {h('red')}",
        f'module = "#{s["type"]}"',
        f'"text.title" = {only(c["red"], ", bold = true")}',
        f'"text.literal" = {h("green")}',
        '"text.emphasis" = { italic = true }',
        '"text.strong" = { bold = true }',
        f'"text.uri" = {only(c["cyan"], ", underline = true")}',
        f'"text.reference" = {h("blue")}',
    ]
    return "\n".join(lines) + "\n"


def main():
    MARKET.mkdir(exist_ok=True)
    index = ["# Catalogue des thèmes proposés par le marché. Écrit par scripts/themes.py."]
    for table, dark in ((DARK, True), (LIGHT, False)):
        for row in table.strip().splitlines():
            name, title, after, licence, colours, roles = row.split("|")
            text = theme(name, title, after, colours, roles, dark)
            (MARKET / f"{name}.toml").write_text(text, encoding="utf-8", newline="\n")
            index += ["", "[[theme]]", f'name = "{name}"', f'title = "{title}"',
                      f"dark = {str(dark).lower()}", f'after = "{after}"',
                      f'licence = "{licence}"']
    (MARKET / "index.toml").write_text("\n".join(index) + "\n", encoding="utf-8", newline="\n")
    print(f"{index.count('[[theme]]')} thèmes")


if __name__ == "__main__":
    main()
