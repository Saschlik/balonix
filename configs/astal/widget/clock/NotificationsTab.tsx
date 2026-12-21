import { Gtk } from "astal/gtk4";
import { Variable, bind } from "astal";
import GLib from "gi://GLib";
import Pango from "gi://Pango";
import { notificationService, FormattedNotification } from "../../service/notifications";
import { MediaPlayerCard } from "../MediaPlayer";
import { getAppGlyph, isExistingImage, isImagePath, toLocalPath } from "../ClockFormatters";

export interface NotificationsTabProps {
    notifCount: Variable<number>;
    visibleNotifications: Variable<FormattedNotification[]>;
}

export function NotificationsTab({ notifCount, visibleNotifications }: NotificationsTabProps) {
    return <box name="notifications" orientation={Gtk.Orientation.VERTICAL} spacing={12} vexpand={true}>
        <MediaPlayerCard />

        <centerbox>
            <box spacing={6} valign={Gtk.Align.CENTER}>
                <label label="Meldungen" cssClasses={["notif-section-title"]} />
                <label
                    visible={bind(notifCount).as((c) => c > 0)}
                    label={bind(notifCount).as((c) => String(c))}
                    cssClasses={["badge-section-notif"]}
                    valign={Gtk.Align.CENTER}
                    xalign={0.5}
                    yalign={0.5}
                />
            </box>
            <box />
            <button
                visible={bind(notifCount).as((c) => c > 0)}
                cssClasses={["clear-all-btn"]}
                onClicked={() => notificationService.clearAll()}
            >
                <label label="Alle löschen" />
            </button>
        </centerbox>

        <stack
            vexpand={true}
            transitionType={Gtk.StackTransitionType.CROSSFADE}
            transitionDuration={220}
            visibleChildName={bind(notifCount).as((c) => c > 0 ? "list" : "empty")}
        >
            <box
                name="empty"
                orientation={Gtk.Orientation.VERTICAL}
                spacing={8}
                vexpand={true}
                valign={Gtk.Align.CENTER}
                halign={Gtk.Align.CENTER}
                cssClasses={["notif-empty-card"]}
            >
                <label label="󰂚" cssClasses={["notif-empty-icon"]} />
                <label label="Keine neuen Benachrichtigungen" cssClasses={["notif-empty-text"]} />
                <label label="Alles auf dem neuesten Stand" cssClasses={["notif-empty-sub"]} />
            </box>

            <Gtk.ScrolledWindow
                name="list"
                vexpand={true}
                overflow={Gtk.Overflow.HIDDEN}
                cssClasses={["notif-stream-scroll"]}
                hscrollbarPolicy={Gtk.PolicyType.NEVER}
                vscrollbarPolicy={Gtk.PolicyType.AUTOMATIC}
            >
                <box orientation={Gtk.Orientation.VERTICAL} spacing={8}>
                    {bind(visibleNotifications).as((list) => list.map((notif) => {
                        let cardRevealer: Gtk.Revealer | null = null;
                        let cardBox: Gtk.Box | null = null;
                        let dismissing = false;
                        let destroyed = false;
                        const isFresh = (Date.now() - notif.timestamp) < 1200;
                        const dismissCard = () => {
                            if (dismissing) return;
                            dismissing = true;
                            if (!destroyed) {
                                cardBox?.add_css_class("notif-card-removing");
                                cardRevealer?.set_reveal_child(false);
                            }
                            GLib.timeout_add(GLib.PRIORITY_DEFAULT, 230, () => {
                                notif.dismiss();
                                return GLib.SOURCE_REMOVE;
                            });
                        };
                        return (
                        <revealer
                            transitionType={Gtk.RevealerTransitionType.SLIDE_DOWN}
                            transitionDuration={240}
                            revealChild={!isFresh}
                            setup={(self) => {
                                cardRevealer = self;
                                self.connect("destroy", () => {
                                    destroyed = true;
                                    cardRevealer = null;
                                    cardBox = null;
                                });
                                if (isFresh) {
                                    GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
                                        if (!destroyed && self.get_root()) {
                                            self.set_reveal_child(true);
                                        }
                                        return GLib.SOURCE_REMOVE;
                                    });
                                }
                            }}
                        >
                        <box
                            cssClasses={["notif-card"]}
                            orientation={Gtk.Orientation.VERTICAL}
                            spacing={6}
                            setup={(self) => { cardBox = self; }}
                        >
                            <box spacing={8} valign={Gtk.Align.CENTER}>
                                {notif.appIcon && notif.appIcon !== notif.image ? (
                                    isImagePath(notif.appIcon) ? (
                                        <image file={toLocalPath(notif.appIcon)} pixelSize={16} valign={Gtk.Align.CENTER} />
                                    ) : (
                                        <image iconName={notif.appIcon} pixelSize={16} valign={Gtk.Align.CENTER} />
                                    )
                                ) : (
                                    <label label={getAppGlyph(notif.appName)} cssClasses={["notif-default-icon"]} valign={Gtk.Align.CENTER} />
                                )}
                                <label
                                    label={notif.appName}
                                    cssClasses={["notif-app-name"]}
                                    halign={Gtk.Align.START}
                                    hexpand={true}
                                    ellipsize={Pango.EllipsizeMode.END}
                                />
                                <label
                                    label={notif.timeStr}
                                    cssClasses={["notif-time"]}
                                    valign={Gtk.Align.CENTER}
                                />
                                <button
                                    cssClasses={["notif-close-btn"]}
                                    onClicked={dismissCard}
                                    tooltipText="Löschen"
                                >
                                    <label label="✕" />
                                </button>
                            </box>
                            {notif.summary ? (
                                <label
                                    label={notif.summary}
                                    cssClasses={["notif-summary"]}
                                    halign={Gtk.Align.START}
                                    wrap={true}
                                    xalign={0}
                                />
                            ) : null}
                            {notif.body ? (
                                <label
                                    label={notif.body}
                                    cssClasses={["notif-body"]}
                                    halign={Gtk.Align.START}
                                    wrap={true}
                                    xalign={0}
                                />
                            ) : null}
                            {isExistingImage(notif.image) ? (
                                <box
                                    cssClasses={["notif-card-preview"]}
                                    widthRequest={140}
                                    heightRequest={80}
                                    overflow={Gtk.Overflow.HIDDEN}
                                    halign={Gtk.Align.START}
                                    setup={(self) => {
                                        try {
                                            const scale = self.get_scale_factor() || 1;
                                            const tex = notificationService.getPreviewTexture(
                                                notif.image,
                                                140 * scale,
                                                80 * scale,
                                                true,
                                            );
                                            if (!tex) return;
                                            const pic = new Gtk.Picture();
                                            pic.set_can_shrink(true);
                                            pic.set_content_fit(Gtk.ContentFit.COVER);
                                            pic.set_size_request(140, 80);
                                            pic.set_halign(Gtk.Align.FILL);
                                            pic.set_valign(Gtk.Align.FILL);
                                            pic.set_paintable(tex);
                                            self.append(pic);
                                        } catch (e) {
                                            console.log("[notif-center-preview] picture failed", e);
                                        }
                                    }}
                                />
                            ) : null}
                            {notif.actions && notif.actions.length > 0 ? (
                                <box spacing={6} cssClasses={["notif-actions-row"]}>
                                    {notif.actions.map(action => (
                                        <button
                                            cssClasses={["notif-action-btn"]}
                                            onClicked={() => action.invoke()}
                                            hexpand={true}
                                        >
                                            <label label={action.label} />
                                        </button>
                                    ))}
                                </box>
                            ) : null}
                        </box>
                        </revealer>
                        );
                    }))}
                </box>
            </Gtk.ScrolledWindow>
        </stack>
    </box>;
}
