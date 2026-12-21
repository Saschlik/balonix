import { Gtk } from "astal/gtk4";
import { Variable, bind } from "astal";
import Pango from "gi://Pango";
import { notificationService, FormattedNotification } from "../../service/notifications";
import { getAppGlyph, isExistingImage, isImagePath } from "../ClockFormatters";

export interface NotificationBannerProps {
    bannerNotif: Variable<FormattedNotification | null>;
    bannerSummaryLines: number;
    bannerBodyLines: number;
    bannerThumbSize: number;
    onBannerContentBoxReady: (box: Gtk.Widget) => void;
    onHoverEnter: () => void;
    onHoverLeave: () => void;
    onHideBanner: () => void;
}

export function createNotificationBannerView(props: NotificationBannerProps): Gtk.Widget {
    const {
        bannerNotif,
        bannerSummaryLines,
        bannerBodyLines,
        bannerThumbSize,
        onBannerContentBoxReady,
        onHoverEnter,
        onHoverLeave,
        onHideBanner,
    } = props;

    return (
        <box
            name="banner"
            hexpand={true}
            vexpand={true}
            overflow={Gtk.Overflow.HIDDEN}
            setup={(outer) => {
                const scroller = new Gtk.ScrolledWindow({
                    hscrollbar_policy: Gtk.PolicyType.NEVER,
                    vscrollbar_policy: Gtk.PolicyType.AUTOMATIC,
                    propagate_natural_width: false,
                    propagate_natural_height: false,
                    min_content_width: 0,
                    min_content_height: 0,
                    hexpand: true,
                    vexpand: true,
                    overflow: Gtk.Overflow.HIDDEN,
                });
                const inner = (
                    <box
                        cssClasses={["clock-banner-content"]}
                        spacing={10}
                        valign={Gtk.Align.CENTER}
                        hexpand={true}
                        setup={(self) => {
                            onBannerContentBoxReady(self);
                            const hover = new Gtk.EventControllerMotion();
                            hover.connect("enter", onHoverEnter);
                            hover.connect("leave", onHoverLeave);
                            self.add_controller(hover);
                        }}
                    >
                        {bind(bannerNotif).as((n) => {
                            if (!n) return <box />;

                            const hasAction = n.actions && n.actions.length > 0;
                            const invoke = () => {
                                if (hasAction) {
                                    n.actions[0].invoke();
                                    notificationService.removePopup(n.id);
                                } else {
                                    n.dismiss();
                                }
                                onHideBanner();
                            };
                            const dismiss = () => {
                                n.dismiss();
                                onHideBanner();
                            };
                            return <box orientation={Gtk.Orientation.VERTICAL} spacing={10} hexpand={true} valign={Gtk.Align.CENTER}>
                                <box spacing={12} valign={Gtk.Align.CENTER} hexpand={true}>
                                    <centerbox
                                        cssClasses={["clock-banner-icon"]}
                                        widthRequest={32}
                                        heightRequest={32}
                                        valign={Gtk.Align.CENTER}
                                        halign={Gtk.Align.CENTER}
                                        setup={(self) => {
                                            const distinctIcon = n.appIcon && n.appIcon !== n.image ? n.appIcon : "";
                                            if (isExistingImage(distinctIcon)) {
                                                try {
                                                    const scale = self.get_scale_factor() || 1;
                                                    const tex = notificationService.getPreviewTexture(
                                                        distinctIcon,
                                                        24 * scale,
                                                        24 * scale,
                                                        false,
                                                    );
                                                    if (tex) {
                                                        const pic = new Gtk.Picture();
                                                        pic.set_can_shrink(true);
                                                        pic.set_content_fit(Gtk.ContentFit.CONTAIN);
                                                        pic.set_size_request(24, 24);
                                                        pic.set_halign(Gtk.Align.CENTER);
                                                        pic.set_valign(Gtk.Align.CENTER);
                                                        pic.set_paintable(tex);
                                                        self.set_center_widget(pic);
                                                        return;
                                                    }
                                                } catch (e) {
                                                    console.log("[notif-icon] picture failed", e);
                                                }
                                            }
                                            if (distinctIcon && !isImagePath(distinctIcon)) {
                                                const img = new Gtk.Image({ icon_name: distinctIcon, pixel_size: 22 });
                                                img.set_halign(Gtk.Align.CENTER);
                                                img.set_valign(Gtk.Align.CENTER);
                                                self.set_center_widget(img);
                                                return;
                                            }
                                            const glyph = new Gtk.Label({ label: getAppGlyph(n.appName) });
                                            glyph.add_css_class("clock-banner-glyph");
                                            glyph.set_halign(Gtk.Align.CENTER);
                                            glyph.set_valign(Gtk.Align.CENTER);
                                            glyph.set_xalign(0.5);
                                            glyph.set_yalign(0.5);
                                            self.set_center_widget(glyph);
                                        }}
                                    />
                                    <box orientation={Gtk.Orientation.VERTICAL} spacing={2} hexpand={true} valign={Gtk.Align.CENTER}>
                                        <box spacing={6} valign={Gtk.Align.CENTER}>
                                            <label label={n.appName || "System"} cssClasses={["clock-banner-app"]} ellipsize={Pango.EllipsizeMode.END} />
                                            <label label="•" cssClasses={["clock-banner-dot"]} />
                                            <label label={n.timeStr || ""} cssClasses={["clock-banner-time"]} />
                                        </box>
                                    </box>
                                    <button
                                        cssClasses={["clock-banner-close"]}
                                        widthRequest={32}
                                        heightRequest={32}
                                        valign={Gtk.Align.CENTER}
                                        halign={Gtk.Align.CENTER}
                                        onClicked={dismiss}
                                    >
                                        <label label="✕" halign={Gtk.Align.CENTER} valign={Gtk.Align.CENTER} />
                                    </button>
                                </box>
                                <box spacing={12} hexpand={true} valign={Gtk.Align.START}>
                                    <button cssClasses={["clock-banner-main"]} hexpand={true} valign={Gtk.Align.START} onClicked={invoke}>
                                        <box orientation={Gtk.Orientation.VERTICAL} spacing={6} hexpand={true} valign={Gtk.Align.START}>
                                            {n.summary ? (
                                                <label
                                                    label={n.summary}
                                                    cssClasses={["clock-banner-summary"]}
                                                    halign={Gtk.Align.START}
                                                    xalign={0}
                                                    wrap={true}
                                                    lines={bannerSummaryLines}
                                                    ellipsize={Pango.EllipsizeMode.END}
                                                />
                                            ) : null}
                                            {n.body ? (
                                                <label
                                                    label={n.body}
                                                    cssClasses={["clock-banner-body"]}
                                                    halign={Gtk.Align.START}
                                                    xalign={0}
                                                    wrap={true}
                                                    lines={bannerBodyLines}
                                                    ellipsize={Pango.EllipsizeMode.END}
                                                />
                                            ) : null}
                                        </box>
                                    </button>
                                    {isExistingImage(n.image) ? (
                                        <box
                                            cssClasses={["clock-banner-preview"]}
                                            widthRequest={bannerThumbSize}
                                            heightRequest={bannerThumbSize}
                                            overflow={Gtk.Overflow.HIDDEN}
                                            valign={Gtk.Align.CENTER}
                                            halign={Gtk.Align.END}
                                            setup={(self) => {
                                                try {
                                                    const scale = self.get_scale_factor() || 1;
                                                    const tex = notificationService.getPreviewTexture(
                                                        n.image,
                                                        bannerThumbSize * scale,
                                                        bannerThumbSize * scale,
                                                        true,
                                                    );
                                                    if (!tex) return;
                                                    const pic = new Gtk.Picture();
                                                    pic.set_can_shrink(true);
                                                    pic.set_content_fit(Gtk.ContentFit.COVER);
                                                    pic.set_size_request(bannerThumbSize, bannerThumbSize);
                                                    pic.set_halign(Gtk.Align.FILL);
                                                    pic.set_valign(Gtk.Align.FILL);
                                                    pic.set_paintable(tex);
                                                    self.append(pic);
                                                } catch (e) {
                                                    console.log("[notif-preview] picture failed", e);
                                                }
                                            }}
                                        />
                                    ) : null}
                                </box>
                                {n.actions && n.actions.length > 0 ? (
                                    <box cssClasses={["clock-banner-actions-row"]} spacing={6} halign={Gtk.Align.END}>
                                        {n.actions.map((action) => (
                                            <button cssClasses={["clock-banner-action"]} valign={Gtk.Align.CENTER} onClicked={() => { action.invoke(); notificationService.removePopup(n.id); onHideBanner(); }}>
                                                <label label={action.label || "Öffnen"} />
                                            </button>
                                        ))}
                                    </box>
                                ) : null}
                            </box>;
                        })}
                    </box>
                );
                scroller.set_child(inner as unknown as Gtk.Widget);
                outer.append(scroller);
            }}
        />
    ) as unknown as Gtk.Widget;
}
