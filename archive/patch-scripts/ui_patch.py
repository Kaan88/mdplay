"""One-off edit of ui/app.slint for the second feature batch."""
import sys

p = sys.argv[1]
s = open(p, encoding="utf8").read()


def rep(old, new):
    global s
    if old not in s:
        sys.exit("missing: " + old[:60])
    s = s.replace(old, new, 1)


# Wheel on a bar nudges it (used for volume).
rep("""    callback moved(float);
    height: 20px;""", """    in property <float> wheel-step: 0;
    callback moved(float);
    height: 20px;""")
rep("""        moved => {
            if (self.pressed && root.enabled) {
                root.moved(max(0, min(1, self.mouse-x / self.width)));
            }
        }
    }
}""", """        moved => {
            if (self.pressed && root.enabled) {
                root.moved(max(0, min(1, self.mouse-x / self.width)));
            }
        }
        scroll-event(e) => {
            if (root.wheel-step == 0) { return reject; }
            root.moved(max(0, min(1, root.value + (e.delta-y > 0 ? root.wheel-step : -root.wheel-step))));
            return accept;
        }
    }
}

component TagField inherits HorizontalLayout {
    in property <string> label;
    in-out property <string> value;
    spacing: 8px;
    Text { width: 70px; text: root.label; font-size: 12px; color: Theme.dim; vertical-alignment: center; }
    LineEdit { horizontal-stretch: 1; text <=> root.value; }
}""")

rep("""    in-out property <string> rename-text;""", """    in-out property <string> rename-text;
    in property <bool> show-panel: true;
    in property <image> cover;
    in property <bool> has-cover;
    in property <string> panel-title;
    in property <string> panel-artist;
    in property <string> panel-info;
    in property <int> rg-mode;
    in property <int> queue-len;
    in-out property <string> tag-artist;
    in-out property <string> tag-title;
    in-out property <string> tag-album;
    in-out property <string> tag-track;
    in-out property <string> tag-genre;
    in-out property <string> tag-year;
    in property <string> tag-error;""")
rep("""    callback rename(string);""", """    callback rename(string);
    callback save-tags();""")

rep("""            MenuItem { title: "Remove playlist"; activated => { root.action("remove-pl"); } }""",
    """            MenuItem { title: "Duplicate playlist"; activated => { root.action("dup-pl"); } }
            MenuItem { title: "Remove playlist"; activated => { root.action("remove-pl"); } }""")
rep("""            MenuItem { title: "Remove selected (Del)"; activated => { root.action("remove"); } }""",
    """            MenuItem { title: "Undo (Ctrl+Z)"; activated => { root.action("undo"); } }
            MenuItem { title: "Redo (Ctrl+Y)"; activated => { root.action("redo"); } }
            MenuSeparator { }
            MenuItem { title: "Cut (Ctrl+X)"; activated => { root.action("cut"); } }
            MenuItem { title: "Copy (Ctrl+C)"; activated => { root.action("copy"); } }
            MenuItem { title: "Paste (Ctrl+V)"; activated => { root.action("paste"); } }
            MenuItem { title: "Move up (Alt+Up)"; activated => { root.action("move-up"); } }
            MenuItem { title: "Move down (Alt+Down)"; activated => { root.action("move-down"); } }
            MenuSeparator { }
            MenuItem { title: "Remove selected (Del)"; activated => { root.action("remove"); } }""")
rep("""            MenuItem { title: (root.muted ? "✓ " : "    ") + "Mute"; activated => { root.action("mute"); } }
        }""", """            MenuItem { title: (root.muted ? "✓ " : "    ") + "Mute"; activated => { root.action("mute"); } }
            MenuSeparator { }
            MenuItem { title: "Add to playback queue (Q)"; activated => { root.action("enqueue"); } }
            MenuItem { title: "Remove from playback queue"; activated => { root.action("dequeue"); } }
            MenuItem { title: "Clear playback queue (" + root.queue-len + ")"; activated => { root.action("clear-queue"); } }
            MenuSeparator { }
            MenuItem { title: (root.rg-mode == 0 ? "✓ " : "    ") + "ReplayGain: off"; activated => { root.action("rg-0"); } }
            MenuItem { title: (root.rg-mode == 1 ? "✓ " : "    ") + "ReplayGain: track"; activated => { root.action("rg-1"); } }
            MenuItem { title: (root.rg-mode == 2 ? "✓ " : "    ") + "ReplayGain: album"; activated => { root.action("rg-2"); } }
        }
        Menu {
            title: "View";
            MenuItem { title: (root.show-panel ? "✓ " : "    ") + "Album art panel"; activated => { root.action("panel"); } }
        }""")

rep("""                            MenuItem { title: "Play"; activated => { root.action("play-focused"); } }""",
    """                            MenuItem { title: "Play"; activated => { root.action("play-focused"); } }
                            MenuItem { title: "Add to playback queue"; activated => { root.action("enqueue"); } }
                            MenuItem { title: "Remove from playback queue"; activated => { root.action("dequeue"); } }
                            MenuSeparator { }
                            MenuItem { title: "Cut"; activated => { root.action("cut"); } }
                            MenuItem { title: "Copy"; activated => { root.action("copy"); } }
                            MenuItem { title: "Paste"; activated => { root.action("paste"); } }""")

rep("""                    Bar {
                        width: 110px;
                        value: root.muted ? 0 : root.volume / 100;""", """                    Bar {
                        width: 110px;
                        wheel-step: 0.05;
                        value: root.muted ? 0 : root.volume / 100;""")

# Side panel left of the playlist.
rep("""        // The playlist itself.
        Rectangle {
            vertical-stretch: 1;""", """        HorizontalLayout {
        vertical-stretch: 1;
        spacing: 4px;
        if root.show-panel: Rectangle {
            width: 220px;
            background: white;
            border-width: 1px;
            border-color: Theme.border;
            VerticalLayout {
                padding: 8px;
                spacing: 6px;
                alignment: start;
                Rectangle {
                    height: self.width;
                    background: #e9ecf0;
                    border-radius: 2px;
                    if root.has-cover: Image {
                        width: parent.width;
                        height: parent.height;
                        source: root.cover;
                        image-fit: contain;
                    }
                    if !root.has-cover: Path {
                        width: 48px;
                        height: 48px;
                        viewbox-width: 24;
                        viewbox-height: 24;
                        fill: #b9c1cc;
                        commands: "M 9 3 L 21 1 L 21 16 A 3 3 0 1 1 19 13.2 L 19 5 L 11 6.3 L 11 18 A 3 3 0 1 1 9 15.2 Z";
                    }
                }
                Text { text: root.panel-title; font-size: 14px; font-weight: 600; color: Theme.text; wrap: word-wrap; }
                Text { text: root.panel-artist; font-size: 12px; color: Theme.text; wrap: word-wrap; }
                Text { text: root.panel-info; font-size: 11px; color: Theme.dim; wrap: word-wrap; }
            }
        }
        // The playlist itself.
        Rectangle {
            horizontal-stretch: 1;""")
rep("""        // Status bar.""", """        }
        // Status bar.""")

# Properties dialog with a tag editor.
start = s.index("    // Properties dialog.")
s = s[:start] + """    // Properties dialog: editable tags and technical details.
    if root.show-props: Rectangle {
        background: #00000040;
        TouchArea { clicked => { root.action("close-props"); } }
        Rectangle {
            width: min(620px, root.width - 40px);
            height: min(560px, root.height - 40px);
            background: white;
            border-radius: 4px;
            border-width: 1px;
            border-color: Theme.border;
            drop-shadow-blur: 12px;
            drop-shadow-color: #00000050;
            TouchArea { }
            VerticalLayout {
                padding: 14px;
                spacing: 6px;
                Text { text: "Properties"; font-size: 14px; font-weight: 600; color: Theme.text; }
                TagField { label: "Artist"; value <=> root.tag-artist; }
                TagField { label: "Title"; value <=> root.tag-title; }
                TagField { label: "Album"; value <=> root.tag-album; }
                TagField { label: "Track no"; value <=> root.tag-track; }
                TagField { label: "Genre"; value <=> root.tag-genre; }
                TagField { label: "Date"; value <=> root.tag-year; }
                Rectangle { height: 4px; }
                Text { vertical-stretch: 1; text: root.props-text; font-size: 12px; color: Theme.text; wrap: word-wrap; }
                Text { text: root.tag-error; font-size: 12px; color: #c0392b; wrap: word-wrap; }
                HorizontalLayout {
                    alignment: end;
                    spacing: 8px;
                    Button { text: "Save tags"; primary: true; clicked => { root.save-tags(); } }
                    Button { text: "Close"; clicked => { root.action("close-props"); } }
                }
            }
        }
    }
}
"""
open(p, "w", encoding="utf8").write(s)
print("ok")
