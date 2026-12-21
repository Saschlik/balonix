import { bind } from "astal";
import { Astal, Gtk, Gdk } from "astal/gtk4";
import Cairo from "gi://cairo";
import { notificationService } from "../service/notifications";

const CORNER_RADIUS = 18;

type CornerId = "tl" | "tr" | "bl" | "br";

interface CornerSpec {
    id: CornerId;
    anchor: number;
}

const CORNERS: CornerSpec[] = [
    { id: "tl", anchor: Astal.WindowAnchor.TOP | Astal.WindowAnchor.LEFT },
    { id: "tr", anchor: Astal.WindowAnchor.TOP | Astal.WindowAnchor.RIGHT },
    { id: "bl", anchor: Astal.WindowAnchor.BOTTOM | Astal.WindowAnchor.LEFT },
    { id: "br", anchor: Astal.WindowAnchor.BOTTOM | Astal.WindowAnchor.RIGHT },
];

function drawCorner(cr: any, id: CornerId, w: number, h: number, r: number) {
    cr.setSourceRGBA(0, 0, 0, 1);
    cr.newPath();

    if (id === "tl") {
        cr.moveTo(0, 0);
        cr.lineTo(r, 0);
        cr.arcNegative(r, r, r, -Math.PI / 2, Math.PI);
    } else if (id === "tr") {
        cr.moveTo(w, 0);
        cr.lineTo(w, r);
        cr.arcNegative(w - r, r, r, 0, -Math.PI / 2);
    } else if (id === "br") {
        cr.moveTo(w, h);
        cr.lineTo(w - r, h);
        cr.arcNegative(w - r, h - r, r, Math.PI / 2, 0);
    } else {
        cr.moveTo(0, h);
        cr.lineTo(0, h - r);
        cr.arcNegative(r, h - r, r, Math.PI, Math.PI / 2);
    }

    cr.closePath();
    cr.fill();
}

function makeClickThrough(win: Astal.Window) {
    try {
        const surf = win.get_surface();
        if (surf && typeof surf.set_input_region === "function") {
            surf.set_input_region(new Cairo.Region());
        }
    } catch (_) {}
}

export function ScreenCorners(gdkmonitor: Gdk.Monitor) {
    const connector = gdkmonitor.connector || "unknown";

    return CORNERS.map((corner) => {
        return (
            <window
                name={`screen-corner-${connector}-${corner.id}`}
                namespace={`astal-screen-corners-${connector}-${corner.id}`}
                gdkmonitor={gdkmonitor}
                anchor={corner.anchor}
                exclusivity={Astal.Exclusivity.IGNORE}
                layer={Astal.Layer.OVERLAY}
                keymode={Astal.Keymode.NONE}
                visible={bind(notificationService.quiet)}
                cssClasses={["pill-window"]}
                setup={(self) => {
                    self.set_can_target(false);
                    self.connect("realize", () => makeClickThrough(self));
                    self.connect("map", () => makeClickThrough(self));
                }}
            >
                <box
                    widthRequest={CORNER_RADIUS}
                    heightRequest={CORNER_RADIUS}
                    can_target={false}
                    setup={(self) => {
                        const area = new Gtk.DrawingArea();
                        area.set_size_request(CORNER_RADIUS, CORNER_RADIUS);
                        area.set_can_target(false);
                        area.set_draw_func((_widget, cr, w, h) => {
                            drawCorner(cr, corner.id, w, h, Math.min(CORNER_RADIUS, w, h));
                        });
                        self.append(area);
                    }}
                />
            </window>
        );
    });
}
