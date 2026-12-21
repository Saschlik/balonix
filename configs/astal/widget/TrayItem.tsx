import { Gtk } from "astal/gtk4";
import { bind } from "astal";
import Tray from "gi://AstalTray?version=0.1";
import { notifyTrayPopoverVisible, notifyTrayItemActivated } from "../service/barState";

export function TrayItemButton({ item }: { item: Tray.TrayItem }) {
    let popover: Gtk.PopoverMenu | null = null;
    let trackedVisible = false;

    function getPopover(parentWidget: Gtk.Widget): Gtk.PopoverMenu {
        if (!popover) {
            if (item.menu_model) {
                popover = Gtk.PopoverMenu.new_from_model(item.menu_model);
            } else {
                popover = new Gtk.PopoverMenu();
            }
            popover.set_parent(parentWidget);
            popover.set_has_arrow(false);
            popover.set_position(Gtk.PositionType.BOTTOM);
            popover.connect("notify::visible", () => {
                const vis = Boolean(popover?.get_visible());
                if (vis !== trackedVisible) {
                    trackedVisible = vis;
                    notifyTrayPopoverVisible(vis);
                }
            });

            if (item.action_group) {
                popover.insert_action_group("dbusmenu", item.action_group);
            }

            item.connect("notify::menu-model", () => {
                if (item.menu_model && popover) {
                    popover.set_menu_model(item.menu_model);
                }
            });
            item.connect("notify::action-group", () => {
                if (item.action_group && popover) {
                    popover.insert_action_group("dbusmenu", item.action_group);
                }
            });
        }
        return popover;
    }

    return <button
        cssClasses={["tray-item-btn"]}
        tooltipMarkup={bind(item, "tooltip_markup").as(t => t || item.title || "")}
        setup={(self) => {
            const click = new Gtk.GestureClick();
            click.set_button(0); // Listen to all mouse buttons
            click.connect("released", (_gesture, _n_press, x, y) => {
                notifyTrayItemActivated();
                const button = click.get_current_button();
                if (button === 1) {
                    if (item.is_menu && item.menu_model) {
                        const p = getPopover(self);
                        item.about_to_show();
                        p.popup();
                    } else {
                        item.activate(Math.round(x), Math.round(y));
                    }
                } else if (button === 2) {
                    item.secondary_activate(Math.round(x), Math.round(y));
                } else if (button === 3) {
                    if (item.menu_model) {
                        const p = getPopover(self);
                        item.about_to_show();
                        p.popup();
                    } else {
                        item.secondary_activate(Math.round(x), Math.round(y));
                    }
                }
            });
            self.add_controller(click);
        }}
    >
        <image
            gicon={bind(item, "gicon")}
            pixelSize={16}
            valign={Gtk.Align.CENTER}
            halign={Gtk.Align.CENTER}
        />
    </button>;
}
