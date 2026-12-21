import Mpris from "gi://AstalMpris?version=0.1";
import { Variable } from "astal";
import GLib from "gi://GLib";

export class MprisService {
    private mpris: any = null;
    readonly players = Variable<any[]>([]);
    readonly activePlayer = Variable<any | null>(null);
    readonly hasPlayer = Variable<boolean>(false);
    readonly position = Variable<number>(0);
    readonly length = Variable<number>(0);
    readonly isPlaying = Variable<boolean>(false);
    readonly shuffleStatus = Variable<number>(0);
    readonly loopStatus = Variable<number>(0);
    readonly playerVolume = Variable<number>(1.0);

    private tickTimer: number | null = null;
    private statusHookId: number | null = null;
    private manualPlayerBus: string | null = null;

    constructor() {
        try {
            this.mpris = Mpris.get_default();
            if (!this.mpris) {
                console.warn("[MprisService] AstalMpris.get_default() returned null");
                return;
            }

            this.syncPlayers();

            this.mpris.connect("player-added", (_: any, player: any) => {
                this.syncPlayers();
                if (player && player.playback_status === Mpris.PlaybackStatus.PLAYING) {
                    this.setActivePlayer(player);
                }
            });

            this.mpris.connect("player-closed", () => {
                this.syncPlayers();
            });
        } catch (e) {
            console.error("[MprisService] Failed to initialize AstalMpris:", e);
        }
    }

    private syncPlayers() {
        if (!this.mpris) return;
        const list = this.mpris.get_players() || [];
        this.players.set(list);
        this.hasPlayer.set(list.length > 0);

        if (list.length === 0) {
            this.setActivePlayer(null);
            return;
        }

        // Keep manual selection if still valid
        if (this.manualPlayerBus) {
            const manual = list.find((p: any) => p.bus_name === this.manualPlayerBus);
            if (manual) {
                this.setActivePlayer(manual);
                return;
            }
            this.manualPlayerBus = null;
        }

        // Prioritize currently playing player
        const playing = list.find((p: any) => p.playback_status === Mpris.PlaybackStatus.PLAYING);
        if (playing) {
            this.setActivePlayer(playing);
            return;
        }

        // Fallback: keep current active player if in list, else first player
        const current = this.activePlayer.get();
        if (current && list.some((p: any) => p.bus_name === current.bus_name)) {
            this.setActivePlayer(current);
        } else {
            this.setActivePlayer(list[0]);
        }
    }

    selectPlayer(busName: string) {
        const list = this.players.get();
        const found = list.find(p => p.bus_name === busName);
        if (found) {
            this.manualPlayerBus = busName;
            this.setActivePlayer(found);
        }
    }

    private setActivePlayer(player: any | null) {
        const prev = this.activePlayer.get();
        if (prev === player) {
            this.updatePlayerState();
            return;
        }

        if (prev && this.statusHookId) {
            try {
                prev.disconnect(this.statusHookId);
            } catch (_) {}
            this.statusHookId = null;
        }

        this.activePlayer.set(player);

        if (player) {
            this.statusHookId = player.connect("notify::playback-status", () => {
                this.updatePlayerState();
            });
            player.connect("notify::position", () => {
                this.position.set(player.position || 0);
            });
            player.connect("notify::length", () => {
                this.length.set(player.length || 0);
            });
            player.connect("notify::shuffle-status", () => {
                this.shuffleStatus.set(player.shuffle_status ?? 0);
            });
            player.connect("notify::loop-status", () => {
                this.loopStatus.set(player.loop_status ?? 0);
            });
            player.connect("notify::volume", () => {
                this.playerVolume.set(typeof player.volume === "number" ? player.volume : 1.0);
            });
        }

        this.updatePlayerState();
    }

    private updatePlayerState() {
        const p = this.activePlayer.get();
        if (!p) {
            this.isPlaying.set(false);
            this.position.set(0);
            this.length.set(0);
            this.shuffleStatus.set(0);
            this.loopStatus.set(0);
            this.playerVolume.set(1.0);
            this.stopTicker();
            return;
        }

        const playing = p.playback_status === Mpris.PlaybackStatus.PLAYING;
        this.isPlaying.set(playing);
        this.position.set(p.position || 0);
        this.length.set(p.length || 0);
        this.shuffleStatus.set(p.shuffle_status ?? 0);
        this.loopStatus.set(p.loop_status ?? 0);
        this.playerVolume.set(typeof p.volume === "number" ? p.volume : 1.0);

        if (playing) {
            this.startTicker();
        } else {
            this.stopTicker();
        }
    }

    private startTicker() {
        if (this.tickTimer) return;
        this.tickTimer = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 1000, () => {
            const p = this.activePlayer.get();
            if (p && p.playback_status === Mpris.PlaybackStatus.PLAYING) {
                this.position.set(p.position || 0);
                return GLib.SOURCE_CONTINUE;
            }
            this.tickTimer = null;
            return GLib.SOURCE_REMOVE;
        });
    }

    private stopTicker() {
        if (this.tickTimer) {
            GLib.source_remove(this.tickTimer);
            this.tickTimer = null;
        }
    }

    playPause() {
        const p = this.activePlayer.get();
        p?.play_pause();
    }

    next() {
        const p = this.activePlayer.get();
        p?.next();
    }

    previous() {
        const p = this.activePlayer.get();
        p?.previous();
    }

    shuffle() {
        const p = this.activePlayer.get();
        if (p && typeof p.shuffle === "function") {
            p.shuffle();
        }
    }

    loop() {
        const p = this.activePlayer.get();
        if (p && typeof p.loop === "function") {
            p.loop();
        }
    }

    setPlayerVolume(vol: number) {
        const p = this.activePlayer.get();
        if (p) {
            const clamped = Math.max(0, Math.min(1.0, vol));
            if (typeof p.set_volume === "function") {
                p.set_volume(clamped);
            } else {
                p.volume = clamped;
            }
            this.playerVolume.set(clamped);
        }
    }

    setPosition(sec: number) {
        const p = this.activePlayer.get();
        if (p && p.can_seek) {
            p.set_position(sec);
            this.position.set(sec);
        }
    }
}

export const mprisService = new MprisService();
