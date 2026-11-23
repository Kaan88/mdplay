import sys, re
p = "ui/app.slint"
s = open(p, encoding="utf8").read()


def rep(a, b):
    global s
    if a not in s:
        sys.exit("missing: " + a[:60])
    s = s.replace(a, b, 1)


rep("ListView, LineEdit, ComboBox", "ListView, ScrollView, LineEdit, ComboBox")
rep("export struct Row {", "export struct TrackRow {\n    index: int,\n    rg: string,")
rep("""export struct Tab {
    name: string,
    active: bool,
}""", """export struct Tab {
    name: string,
    active: bool,
    items: string,
    duration: string,
    size: string,
}

// A run of consecutive tracks from one album, shown under a header with its cover.
export struct Group {
    title: string,
    cover: image,
    has-cover: bool,
    tracks: [TrackRow],
}""")
# Theme: foobar-like dark colours.
a = s.index("global Theme {")
b = s.index("component Icon")
s = s[:a] + """global Theme {
    in-out property <bool> dark: true;
    out property <color> chrome: dark ? #1b1b1b : #f0f0f0;
    out property <color> pane: dark ? #121212 : #ffffff;
    out property <color> border: dark ? #333333 : #c8c8c8;
    out property <color> text: dark ? #d8d8d8 : #1e1e1e;
    out property <color> strong: dark ? #f0f0f0 : #000000;
    out property <color> dim: dark ? #8c8c8c : #6d6d6d;
    out property <color> accent: dark ? #3d8fe0 : #3a7bd5;
    out property <color> group: dark ? #5fb2bd : #2a7f8a;
    out property <color> sel: dark ? #2a2a2a : #cce4f7;
    out property <color> sel-border: dark ? #d0d0d0 : #3a7bd5;
    out property <color> alt: dark ? #181818 : #f6f8fa;
    out property <color> header: dark ? #1b1b1b : #fbfbfb;
    out property <color> hover: dark ? #262626 : #e3eefb;
    out property <color> track: dark ? #3a3a3a : #d4d4d4;
    out property <color> tab-off: dark ? #232323 : #e6e6e6;
    out property <color> tab-on: dark ? #3a3a3a : #ffffff;
    out property <color> vis-bg: dark ? #0e0e0e : #f4f6f8;
    out property <color> shade: dark ? #00000080 : #00000040;
    out property <length> row-h: 20px;
    out property <length> group-h: 26px;
}

""" + s[b:]
rep("component Dialog inherits Rectangle {", """component SmallTab inherits Rectangle {
    in property <string> name;
    in property <bool> active;
    callback clicked;
    height: 20px;
    width: lbl.preferred-width + 14px;
    background: root.active ? Theme.tab-on : sta.has-hover ? Theme.hover : Theme.tab-off;
    border-width: 1px;
    border-color: Theme.border;
    lbl := Text { text: root.name; font-size: 11px; color: root.active ? Theme.strong : Theme.dim; }
    sta := TouchArea { clicked => { root.clicked(); } }
}

component InfoCell inherits VerticalLayout {
    in property <string> label;
    in property <string> value;
    spacing: 1px;
    Text { text: root.label; font-size: 9px; font-weight: 700; color: Theme.dim; }
    Text { text: root.value; font-size: 11px; font-weight: 700; color: Theme.strong; overflow: elide; }
}

component Meter inherits VerticalLayout {
    in property <string> label;
    in property <float> level;
    spacing: 3px;
    Text { text: root.label; font-size: 10px; font-weight: 700; color: Theme.dim; horizontal-alignment: center; }
    Rectangle {
        vertical-stretch: 1;
        background: Theme.dark ? #1c1c1c : #dde3ea;
        Rectangle {
            y: parent.height * (1 - root.level);
            height: parent.height * root.level;
            background: root.level > 0.95 ? #e04848 : #4fb07a;
        }
    }
}

component Dialog inherits Rectangle {""")
rep("in property <[Row]> rows;", """in property <[Group]> groups;
    in property <[string]> tab-names;
    in property <int> active-tab;
    in property <bool> group: true;
    in property <length> cover-col: 150px;
    in property <bool> show-vis: true;
    in property <string> side-props;
    in property <string> panel-artist-caps;
    in property <string> panel-album;
    in property <string> panel-length;
    in property <string> info-rate;
    in property <string> info-bitrate;
    in property <string> info-format;
    in property <string> info-plays;
    in property <string> info-rg;
    in property <string> info-source;
    in property <float> side-peak;""")
rep("""            MenuItem { title: (root.dark ? "✓ " : "    ") + "Dark mode"; activated => { root.action("dark"); } }""",
    """            MenuItem { title: (root.dark ? "✓ " : "    ") + "Dark mode"; activated => { root.action("dark"); } }
            MenuItem { title: (root.group ? "✓ " : "    ") + "Group by album (with covers)"; activated => { root.action("group"); } }
            MenuItem { title: (root.show-vis ? "✓ " : "    ") + "Visualizations"; activated => { root.action("vis"); } }""")
rep("""            MenuItem { title: "Seek ahead 10 s (Ctrl+Right)\"""", """            MenuSeparator { }
            MenuItem { title: (root.order == 0 ? "✓ " : "    ") + "Order: Default"; activated => { root.order-changed(0); } }
            MenuItem { title: (root.order == 1 ? "✓ " : "    ") + "Order: Repeat (playlist)"; activated => { root.order-changed(1); } }
            MenuItem { title: (root.order == 2 ? "✓ " : "    ") + "Order: Repeat (track)"; activated => { root.order-changed(2); } }
            MenuItem { title: (root.order == 3 ? "✓ " : "    ") + "Order: Shuffle (tracks)"; activated => { root.order-changed(3); } }
            MenuSeparator { }
            MenuItem { title: "Seek ahead 10 s (Ctrl+Right)\"""")
rep("""        Menu {
            title: "Tools";""", """        Menu {
            title: "Help";
            MenuItem { title: "About Tunebox"; activated => { root.action("about"); } }
        }
        Menu {
            title: "Tools";""")
# Main body.
a = s.index("    VerticalLayout {\n        spacing: 0;\n\n        // Toolbar")
b = s.index("    // One-line text prompt")
s = s[:a] + open("tools/body.slint", encoding="utf8").read() + s[b:]
open(p, "w", encoding="utf8").write(s)
print("ok")
