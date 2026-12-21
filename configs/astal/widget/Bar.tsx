import { Gdk } from "astal/gtk4";
import { ClockPill } from "./ClockPill";
import { AudioMixerWindow } from "./AudioMixer";
import { WindowPill } from "./WindowPill";
import { TimerPill } from "./TimerPill";
import { AppsPill } from "./AppsPill";
import { NavArrowLeft, NavArrowRight } from "./NavArrow";

export default function Bar(gdkmonitor: Gdk.Monitor) {
    // Return all pills as independent layer-shell surfaces for this monitor
    return [
        NavArrowLeft(gdkmonitor),
        ClockPill(gdkmonitor),
        AudioMixerWindow(gdkmonitor),
        WindowPill(gdkmonitor),
        TimerPill(gdkmonitor),
        AppsPill(gdkmonitor),
        NavArrowRight(gdkmonitor),
    ];
}
