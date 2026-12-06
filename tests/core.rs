use chrono::{TimeZone, Utc};
use quota_pulse::{
    config::{Config, secure_home},
    model::{QuotaStatus, UsageLimit, countdown, quota_status},
    provider::{
        Error,
        codex::{map_usage, merge_non_null, valid_login_url},
        rpc::classify_error,
    },
    tray::{render_icon, safe_label},
};
use serde_json::json;
use std::{fs, os::unix::fs::PermissionsExt};

#[test]
fn normalizes_codex_bucket_and_authoritative_reset_count() {
    let value = serde_json::from_str(include_str!("fixtures/rate_limits.json")).unwrap();
    let usage = map_usage(value, "openai-default").unwrap();
    assert_eq!(usage.bottleneck(), Some(83.0));
    assert_eq!(usage.limits[0].label, "5 jam");
    assert_eq!(usage.limits[1].label, "Mingguan");
    assert_eq!(usage.resets_available, Some(3));
    assert_eq!(usage.credits.unwrap().balance.as_deref(), Some("12.5"));
}

#[test]
fn legacy_optional_and_different_windows_are_preserved() {
    let usage = map_usage(
        json!({"rateLimits": {"primary": {"usedPercent": 25, "windowDurationMins": 15}}}),
        "a",
    )
    .unwrap();
    assert_eq!(usage.limits[0].label, "15 menit");
    assert!(usage.limits[0].resets_at.is_none());
    assert!(usage.credits.is_none());
    assert!(usage.resets_available.is_none());
    let usage = map_usage(
        json!({"rateLimits": {"primary": null, "secondary": null}}),
        "a",
    )
    .unwrap();
    assert_eq!(usage.bottleneck(), None);
    assert!(matches!(
        map_usage(
            json!({"rateLimits": {}, "rateLimitsByLimitId": {"other": {}}}),
            "a"
        ),
        Err(Error::NoQuota)
    ));
    assert!(matches!(
        map_usage(
            json!({"rateLimits": {"primary": {"usedPercent": "bad"}}}),
            "a"
        ),
        Err(Error::Protocol)
    ));
}

#[test]
fn partial_notifications_do_not_clear_windows_or_credits() {
    let mut bucket = json!({"primary": {"usedPercent": 17, "windowDurationMins": 300, "resetsAt": 123}, "secondary": {"usedPercent": 9}, "credits": {"balance": "12.5"}});
    merge_non_null(
        &mut bucket,
        &json!({"primary": {"usedPercent": 31, "windowDurationMins": null}, "secondary": null, "credits": null}),
    );
    assert_eq!(bucket["primary"]["usedPercent"], 31);
    assert_eq!(bucket["primary"]["windowDurationMins"], 300);
    assert_eq!(bucket["secondary"]["usedPercent"], 9);
    assert_eq!(bucket["credits"]["balance"], "12.5");
}

#[test]
fn quota_clamps_and_threshold_boundaries_are_correct() {
    let mut limit = UsageLimit {
        id: "a".into(),
        label: "a".into(),
        used_percent: 117.0,
        window_minutes: None,
        resets_at: None,
    };
    assert_eq!(limit.remaining(), 0.0);
    limit.used_percent = -5.0;
    assert_eq!(limit.remaining(), 100.0);
    assert_eq!(quota_status(51.0, 50.0, 20.0), QuotaStatus::Normal);
    assert_eq!(quota_status(50.0, 50.0, 20.0), QuotaStatus::Warning);
    assert_eq!(quota_status(20.0, 50.0, 20.0), QuotaStatus::Warning);
    assert_eq!(quota_status(19.0, 50.0, 20.0), QuotaStatus::Critical);
    assert_eq!(quota_status(0.0, 50.0, 20.0), QuotaStatus::Exhausted);
}

#[test]
fn countdown_never_infers_replenishment() {
    let now = Utc.timestamp_opt(1000, 0).unwrap();
    assert_eq!(countdown(Some(now), now), "Menunggu pembaruan reset");
    assert_eq!(
        countdown(Some(now + chrono::Duration::seconds(14640)), now),
        "Reset dalam 4j 4m"
    );
    assert_eq!(countdown(None, now), "Waktu reset belum tersedia");
}

#[test]
fn configuration_rejects_unsupported_or_multiple_active_accounts() {
    assert_eq!(Config::parse("").unwrap().refresh_interval_seconds, 90);
    assert!(Config::parse("refresh_interval_seconds = 0").is_err());
    assert!(Config::parse("warning_threshold = nan").is_err());
    assert!(Config::parse("critical_threshold = 51").is_err());
    assert!(Config::parse("[[accounts]]\nid='a'\nprovider='claude'").is_err());
    assert!(
        Config::parse(
            "[[accounts]]\nid='a'\nprovider='openai'\n[[accounts]]\nid='b'\nprovider='openai'"
        )
        .is_err()
    );
    assert!(Config::parse("[[accounts]]\nid='a'\nprovider='openai'\n[[accounts]]\nid='b'\nprovider='openai'\nenabled=false").is_ok());
}

#[test]
fn credentials_are_private_and_symlinks_are_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path().join("private");
    secure_home(&home).unwrap();
    fs::write(home.join("auth.json"), "synthetic").unwrap();
    secure_home(&home).unwrap();
    assert_eq!(
        fs::metadata(&home).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(home.join("auth.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    fs::remove_file(home.join("auth.json")).unwrap();
    std::os::unix::fs::symlink(temp.path().join("cli-auth.json"), home.join("auth.json")).unwrap();
    assert!(secure_home(&home).is_err());
}

#[test]
fn errors_and_browser_validation_do_not_expose_server_secrets() {
    let error = classify_error(
        &json!({"code": 401, "message": "sk-synthetic-secret token expired", "data": {"token": "secret"}}),
    );
    assert_eq!(error, Error::AuthRequired);
    assert!(!error.to_string().contains("secret"));
    for bad in [
        "file:///tmp/a",
        "http://auth.openai.com",
        "https://auth.openai.com.evil.test",
        "https://evil.test@auth.openai.com",
        "https://auth.openai.com:444/",
    ] {
        assert!(!valid_login_url(bad), "{bad}");
    }
    assert!(valid_login_url(
        "https://auth.openai.com/authorize?state=synthetic"
    ));
}

#[test]
fn icons_have_valid_argb_and_menu_labels_escape_mnemonics() {
    for text in ["0%", "5%", "30%", "70%", "83%", "100%", "?", "..."] {
        for size in [16, 22, 24, 32, 48, 64] {
            let icon = render_icon(text, [255, 90, 215, 150], size);
            assert_eq!(icon.data.len(), (size * size * 4) as usize);
            assert_eq!((icon.width, icon.height), (size, size));
            assert_eq!(&icon.data[..4], &[0, 0, 0, 0]);
            assert!(icon.data.chunks_exact(4).any(|p| p == [255, 255, 255, 255]));
            // Font rasterization varies by system; check dark text inside the disk.
            assert!((size / 3..size * 2 / 3).any(|y| {
                (size / 4..size * 3 / 4).any(|x| {
                    let i = ((y * size + x) * 4) as usize;
                    let p = &icon.data[i..i + 4];
                    p[0] == 255 && p[1] < 150 && p[2] < 150 && p[3] < 150
                })
            }));
        }
    }
    assert_eq!(safe_label("a_b\n"), "a__b");
}

#[test]
fn panel_snapshot_shares_controls_and_never_serializes_login_secrets() {
    use quota_pulse::{
        app::Action,
        model::{AccountState, AuthState, LoginChallenge},
        ui::UiSnapshot,
    };
    let mut state = AccountState {
        connected: true,
        auth: AuthState::SigningIn,
        login: Some(LoginChallenge {
            id: "secret-login-id".into(),
            url: "https://auth.openai.com/?secret=token".into(),
        }),
        ..Default::default()
    };
    let config = Config::default();
    let snapshot = UiSnapshot::new(&state, &config);
    assert!(snapshot.controls.iter().all(|c| !matches!(
        c.action,
        Action::Login | Action::Logout | Action::CancelLogin | Action::ReopenLogin
    )));
    assert!(!snapshot.json().contains("secret"));
    assert!(snapshot.limits.is_empty() && snapshot.quota_message.is_some());
    state.auth = AuthState::SignedIn;
    state.usage = Some(
        map_usage(
            serde_json::from_str(include_str!("fixtures/rate_limits.json")).unwrap(),
            "a",
        )
        .unwrap(),
    );
    for (remaining, tone) in [
        (0.0, "critical"),
        (19.0, "critical"),
        (20.0, "warning"),
        (31.0, "warning"),
        (50.0, "warning"),
        (83.0, "normal"),
        (100.0, "normal"),
    ] {
        state.usage.as_mut().unwrap().limits[0].used_percent = 100.0 - remaining;
        let snapshot = UiSnapshot::new(&state, &config);
        assert_eq!(snapshot.limits[0].remaining, remaining);
        assert_eq!(snapshot.limits[0].tone, tone);
    }
    state.auth_busy = true;
    assert!(
        !UiSnapshot::new(&state, &config)
            .controls
            .iter()
            .any(|c| c.action == Action::Logout && c.enabled)
    );
}

#[test]
fn weekly_reset_shows_local_date_and_time_in_both_languages() {
    use quota_pulse::i18n::{self, Language};
    let now = Utc.with_ymd_and_hms(2026, 10, 7, 10, 0, 0).unwrap();
    for language in [Language::En, Language::Id] {
        for seconds in [7 * 86400, 86400, 86399] {
            let reset = now + chrono::Duration::seconds(seconds);
            let date = reset
                .with_timezone(&chrono::Local)
                .format(if language == Language::Id {
                    "%d/%m/%Y %H.%M"
                } else {
                    "%d/%m/%Y %H:%M"
                });
            assert_eq!(
                i18n::reset_time(language, Some(reset), Some(10080), now),
                format!("{} ({date})", i18n::countdown(language, Some(reset), now))
            );
        }
        for reset in [None, Some(now), Some(now - chrono::Duration::seconds(1))] {
            assert_eq!(
                i18n::reset_time(language, reset, Some(10080), now),
                i18n::countdown(language, reset, now)
            );
        }
    }
}

#[test]
fn tray_colors_and_reset_dates_follow_boundaries_without_inventing_quota() {
    use quota_pulse::{
        model::{reset_expiration, reset_time},
        tray::tray_color,
    };
    let now = Utc.with_ymd_and_hms(2026, 10, 4, 10, 0, 0).unwrap();
    assert_eq!(tray_color(70.01), [255, 90, 215, 150]);
    for value in [30.0, 70.0] {
        assert_eq!(tray_color(value), [255, 245, 205, 65]);
    }
    for value in [5.0, 29.99] {
        assert_eq!(tray_color(value), [255, 250, 145, 45]);
    }
    assert_eq!(tray_color(4.99), [255, 250, 90, 100]);
    let day = now + chrono::Duration::days(1);
    assert!(!reset_time(Some(day), Some(60), now).contains("(jam"));
    assert!(reset_time(Some(day - chrono::Duration::seconds(1)), Some(60), now).contains("(jam"));
    assert!(reset_time(Some(day), Some(300), now).contains("(jam"));
    assert_eq!(
        reset_time(Some(now), Some(300), now),
        "Menunggu pembaruan reset"
    );
    assert_eq!(
        reset_time(None, Some(300), now),
        "Waktu reset belum tersedia"
    );
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/rate_limits.json")).unwrap();
    value["rateLimitResetCredits"]["credits"] = json!([
        {"status":"available","expiresAt":day.timestamp()},
        {"status":"redeemed","expiresAt":(now + chrono::Duration::minutes(1)).timestamp()},
        {"status":"available","expiresAt":(now - chrono::Duration::minutes(1)).timestamp()},
        {"status":"available","expiresAt":(now + chrono::Duration::hours(2)).timestamp()},
        {"status":"available","expiresAt":null},
        {"status":"available","expiresAt":i64::MAX}
    ]);
    let usage = map_usage(value, "a").unwrap();
    assert_eq!(usage.resets_available, Some(3));
    assert_eq!(usage.reset_credit_expirations.len(), 3);
    let early = now + chrono::Duration::hours(2);
    let formatted = |at: chrono::DateTime<Utc>| {
        format!(
            "Terdekat kedaluwarsa: {}",
            at.with_timezone(&chrono::Local).format("%d/%m/%Y %H.%M")
        )
    };
    assert_eq!(
        reset_expiration(&usage.reset_credit_expirations, now),
        formatted(early)
    );
    assert_eq!(
        reset_expiration(&usage.reset_credit_expirations, early),
        formatted(day)
    );
    assert_eq!(
        reset_expiration(&usage.reset_credit_expirations, day),
        "Waktu kedaluwarsa belum tersedia"
    );
    assert_eq!(
        reset_expiration(&[], now),
        "Waktu kedaluwarsa belum tersedia"
    );
}

#[test]
fn appearance_defaults_round_trip_and_localizes_cached_data() {
    use quota_pulse::{
        i18n::{self, Language, Theme},
        model::{AccountState, AuthState},
        ui::UiSnapshot,
    };
    let mut config = Config::parse("refresh_interval_seconds = 90").unwrap();
    assert_eq!(config.language, Language::En);
    assert_eq!(config.theme, Theme::Light);
    assert!(Config::parse("language = 'fr'").is_err());
    assert!(Config::parse("theme = 'system'").is_err());
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("config.toml");
    let mut state = AccountState {
        connected: true,
        auth: AuthState::SignedIn,
        usage: Some(
            map_usage(
                serde_json::from_str(include_str!("fixtures/rate_limits.json")).unwrap(),
                "a",
            )
            .unwrap(),
        ),
        error: Some(Error::Unavailable.to_string()),
        ..Default::default()
    };
    for language in [Language::En, Language::Id] {
        for theme in [Theme::Light, Theme::Dark] {
            config.language = language;
            config.theme = theme;
            config.save(&path).unwrap();
            let loaded = Config::load(&path).unwrap();
            assert_eq!((loaded.language, loaded.theme), (language, theme));
            let view = UiSnapshot::new(&state, &loaded);
            assert_eq!(
                view.status,
                i18n::tr(language, "Jaringan atau layanan Codex tidak tersedia")
            );
            assert_eq!(view.limits[0].label, i18n::tr(language, "5 jam"));
            assert_eq!(view.limits[1].label, i18n::tr(language, "Mingguan"));
            assert_eq!(view.limits[0].remaining, 83.0);
            assert_eq!(view.controls[0].label, i18n::tr(language, "Segarkan"));
        }
    }
    let now = Utc.timestamp_opt(1000, 0).unwrap();
    assert_eq!(
        i18n::countdown(
            Language::En,
            Some(now + chrono::Duration::days(2) + chrono::Duration::hours(3)),
            now
        ),
        "Resets in 2d 3h"
    );
    assert_eq!(
        i18n::countdown(Language::En, Some(now + chrono::Duration::seconds(30)), now),
        "Resets in 30s"
    );
    assert_eq!(
        i18n::countdown(Language::En, Some(now), now),
        "Waiting for reset update"
    );
    assert_eq!(
        i18n::period(Language::En, "secondary", None),
        "Secondary limit"
    );
    assert_eq!(
        i18n::period(Language::En, "primary", Some(15)),
        "15 minutes"
    );
    assert_eq!(
        i18n::message(Language::En, &Error::Rpc(-32600).to_string()),
        "Codex request failed (code -32600)"
    );
    state.error = None;
    state.clear_session(AuthState::SignedOut);
    config.language = Language::En;
    let view = UiSnapshot::new(&state, &config);
    assert_eq!(view.controls[0].label, "Refresh");
    assert!(view.quota_message.unwrap().contains("codex login"));
    state.auth = AuthState::SigningIn;
    assert_eq!(
        UiSnapshot::new(&state, &config).status,
        "Complete sign-in in your browser"
    );
}

#[test]
fn tray_ring_follows_percentage_clockwise_and_preserves_alpha() {
    use quota_pulse::tray::tray_color;
    let size = 64;
    let color = tray_color(100.0);
    let pixel = |icon: &ksni::Icon, x: usize, y: usize| {
        let i = (y * size as usize + x) * 4;
        <[u8; 4]>::try_from(&icon.data[i..i + 4]).unwrap()
    };
    let empty = render_icon("0%", color, size);
    let quarter = render_icon("25%", color, size);
    let full = render_icon("100%", color, size);
    assert_eq!(pixel(&empty, 60, 32), [255, 232, 235, 238]);
    assert_eq!(pixel(&quarter, 52, 12), color);
    assert_eq!(pixel(&quarter, 12, 12), pixel(&empty, 12, 12));
    for (x, y) in [(32, 3), (60, 32), (32, 60), (3, 32)] {
        assert_eq!(pixel(&full, x, y), color);
    }
    assert!(full.data.chunks_exact(4).any(|p| p[0] > 0 && p[0] < 255));
    // Unpremultiplication keeps the color intact at translucent edges.
    assert!(
        full.data
            .chunks_exact(4)
            .any(|p| { p[0] > 0 && p[0] < 255 && p[2] > p[1] && p[2] > p[3] })
    );
    for label in ["?", "..."] {
        let unknown = render_icon(label, color, size);
        for (x, y) in [(32, 3), (60, 32), (32, 60), (3, 32)] {
            assert_eq!(pixel(&unknown, x, y), pixel(&empty, x, y));
        }
    }
}

#[test]
fn tray_prioritizes_five_hours_and_marks_weekly_fallback() {
    use ksni::Tray;
    use quota_pulse::{
        i18n::Language,
        model::AccountState,
        tray::{QuotaTray, render_icon_with_text_color, tray_color},
    };
    let (actions, _receiver) = tokio::sync::mpsc::channel(1);
    let mut tray = QuotaTray::new(AccountState::default(), Config::default(), actions);
    // Each update also checks switching back from weekly to the five-hour window.
    for (short, weekly, expected, remaining, is_weekly) in [
        (Some(100.0), Some(99.0), "100%", 100.0, false),
        (Some(0.0), Some(90.0), "90%", 90.0, true),
        (Some(80.0), Some(20.0), "80%", 80.0, false),
        (Some(0.9), Some(90.0), "0%", 0.9, false),
        (None, Some(90.0), "90%", 90.0, true),
        (Some(0.0), Some(0.0), "0%", 0.0, true),
        (Some(0.0), None, "0%", 0.0, false),
        (Some(50.0), Some(0.0), "50%", 50.0, false),
    ] {
        let window = |value: Option<f64>, minutes| {
            value.map(|remaining| {
                json!({
                    "usedPercent": 100.0 - remaining, "windowDurationMins": minutes,
                })
            })
        };
        let usage = map_usage(
            json!({"rateLimits": {
                "primary": window(short, 300), "secondary": window(weekly, 10080),
            }}),
            "synthetic",
        )
        .unwrap();
        let font_color = if is_weekly {
            [29, 78, 216]
        } else {
            [25, 30, 38]
        };
        for reverse in [false, true] {
            let mut usage = usage.clone();
            if reverse {
                usage.limits.reverse();
            }
            tray.state.usage = Some(usage);
            for (language, period) in [
                (Language::En, if is_weekly { "Weekly" } else { "5 hours" }),
                (Language::Id, if is_weekly { "Mingguan" } else { "5 jam" }),
            ] {
                tray.set_config(Config {
                    language,
                    ..Config::default()
                });
                let title = format!("Quota Pulse · Codex · {period}: {expected}");
                assert_eq!(tray.title(), title);
                assert_eq!(tray.tool_tip().title, title);
                for (icon, size) in tray.icon_pixmap().iter().zip([16, 22, 24, 32, 48, 64]) {
                    let expected_icon = render_icon_with_text_color(
                        expected,
                        tray_color(remaining),
                        font_color,
                        size,
                    );
                    assert_eq!(icon.data, expected_icon.data);
                }
            }
        }
    }
    // Missing durations use IDs; explicit unrelated durations do not.
    for (bucket, expected) in [
        (json!({"primary": {"usedPercent": 10}}), "5 hours: 90%"),
        (json!({"secondary": {"usedPercent": 10}}), "Weekly: 90%"),
        (
            json!({"primary": {"usedPercent": 10, "windowDurationMins": 15}}),
            "?",
        ),
        (
            json!({"secondary": {"usedPercent": 10, "windowDurationMins": 60}}),
            "?",
        ),
        (
            json!({"secondary": {"usedPercent": 10, "windowDurationMins": 300}}),
            "5 hours: 90%",
        ),
        (
            json!({"primary": {"usedPercent": 10, "windowDurationMins": 10080}}),
            "Weekly: 90%",
        ),
        (json!({}), "?"),
    ] {
        tray.set_config(Config::default());
        tray.state.usage = Some(map_usage(json!({"rateLimits": bucket}), "synthetic").unwrap());
        assert_eq!(tray.title(), format!("Quota Pulse · Codex · {expected}"));
    }
    tray.state.usage = None;
    assert_eq!(tray.title(), "Quota Pulse · Codex · ?");
    tray.state.connecting = true;
    assert_eq!(tray.title(), "Quota Pulse · Codex · ...");
    tray.state.connecting = false;
    tray.state.auth_busy = true;
    assert_eq!(tray.title(), "Quota Pulse · Codex · ...");
}

#[test]
fn tray_supports_weekly_and_monthly_fallbacks() {
    use ksni::Tray;
    use quota_pulse::{
        i18n::Language,
        model::AccountState,
        tray::{QuotaTray, render_icon_with_text_color, tray_color},
    };
    let (tx, _rx) = tokio::sync::mpsc::channel(1);
    let mut tray = QuotaTray::new(AccountState::default(), Config::default(), tx);
    for (short, long_minutes, expected_remaining, long_period) in [
        (None, 43200, 70.0_f64, true),
        (None, 10080, 70.0, true),
        (Some(0.0), 43200, 70.0, true),
        (Some(0.9), 43200, 0.9, false),
        (Some(55.0), 43200, 55.0, false),
    ] {
        for reverse in [false, true] {
            let mut usage = map_usage(json!({"rateLimits": {
                "primary": short.map(|remaining| json!({"usedPercent": 100.0-remaining,"windowDurationMins":300})),
                "secondary": {"usedPercent":30,"windowDurationMins":long_minutes}
            }}), "test").unwrap();
            if reverse {
                usage.limits.reverse();
            }
            tray.state.usage = Some(usage);
            for language in [Language::Id, Language::En] {
                tray.set_config(Config {
                    language,
                    ..Config::default()
                });
                let minutes = if long_period { long_minutes } else { 300 };
                let period = quota_pulse::i18n::period(language, "secondary", Some(minutes));
                let title = format!(
                    "Quota Pulse · Codex · {period}: {:.0}%",
                    expected_remaining.floor()
                );
                assert_eq!(tray.title(), title);
                assert_eq!(tray.tool_tip().title, title);
                for icon in tray.icon_pixmap() {
                    assert_eq!(
                        icon.data,
                        render_icon_with_text_color(
                            &format!("{:.0}%", expected_remaining.floor()),
                            tray_color(expected_remaining),
                            if long_period {
                                [29, 78, 216]
                            } else {
                                [25, 30, 38]
                            },
                            icon.width
                        )
                        .data
                    );
                }
            }
        }
    }
    tray.set_config(Config {
        language: Language::En,
        ..Config::default()
    });
    for (bucket, expected) in [
        (
            json!({"primary":{"usedPercent":30,"windowDurationMins":43200}}),
            "Monthly: 70%",
        ),
        (
            json!({"primary":{"usedPercent":100,"windowDurationMins":300},"secondary":{"usedPercent":100,"windowDurationMins":43200}}),
            "Monthly: 0%",
        ),
        (
            json!({"primary":{"usedPercent":30,"windowDurationMins":43200},"secondary":{"usedPercent":20,"windowDurationMins":10080}}),
            "Weekly: 80%",
        ),
    ] {
        tray.state.usage = Some(map_usage(json!({"rateLimits":bucket}), "test").unwrap());
        assert_eq!(tray.title(), format!("Quota Pulse · Codex · {expected}"));
    }
    for (language, expected) in [(Language::Id, "Bulanan"), (Language::En, "Monthly")] {
        assert_eq!(
            quota_pulse::i18n::period(language, "primary", Some(43200)),
            expected
        );
    }
}

#[test]
fn antigravity_tray_uses_the_lowest_quota_across_model_groups() {
    use ksni::Tray;
    use quota_pulse::{
        model::{AccountState, ProviderId},
        tray::QuotaTray,
    };
    let (actions, _receiver) = tokio::sync::mpsc::channel(1);
    let usage = quota_pulse::provider::antigravity::map_usage(
        json!({"status":"SUCCESS","command":{"data":{"groups":[
            {"name":"Gemini Models","buckets":[{"id":"gemini-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.75}]},
            {"name":"Claude Models","buckets":[{"id":"claude-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.25}]}
        ]}}}),
        "antigravity-default",
    )
    .unwrap();
    let state = AccountState {
        usage: Some(usage),
        ..Default::default()
    };
    let tray = QuotaTray::for_provider(
        state,
        Config::default(),
        ProviderId::Antigravity,
        actions,
        tokio::sync::mpsc::channel(1).0,
    );
    assert_eq!(tray.title(), "Quota Pulse · Antigravity · Weekly: 25%");
}

#[test]
fn weekly_text_is_blue_inside_the_white_disk() {
    use quota_pulse::tray::{render_icon_with_text_color, tray_color};
    for size in [16, 22, 24, 32, 48, 64] {
        let color = tray_color(90.0);
        let dark = render_icon("90%", color, size);
        let blue = render_icon_with_text_color("90%", color, [29, 78, 216], size);
        assert_ne!(dark.data, blue.data);
        assert!((size / 3..size * 2 / 3).any(|y| {
            (size / 4..size * 3 / 4).any(|x| {
                let i = ((y * size + x) * 4) as usize;
                let p = &blue.data[i..i + 4];
                p[0] == 255 && p[1] < 150 && p[2] < 180 && p[3] > p[2]
            })
        }));
    }
}

#[test]
fn claude_selection_and_read_only_controls() {
    use quota_pulse::{
        app::Action,
        model::{AccountState, ProviderId},
        ui::UiSnapshot,
    };
    let config = Config::parse("selected_provider='anthropic'").unwrap();
    assert_eq!(
        config.active_account().unwrap().provider,
        ProviderId::Anthropic
    );
    let view = UiSnapshot::new(&AccountState::default(), &config);
    assert!(view.provider.contains("Claude"));
    assert!(
        view.controls
            .iter()
            .all(|c| !matches!(c.action, Action::Login | Action::Logout))
    );
    assert!(view.quota_message.unwrap().contains("claude auth login"));
    let restored = Config::parse(&toml::to_string(&config).unwrap()).unwrap();
    assert_eq!(restored.selected_provider, ProviderId::Anthropic);
    assert_eq!(
        Config::parse("").unwrap().selected_provider,
        ProviderId::OpenAi
    );
    assert!(Config::parse("selected_provider='unknown'").is_err());
}

#[test]
fn antigravity_is_a_read_only_default_provider() {
    use quota_pulse::{
        app::Action,
        config::TrayPalette,
        model::{AccountState, ProviderId},
        ui::UiSnapshot,
    };
    let config = Config::parse("selected_provider='antigravity'").unwrap();
    assert_eq!(
        config.active_account().unwrap().provider,
        ProviderId::Antigravity
    );
    assert_eq!(
        config.tray_for(ProviderId::Antigravity).palette,
        TrayPalette::Blue
    );
    let view = UiSnapshot::new(&AccountState::default(), &config);
    assert!(view.provider.contains("Antigravity"));
    assert!(view.quota_message.unwrap().contains("Antigravity CLI"));
    assert!(
        view.controls
            .iter()
            .all(|control| !matches!(control.action, Action::Login | Action::Logout))
    );
    let state = AccountState {
        usage: Some(
            quota_pulse::provider::antigravity::map_usage(
            serde_json::json!({"status":"SUCCESS","command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","name":"Weekly Limit Remaining","window":"weekly","remaining_fraction":0.75}]}]}}}),
            "antigravity-default",
        )
        .unwrap(),
        ),
        ..Default::default()
    };
    let usage_view = UiSnapshot::new(&state, &config);
    assert_eq!(
        usage_view.limits[0].label,
        "Gemini Models · Weekly Limit Remaining"
    );
    assert_eq!(
        Config::parse(&toml::to_string(&config).unwrap())
            .unwrap()
            .selected_provider,
        ProviderId::Antigravity
    );
}

#[test]
fn provider_tray_preferences_validate_and_survive_restart() {
    use quota_pulse::config::{ProviderTrayConfig, TrayPalette, validate_tray};
    use quota_pulse::model::ProviderId;
    let mut config = Config::parse("").unwrap();
    assert!(config.tray_for(ProviderId::OpenAi).enabled);
    assert_eq!(
        config.tray_for(ProviderId::OpenAi).palette,
        TrayPalette::Green
    );
    assert_eq!(
        config.tray_for(ProviderId::Anthropic).palette,
        TrayPalette::Purple
    );
    assert_eq!(
        config.tray_for(ProviderId::Antigravity).palette,
        TrayPalette::Blue
    );
    config.tray = vec![ProviderTrayConfig {
        provider: ProviderId::Anthropic,
        enabled: false,
        palette: TrayPalette::Blue,
    }];
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("config.toml");
    config.save(&path).unwrap();
    let loaded = Config::load(&path).unwrap();
    assert_eq!(loaded.tray, config.tray);
    let setting = config.tray[0].clone();
    assert!(
        validate_tray(&[setting.clone(), setting])
            .unwrap_err()
            .contains("unik")
    );
    let enabled = ProviderTrayConfig::default_for(ProviderId::OpenAi);
    assert!(
        validate_tray(&vec![enabled; 4])
            .unwrap_err()
            .contains("Maksimal 3")
    );
    assert!(Config::parse("[[tray]]\nprovider='openai'\nenabled=true\npalette='pink'").is_err());
    assert!(Config::parse("[[tray]]\nprovider='unknown'\nenabled=true\npalette='blue'").is_err());
    for palette in [TrayPalette::Green, TrayPalette::Blue, TrayPalette::Purple] {
        for (remaining, index) in [
            (100.0, 0),
            (70.01, 0),
            (70.0, 1),
            (30.0, 1),
            (29.99, 2),
            (5.0, 2),
            (4.99, 3),
            (0.0, 3),
        ] {
            let [r, g, b] = palette.colors()[index];
            assert_eq!(palette.color(remaining), [255, r, g, b]);
        }
    }
}

#[test]
fn provider_icons_follow_login_and_preferences_independently() {
    use quota_pulse::{
        model::{AccountState, AuthState, ProviderId},
        tray::visible_providers,
    };
    let mut config = Config::default();
    let mut codex = AccountState::default();
    let mut claude = AccountState::default();
    assert!(
        visible_providers(
            &config,
            &[
                (ProviderId::OpenAi, &codex),
                (ProviderId::Anthropic, &claude)
            ]
        )
        .is_empty()
    );
    codex.auth = AuthState::SignedIn;
    claude.auth = AuthState::SignedIn;
    claude.connected = false;
    claude.error = Some("offline".into());
    let states = [
        (ProviderId::OpenAi, &codex),
        (ProviderId::Anthropic, &claude),
    ];
    assert_eq!(
        visible_providers(&config, &states),
        vec![ProviderId::OpenAi, ProviderId::Anthropic]
    );
    config.selected_provider = ProviderId::Anthropic;
    assert_eq!(visible_providers(&config, &states).len(), 2);
    let mut setting = config.tray_for(ProviderId::OpenAi);
    setting.enabled = false;
    config.tray.push(setting);
    assert_eq!(
        visible_providers(&config, &states),
        vec![ProviderId::Anthropic]
    );
    config
        .accounts
        .iter_mut()
        .find(|a| a.provider == ProviderId::Anthropic)
        .unwrap()
        .enabled = false;
    assert!(visible_providers(&config, &states).is_empty());
}
