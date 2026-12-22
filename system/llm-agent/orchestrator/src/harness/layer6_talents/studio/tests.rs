use super::{
    classify_nightlight, parse_brightness_command, pick_monitor_targets,
    pick_monitor_targets_with_context, BrightnessMode, NightlightRequest, OutputGeometry,
};

fn pick_monitor_target(q: &str, outputs: Vec<(String, i64)>) -> String {
    let mut geom: Vec<OutputGeometry> = outputs
        .into_iter()
        .map(|(name, x)| OutputGeometry {
            name,
            x,
            y: 0,
            width: 1920,
            height: 1080,
        })
        .collect();
    pick_monitor_targets(q, &mut geom)
        .into_iter()
        .next()
        .unwrap_or_else(|| "all".to_string())
}

mod brightness_tests {
    use super::*;

    fn desktop() -> Vec<(String, i64)> {
        vec![
            (port(1), 0),
            (format!("HDMI-A-{}", 1), 1920),
            (port(2), 3840),
        ]
    }

    fn port(n: u8) -> String {
        format!("DP-{}", n)
    }

    #[test]
    fn english_brightness_never_means_right_monitor() {
        assert_eq!(pick_monitor_target("brightness down 100", desktop()), "all");
        assert_eq!(pick_monitor_target("brightness set 20", desktop()), "all");
    }

    #[test]
    fn explicit_monitors_and_spatial_words_are_honoured() {
        assert_eq!(
            pick_monitor_target("brightness dp-2 down 100", desktop()),
            port(2)
        );
        assert_eq!(
            pick_monitor_target("mach den rechten monitor dunkler", desktop()),
            port(2)
        );
        assert_eq!(
            pick_monitor_target("mach den linken monitor dunkler", desktop()),
            port(1)
        );
    }

    #[test]
    fn orientation_groups_select_all_matching_monitors() {
        let mut mixed = vec![
            OutputGeometry {
                name: port(1),
                x: 0,
                y: 0,
                width: 1200,
                height: 1920,
            },
            OutputGeometry {
                name: "DVI-D-1".to_string(),
                x: 1200,
                y: 0,
                width: 1200,
                height: 1920,
            },
            OutputGeometry {
                name: "HDMI-A-1".to_string(),
                x: 2400,
                y: 0,
                width: 1920,
                height: 1080,
            },
            OutputGeometry {
                name: port(2),
                x: 4320,
                y: 0,
                width: 1920,
                height: 1200,
            },
        ];
        assert_eq!(
            pick_monitor_targets("brightness portrait set 20", &mut mixed),
            vec![port(1), "DVI-D-1".to_string()]
        );
        assert_eq!(
            pick_monitor_targets("brightness landscape set 80", &mut mixed),
            vec!["HDMI-A-1".to_string(), port(2)]
        );
    }

    #[test]
    fn vertical_stacking_selects_top_and_bottom_by_live_y_position() {
        let mut stacked = vec![
            OutputGeometry {
                name: "HDMI-A-1".to_string(),
                x: 0,
                y: 1080,
                width: 1920,
                height: 1080,
            },
            OutputGeometry {
                name: port(1),
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            OutputGeometry {
                name: port(2),
                x: 1920,
                y: 0,
                width: 1920,
                height: 1080,
            },
        ];
        assert_eq!(
            pick_monitor_targets("mach den oberen monitor dunkler", &mut stacked),
            vec![port(1)]
        );
        assert_eq!(
            pick_monitor_targets("mach den unteren monitor dunkler", &mut stacked),
            vec!["HDMI-A-1".to_string()]
        );
        assert_eq!(
            pick_monitor_targets("beide oberen monitore auf 10%", &mut stacked),
            vec![port(1), port(2)]
        );
    }

    #[test]
    fn vertical_words_never_guess_without_vertical_spread() {
        // Alle Monitore auf einer Höhe: „oben"/„unten" ist bedeutungslos -> Fallback statt Raten.
        assert_eq!(pick_monitor_target("oberer monitor", desktop()), "all");
        assert_eq!(pick_monitor_target("unterer monitor", desktop()), "all");
    }

    #[test]
    fn side_counts_and_plural_select_multiple_left_or_right_monitors() {
        let mut quad = vec![
            OutputGeometry {
                name: port(1),
                x: 0,
                y: 0,
                width: 1200,
                height: 1920,
            },
            OutputGeometry {
                name: "DVI-D-1".to_string(),
                x: 1200,
                y: 0,
                width: 1200,
                height: 1920,
            },
            OutputGeometry {
                name: "HDMI-A-1".to_string(),
                x: 2400,
                y: 0,
                width: 1920,
                height: 1080,
            },
            OutputGeometry {
                name: port(2),
                x: 4320,
                y: 0,
                width: 1920,
                height: 1200,
            },
        ];

        assert_eq!(
            pick_monitor_targets("mach beide linke monitore auf 10% helligkeit", &mut quad),
            vec![port(1), "DVI-D-1".to_string()]
        );
        assert_eq!(
            pick_monitor_targets("mach die 2 rechten monitore dunkler", &mut quad),
            vec!["HDMI-A-1".to_string(), port(2)]
        );
        assert_eq!(
            pick_monitor_targets("linke monitore auf 25%", &mut quad),
            vec![port(1), "DVI-D-1".to_string()]
        );
        assert_eq!(
            pick_monitor_targets("mach den linken monitor dunkler", &mut quad),
            vec![port(1)]
        );
        assert_eq!(
            parse_brightness_command(
                "mach die 2 linken monitore auf 10% helligkeit",
                &[port(1), "DVI-D-1".to_string()],
            ),
            Some(BrightnessMode::Set(10))
        );
    }

    #[test]
    fn complement_and_structured_side_tokens_select_remaining_monitors() {
        let mut quad = vec![
            OutputGeometry {
                name: port(1),
                x: 0,
                y: 0,
                width: 1200,
                height: 1920,
            },
            OutputGeometry {
                name: "DVI-D-1".to_string(),
                x: 1200,
                y: 0,
                width: 1200,
                height: 1920,
            },
            OutputGeometry {
                name: "HDMI-A-1".to_string(),
                x: 2400,
                y: 0,
                width: 1920,
                height: 1080,
            },
            OutputGeometry {
                name: port(2),
                x: 4320,
                y: 0,
                width: 1920,
                height: 1200,
            },
        ];

        let left_pair = pick_monitor_targets_with_context(
            "mache beide linken monitore auf 10%",
            &mut quad,
            &[],
        );
        assert_eq!(left_pair, vec![port(1), "DVI-D-1".to_string()]);

        let right_complement = pick_monitor_targets_with_context(
            "beide anderen auf 100% helligkeit",
            &mut quad,
            &left_pair,
        );
        assert_eq!(right_complement, vec!["HDMI-A-1".to_string(), port(2)]);

        assert_eq!(
            pick_monitor_targets("brightness left:2 set 10", &mut quad),
            vec![port(1), "DVI-D-1".to_string()]
        );
        assert_eq!(
            pick_monitor_targets("brightness right:2 set 100", &mut quad),
            vec!["HDMI-A-1".to_string(), port(2)]
        );
        assert_eq!(
            parse_brightness_command("brightness left:2 set 10", &left_pair),
            Some(BrightnessMode::Set(10))
        );
    }

    #[test]
    fn relative_down_is_never_an_absolute_target() {
        let all = vec!["all".to_string()];
        assert_eq!(
            parse_brightness_command("brightness down 100", &all),
            Some(BrightnessMode::Step(-100))
        );
        assert_eq!(
            parse_brightness_command("studio_media brightness down 100", &all),
            Some(BrightnessMode::Step(-100))
        );
    }

    #[test]
    fn relative_up_and_down_keep_their_direction() {
        let all = vec!["all".to_string()];
        assert_eq!(
            parse_brightness_command("brightness up 15", &all),
            Some(BrightnessMode::Step(15))
        );
        assert_eq!(
            parse_brightness_command("mach die monitore 20% dunkler", &all),
            Some(BrightnessMode::Step(-20))
        );
        assert_eq!(
            parse_brightness_command("mach den monitor heller", &all),
            Some(BrightnessMode::Step(15))
        );
    }

    #[test]
    fn absolute_set_values_stay_absolute() {
        let all = vec!["all".to_string()];
        assert_eq!(
            parse_brightness_command("brightness set 20", &all),
            Some(BrightnessMode::Set(20))
        );
        assert_eq!(
            parse_brightness_command("brightness 0", &all),
            Some(BrightnessMode::Set(0))
        );
        assert_eq!(
            parse_brightness_command("stelle die helligkeit auf 20 prozent", &all),
            Some(BrightnessMode::Set(20))
        );
    }

    #[test]
    fn connector_numbers_are_not_mistaken_for_percentages() {
        let p2 = vec![port(2)];
        assert_eq!(
            parse_brightness_command("brightness dp-2 down 100", &p2),
            Some(BrightnessMode::Step(-100))
        );
        assert_eq!(
            parse_brightness_command("monitor dp-2 auf 40", &p2),
            Some(BrightnessMode::Set(40))
        );
    }

    #[test]
    fn phrasing_without_numbers_or_direction_is_left_to_the_llm() {
        let all = vec!["all".to_string()];
        assert_eq!(
            parse_brightness_command("mache die monitore alle maximal dunkel wie nur geht", &all),
            None
        );
        assert_eq!(parse_brightness_command("monitore", &all), None);
    }
}

mod nightlight_tests {
    use super::*;

    #[test]
    fn hardware_and_weather_temperature_never_trigger_nightlight() {
        for q in [
            "wie warm ist die cpu",
            "wie warm wird der prozessor",
            "akku temperatur",
            "wie heiss ist die gpu",
            "wetter in berlin",
            "wieviel grad hat es draußen",
            "lüfter dreht auf",
            "fan speed",
        ] {
            assert_eq!(
                classify_nightlight(q),
                None,
                "'{}' darf kein Nachtlicht auslösen",
                q
            );
        }
    }

    #[test]
    fn explicit_nightlight_is_understood() {
        assert_eq!(
            classify_nightlight("mach das nachtlicht an"),
            Some(NightlightRequest::On(4200))
        );
        assert_eq!(
            classify_nightlight("mach das nachtlicht aus"),
            Some(NightlightRequest::Off)
        );
        assert_eq!(
            classify_nightlight("nachtmodus einschalten"),
            Some(NightlightRequest::On(4200))
        );
        assert_eq!(
            classify_nightlight("blaulicht auf 3000"),
            Some(NightlightRequest::On(3000))
        );
        assert_eq!(
            classify_nightlight("nachtlicht 2700"),
            Some(NightlightRequest::On(2700))
        );
    }

    #[test]
    fn display_warmth_is_understood_with_display_context() {
        assert_eq!(
            classify_nightlight("mach den bildschirm wärmer"),
            Some(NightlightRequest::On(3800))
        );
        assert_eq!(
            classify_nightlight("nachtlicht sehr warm bitte"),
            Some(NightlightRequest::On(3200))
        );
        assert_eq!(
            classify_nightlight("tageslicht bitte"),
            Some(NightlightRequest::Off)
        );
    }

    #[test]
    fn warmth_without_display_context_and_hardware_stays_silent() {
        assert_eq!(classify_nightlight("cpu wird wärmer"), None);
        assert_eq!(
            classify_nightlight("mach wärmer"),
            Some(NightlightRequest::On(3800))
        );
    }

    #[test]
    fn explicit_farbtemperatur_is_not_blocked_by_its_own_substring() {
        assert_eq!(
            classify_nightlight("setze die farbtemperatur auf 3200"),
            Some(NightlightRequest::On(3200))
        );
    }

    #[test]
    fn temperature_outside_the_wlsunset_range_is_ignored() {
        assert_eq!(
            classify_nightlight("nachtlicht 9000"),
            Some(NightlightRequest::On(4200))
        );
    }
}

#[test]
fn left_two_monitors_brightness_hits_studio_reflex_and_respects_negation() {
    let pos = "Mach die beiden linken monitore auf 10% helligkeit";
    let neg = "Mach die beiden linken monitore nicht auf 10% helligkeit";

    assert!(super::is_studio_reflex(&pos.to_lowercase(), false));
    assert!(!crate::harness::layer4_intent::contains_negation_polarity(
        pos
    ));
    assert!(crate::harness::layer4_intent::contains_negation_polarity(
        neg
    ));
    assert_eq!(
        parse_brightness_command(pos, &["DVI-D-1".to_string(), "HDMI-A-1".to_string()]),
        Some(BrightnessMode::Set(10))
    );
}

#[test]
fn spaced_night_and_nightlight_modes_hit_studio_and_deactivate_cleanly() {
    assert!(super::is_studio_reflex("mach nacht modus aus", false));
    assert!(super::is_studio_reflex("mach nacht licht an", false));
    assert!(super::is_studio_reflex("night mode off", false));
    assert_eq!(
        classify_nightlight("mach nacht modus aus"),
        Some(NightlightRequest::Off)
    );
    assert_eq!(
        classify_nightlight("night mode off"),
        Some(NightlightRequest::Off)
    );
    assert_eq!(
        classify_nightlight("mach nacht licht an"),
        Some(NightlightRequest::On(4200))
    );
}

#[test]
fn explicit_mute_dnd_and_clickclick_classifiers_respect_polarity() {
    use super::{
        classify_audio_mute, classify_clickclick_action, classify_dnd_action, AudioMuteAction,
    };

    assert_eq!(classify_audio_mute("ton aus"), Some(AudioMuteAction::Mute));
    assert_eq!(
        classify_audio_mute("sound aus"),
        Some(AudioMuteAction::Mute)
    );
    assert_eq!(classify_audio_mute("mute"), Some(AudioMuteAction::Mute));
    assert_eq!(classify_audio_mute("ton an"), Some(AudioMuteAction::Unmute));
    assert_eq!(classify_audio_mute("unmute"), Some(AudioMuteAction::Unmute));
    assert_eq!(
        classify_audio_mute("stumm aus"),
        Some(AudioMuteAction::Unmute)
    );
    assert_eq!(
        classify_audio_mute("stumm umschalten"),
        Some(AudioMuteAction::Toggle)
    );
    assert_eq!(classify_audio_mute("sound einstellungen öffnen"), None);
    assert_eq!(classify_audio_mute("mikro aus"), None);
    assert_eq!(classify_audio_mute("ton auf 50%"), None);

    assert!(super::is_studio_reflex("unmute", false));
    assert!(super::is_studio_reflex("sound aus", false));
    assert!(!super::is_studio_reflex("mikro aus", false));

    assert_eq!(classify_dnd_action("mach nicht stören aus"), Some("off"));
    assert_eq!(classify_dnd_action("mach nicht stören an"), Some("on"));
    assert_eq!(classify_dnd_action("do not disturb aus"), Some("off"));
    assert_eq!(classify_dnd_action("ruhemodus an"), Some("on"));
    assert_eq!(classify_dnd_action("dnd umschalten"), Some("toggle"));
    assert!(super::is_studio_reflex("do not disturb aus", false));

    assert_eq!(classify_clickclick_action("clickclick aus"), Some("stop"));
    assert_eq!(
        classify_clickclick_action("klick geräusche an"),
        Some("start")
    );
    assert_eq!(
        classify_clickclick_action("tastatur sound umschalten"),
        Some("toggle")
    );
    assert!(super::is_studio_reflex("click click aus", false));
}

#[test]
fn nightlight_off_is_word_bounded() {
    assert!(matches!(
        classify_nightlight("nachtlicht aus"),
        Some(NightlightRequest::Off)
    ));
    assert!(matches!(
        classify_nightlight("nachtlicht ausschalten"),
        Some(NightlightRequest::Off)
    ));
    // Substring-Fallen: "maus"/"office" enthalten "aus"/"off", sind aber kein Off.
    assert!(!matches!(
        classify_nightlight("nachtlicht wärmer für die maus"),
        Some(NightlightRequest::Off)
    ));
    assert!(!matches!(
        classify_nightlight("office nachtlicht wärmer"),
        Some(NightlightRequest::Off)
    ));
}

#[test]
fn monitor_number_never_overrides_brightness_percentage() {
    assert_eq!(
        parse_brightness_command("helligkeit 70 für monitor 2", &[]),
        Some(BrightnessMode::Set(70))
    );
    assert_eq!(
        parse_brightness_command("helligkeit 60 um 20 uhr", &[]),
        Some(BrightnessMode::Set(60))
    );
    assert_eq!(
        parse_brightness_command("monitor 2 helligkeit 45", &[]),
        Some(BrightnessMode::Set(45))
    );
}

/// Property-based generalization of the parsing fixes (323f9b0a, 76433ae9):
/// the explicit percentage always wins over monitor counts and time numbers,
/// and arbitrary text can never produce an impossible percentage or a panic.
#[cfg(test)]
mod brightness_properties {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn prop_explicit_percent_wins_over_monitor_count(monitors in 1u32..=9, pct in 0u32..=100) {
            let q = format!("{} monitore auf {}%", monitors, pct);
            prop_assert_eq!(parse_brightness_command(&q, &[]), Some(BrightnessMode::Set(pct)));
        }

        #[test]
        fn prop_cue_number_is_not_confused_with_monitor_id(pct in 0u32..=100, monitor in 1u32..=9) {
            let q = format!("helligkeit {} für monitor {}", pct, monitor);
            prop_assert_eq!(parse_brightness_command(&q, &[]), Some(BrightnessMode::Set(pct)));
        }

        #[test]
        fn prop_parse_is_total_and_bounded(q in ".{0,200}") {
            if let Some(BrightnessMode::Set(n)) = parse_brightness_command(&q, &[]) {
                prop_assert!(n <= 100);
            }
        }
    }

    #[test]
    fn appearance_intent_distinguishes_like_change_and_mention() {
        use crate::harness::layer6_talents::studio::{
            classify_appearance_intent, AppearanceIntent,
        };

        for q in [
            "ich mag den hintergrund",
            "der hintergrund ist schön",
            "hintergrund behalten",
            "ich mag das theme",
            "hintergrund nicht ändern",
        ] {
            assert_eq!(classify_appearance_intent(q), AppearanceIntent::Keep, "{q}");
        }
        for q in [
            "hintergrund ändern",
            "wechsel das wallpaper",
            "ich hasse den hintergrund",
            "ich mag den dunkelmodus nicht",
            "neues theme bitte",
        ] {
            assert_eq!(
                classify_appearance_intent(q),
                AppearanceIntent::Change,
                "{q}"
            );
        }
        for q in ["was ist der hintergrund?", "hintergrund"] {
            assert_eq!(classify_appearance_intent(q), AppearanceIntent::None, "{q}");
        }
        // Dieselbe Logik, andere Sprache - nur über Daten, nicht über Code.
        assert_eq!(
            classify_appearance_intent("мне нравится фон"),
            AppearanceIntent::Keep
        );
        assert_eq!(
            classify_appearance_intent("измени фон"),
            AppearanceIntent::Change
        );
        assert_eq!(
            classify_appearance_intent("j'aime le fond"),
            AppearanceIntent::Keep
        );

        // Nicht hinterlegte Sprache: keine Aktion, kein Absturz, kein Fehlgriff.
        assert_eq!(
            classify_appearance_intent("背景を変えてください"),
            AppearanceIntent::None
        );
        assert_eq!(
            classify_appearance_intent("duvar kağıdını değiştir"),
            AppearanceIntent::None
        );
    }
}

#[test]
fn brightness_socket_eof_is_an_error_not_ok() {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;

    // INV-S09: sofortiges EOF (0 Bytes) darf niemals als Erfolg gewertet werden.
    let (mut client, server) = UnixStream::pair().unwrap();
    drop(server);
    assert!(!super::write_and_ack(&mut client, "SET all 50\n"));

    let (mut client, mut server) = UnixStream::pair().unwrap();
    let t = std::thread::spawn(move || {
        let mut buf = [0u8; 32];
        let _ = server.read(&mut buf);
        let _ = server.write_all(b"OK\n");
    });
    assert!(super::write_and_ack(&mut client, "SET all 50\n"));
    t.join().unwrap();

    let (mut client, mut server) = UnixStream::pair().unwrap();
    let t = std::thread::spawn(move || {
        let mut buf = [0u8; 32];
        let _ = server.read(&mut buf);
        let _ = server.write_all(b"ERR\n");
    });
    assert!(!super::write_and_ack(&mut client, "SET all 50\n"));
    t.join().unwrap();
}

#[test]
fn brightness_handles_decimal_comma_zero_and_rejects_negative_or_overflow() {
    assert_eq!(
        parse_brightness_command("helligkeit auf 12,5%", &[]),
        Some(BrightnessMode::Set(13))
    );
    assert_eq!(
        parse_brightness_command("helligkeit auf 12.5 prozent", &[]),
        Some(BrightnessMode::Set(13))
    );
    assert_eq!(
        parse_brightness_command("helligkeit auf 0%", &[]),
        Some(BrightnessMode::Set(0))
    );
    assert_eq!(parse_brightness_command("brightness set -10%", &[]), None);
    assert_eq!(parse_brightness_command("monitor 2 auf 150%", &[]), None);
    assert!(!super::has_studio_media_match("hintergrundbild dunkler"));
}
