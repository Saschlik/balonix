# Umkehrbarkeit der Katalog-Aktionen – Vorschlag zur Prüfung

Nichts übernommen; reine Einstufung des Prototyps. Erzeugt von
`research/rerank-head/src/reversibility.py`.

Kategorien: **umkehrbar** (einfache Gegenaktion), **nicht_umkehrbar**
(Wirkung nach außen oder Zustand ohne exakte Gegenaktion), **destruktiv**
(Daten können verloren gehen).

| Aktion | Zone | Einstufung | Begründung |
|---|---|---|---|
| `delete_old_generations` | red | destruktiv | löscht Systemgenerationen |
| `ledger_rollback` | red | destruktiv | verwirft settings/-Änderungen |
| `nix_gc` | yellow | destruktiv | löscht Store-Pfade, laufende Generationen bleiben |
| `privacy_clear_clipboard` | green | destruktiv | Zwischenablage ist danach weg |
| `apps_nix_install` | yellow | nicht_umkehrbar | Paket bleibt installiert bis zur Deinstallation |
| `apps_nix_uninstall` | yellow | nicht_umkehrbar | Deinstallation ist nur durch Neuinstallation rückgängig |
| `calendar_sync_now` | green | nicht_umkehrbar | externer Zustand |
| `notes_sync_now` | green | nicht_umkehrbar | externer Zustand |
| `printer_print_file` | green | nicht_umkehrbar | Papier ist gedruckt |
| `printer_print_test` | green | nicht_umkehrbar | Papier ist gedruckt |
| `rollback_generation` | red | nicht_umkehrbar | wechselt die laufende Generation |
| `rollback_start` | red | nicht_umkehrbar | wechselt die laufende Generation |
| `ssh_generate_key` | yellow | nicht_umkehrbar | ein alter Schlüssel kann überschrieben werden |
| `system_update_os` | yellow | nicht_umkehrbar | Update, Rückweg nur über Generation |
| `ai_add_index_folder` | yellow | umkehrbar | Ordner ist wieder entfernbar |
| `ai_reindex_now` | yellow | umkehrbar | Scan/Anzeige ohne dauerhafte Änderung |
| `ai_remove_index_folder` | green | umkehrbar | Ordner ist wieder hinzufügbar |
| `ai_set_harness_config` | green | umkehrbar | Wert lässt sich erneut setzen |
| `ai_set_persona_field` | green | umkehrbar | Wert lässt sich erneut setzen |
| `ai_set_stt_field` | green | umkehrbar | Wert lässt sich erneut setzen |
| `ai_set_tts_field` | green | umkehrbar | Wert lässt sich erneut setzen |
| `ai_toggle_talent` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `ai_tts_test` | green | umkehrbar | öffnet/zeigt nur |
| `ai_undo_last` | yellow | umkehrbar | ist selbst die Gegenaktion |
| `apps_nix_rebuild` | yellow | umkehrbar | erzeugt eine Generation, zurückrollbar |
| `apps_nix_search` | yellow | umkehrbar | sucht nur |
| `apps_set_default_browser` | green | umkehrbar | Wert lässt sich erneut setzen |
| `apps_set_default_editor` | green | umkehrbar | Wert lässt sich erneut setzen |
| `apps_set_default_file_manager` | green | umkehrbar | Wert lässt sich erneut setzen |
| `audio_cycle_sink` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `audio_cycle_source` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `audio_set_default` | green | umkehrbar | Wert lässt sich erneut setzen |
| `audio_set_latency` | yellow | umkehrbar | Wert lässt sich erneut setzen |
| `audio_set_surround` | green | umkehrbar | Wert lässt sich erneut setzen |
| `audio_set_volume` | green | umkehrbar | Wert lässt sich erneut setzen |
| `audio_toggle_mute` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `bluetooth_connect` | green | umkehrbar | disconnect ist die Gegenaktion |
| `bluetooth_disconnect` | green | umkehrbar | connect ist die Gegenaktion |
| `bluetooth_pair` | green | umkehrbar | Scan/Anzeige ohne dauerhafte Änderung |
| `bluetooth_scan` | green | umkehrbar | Scan/Anzeige ohne dauerhafte Änderung |
| `calendar_add_source` | green | umkehrbar | Quelle ist wieder entfernbar |
| `calendar_remove_source` | green | umkehrbar | Quelle ist wieder hinzufügbar |
| `clickclick_set_active` | green | umkehrbar | Wert lässt sich erneut setzen |
| `clickclick_set_event_volume` | green | umkehrbar | Wert lässt sich erneut setzen |
| `clickclick_set_events` | green | umkehrbar | Wert lässt sich erneut setzen |
| `clickclick_set_humanize` | green | umkehrbar | Wert lässt sich erneut setzen |
| `clickclick_set_mice` | green | umkehrbar | Wert lässt sich erneut setzen |
| `clickclick_set_preset` | green | umkehrbar | Wert lässt sich erneut setzen |
| `clickclick_set_routing` | green | umkehrbar | Wert lässt sich erneut setzen |
| `clickclick_set_volume` | green | umkehrbar | Wert lässt sich erneut setzen |
| `display_auto_align` | green | umkehrbar | Scan/Anzeige ohne dauerhafte Änderung |
| `display_identify_monitors` | green | umkehrbar | öffnet/zeigt nur |
| `display_set_brightness` | green | umkehrbar | Wert lässt sich erneut setzen |
| `display_set_icc_profile` | green | umkehrbar | Wert lässt sich erneut setzen |
| `display_set_monitor_mode` | green | umkehrbar | Wert lässt sich erneut setzen |
| `display_set_monitor_scale` | green | umkehrbar | Wert lässt sich erneut setzen |
| `display_set_monitor_transform` | green | umkehrbar | Wert lässt sich erneut setzen |
| `display_set_nightlight_temp` | green | umkehrbar | Wert lässt sich erneut setzen |
| `display_toggle_nightlight` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `dnd_toggle_calendar_auto` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_set_accel_profile` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_set_accel_speed` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_set_repeat_delay` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_set_repeat_rate` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_set_tablet_button` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_set_tablet_output` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_set_tablet_scroll_step` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_set_tablet_speed` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_set_touchpad_profile` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_set_touchpad_speed` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_set_xkb_layout` | green | umkehrbar | Wert lässt sich erneut setzen |
| `input_toggle_focus_follows_mouse` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_handedness` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_hot_corners` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_natural_scroll` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_numlock` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_tablet` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_tablet_left_handed` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_tablet_mouse_mode` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_tablet_scroll_invert` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_touchpad_dwt` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_touchpad_natural_scroll` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_touchpad_tap` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `input_toggle_warp_mouse` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `internal:font_picker` | green | umkehrbar | Schrift ist wieder deinstallierbar |
| `internal:launch_niri_canvas` | green | umkehrbar | öffnet/zeigt nur |
| `internal:update_check` | green | umkehrbar | prüft nur |
| `locale_set_field` | green | umkehrbar | Wert lässt sich erneut setzen |
| `mcp_add_server` | yellow | umkehrbar | Server ist wieder entfernbar |
| `mcp_remove_server` | yellow | umkehrbar | Server ist wieder hinzufügbar |
| `mcp_toggle_server` | yellow | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `network_connect_wifi` | green | umkehrbar | trennen stellt den Zustand wieder her |
| `network_rescan_wifi` | green | umkehrbar | Scan/Anzeige ohne dauerhafte Änderung |
| `network_toggle_bluetooth` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `network_toggle_wifi` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `niri_anim_set_slowdown` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_anim_toggle` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `niri_blur_set_opacity` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_blur_set_param` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_blur_toggle` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `niri_focus_set_color` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_focus_set_gradient` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_focus_set_width` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_focus_sync_theme` | green | umkehrbar | Scan/Anzeige ohne dauerhafte Änderung |
| `niri_focus_toggle_gradient` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `niri_set_center_focus` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_set_col_width` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_set_corner_radius` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_set_gaps` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_set_overview_zoom` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_set_shadow` | green | umkehrbar | Wert lässt sich erneut setzen |
| `niri_toggle_focus_ring` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `niri_toggle_shadows` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `niri_toggle_skip_overlay` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `notify_test` | green | umkehrbar | öffnet/zeigt nur |
| `open_balonix_space` | green | umkehrbar | öffnet/zeigt nur |
| `open_config` | green | umkehrbar | öffnet/zeigt nur |
| `open_onboarding` | green | umkehrbar | öffnet/zeigt nur |
| `printer_open_cups` | green | umkehrbar | öffnet nur die Warteschlange |
| `printer_set_default` | green | umkehrbar | Wert lässt sich erneut setzen |
| `privacy_add_app` | green | umkehrbar | Eintrag ist wieder entfernbar |
| `privacy_toggle_app` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `rebuild_start` | red | umkehrbar | erzeugt eine Generation, zurückrollbar |
| `security_secret_scan` | green | umkehrbar | Scan/Anzeige ohne dauerhafte Änderung |
| `session_restore_toggle` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `shell_reload` | green | umkehrbar | Shell startet neu |
| `ssh_copy_key` | yellow | umkehrbar | kopiert nur |
| `test_session_restore` | green | umkehrbar | öffnet/zeigt nur |
| `theme_random` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `theme_set_cursor_size` | green | umkehrbar | Wert lässt sich erneut setzen |
| `theme_set_cursor_theme` | green | umkehrbar | Wert lässt sich erneut setzen |
| `theme_set_font` | green | umkehrbar | Wert lässt sich erneut setzen |
| `theme_set_font_size` | green | umkehrbar | Wert lässt sich erneut setzen |
| `theme_set_scheme` | green | umkehrbar | Wert lässt sich erneut setzen |
| `theme_toggle` | green | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |
| `theme_waypaper` | green | umkehrbar | anderes Hintergrundbild wählbar |
| `vpn_toggle` | red | umkehrbar | Toggle/Zyklus: Gegenaktion existiert |

Verteilung: {'umkehrbar': 123, 'nicht_umkehrbar': 10, 'destruktiv': 4} von 137 Aktionen.
