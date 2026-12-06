use quota_pulse::provider::{
    Error, UsageProvider,
    codex::CodexProvider,
    rpc::{Notice, ProviderNotice},
};
use serde_json::json;
use std::{fs, path::PathBuf, time::Duration};
use tokio::sync::mpsc;

fn fake_cli() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake_codex.py")
}

async fn connect(
    mode: &str,
) -> (
    CodexProvider,
    mpsc::Receiver<ProviderNotice>,
    tempfile::TempDir,
) {
    let home = tempfile::tempdir().unwrap();
    fs::write(
        home.path().join("_scenario.json"),
        json!({"mode": mode, "signed_in": true}).to_string(),
    )
    .unwrap();
    let (tx, rx) = mpsc::channel(32);
    let provider = CodexProvider::connect_with_timeout(
        &fake_cli(),
        home.path(),
        "test".into(),
        1,
        tx,
        Duration::from_millis(500),
    )
    .await
    .unwrap();
    (provider, rx, home)
}

#[tokio::test]
async fn cli_session_is_used_without_changing_credentials_or_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let (provider, _notices, home) = connect("normal").await;
    let auth = home.path().join("auth.json");
    fs::write(&auth, "synthetic CLI session").unwrap();
    fs::set_permissions(&auth, fs::Permissions::from_mode(0o640)).unwrap();
    fs::set_permissions(home.path(), fs::Permissions::from_mode(0o750)).unwrap();
    assert!(provider.auth_status().await.unwrap().is_some());
    assert_eq!(
        provider.get_usage().await.unwrap().snapshot.bottleneck(),
        Some(83.0)
    );
    assert!(matches!(
        provider.begin_login().await,
        Err(Error::AuthRequired)
    ));
    assert_eq!(
        provider.cancel_login("old-client").await,
        Err(Error::AuthRequired)
    );
    assert_eq!(provider.logout().await, Err(Error::AuthRequired));
    assert_eq!(fs::read_to_string(&auth).unwrap(), "synthetic CLI session");
    assert_eq!(
        fs::metadata(&auth).unwrap().permissions().mode() & 0o777,
        0o640
    );
    assert_eq!(
        fs::metadata(home.path()).unwrap().permissions().mode() & 0o777,
        0o750
    );
    provider.stop().await;
    let requests = fs::read_to_string(home.path().join("_requests.jsonl")).unwrap();
    assert!(requests.lines().next().unwrap().contains("initialize"));
    assert!(requests.lines().nth(1).unwrap().contains("initialized"));
    assert!(!requests.contains("account/login/") && !requests.contains("account/logout"));
    assert!(home.path().join("_stopped").exists());
    let argv = fs::read_to_string(home.path().join("_argv.json")).unwrap();
    assert!(!argv.contains("cli_auth_credentials_store"));
}

#[tokio::test]
async fn partial_updates_preserve_other_limits_and_ignore_old_sequences() {
    let (provider, mut notices, _home) = connect("partial").await;
    let initial = provider.get_usage().await.unwrap();
    let notice = notices.recv().await.unwrap();
    let Notice::Usage { value, sequence } = notice.notice else {
        panic!("expected usage")
    };
    let next = provider.apply_update(&value, sequence).unwrap().unwrap();
    assert_eq!(next.snapshot.bottleneck(), Some(69.0));
    assert_eq!(next.snapshot.limits.len(), 2);
    assert_eq!(next.snapshot.limits[0].window_minutes, Some(300));
    assert_eq!(next.snapshot.resets_available, Some(3));
    assert!(
        provider
            .apply_update(&value, initial.sequence)
            .unwrap()
            .is_none()
    );
    assert!(
        provider
            .apply_update(&json!({"rateLimits": {"limitId": "other"}}), sequence + 1)
            .unwrap()
            .is_none()
    );
    provider.stop().await;
}

#[tokio::test]
async fn fault_cases_are_typed_and_do_not_leak_secrets() {
    for (mode, expected) in [
        ("timeout", Error::Timeout),
        ("malformed", Error::Protocol),
        ("crash", Error::Transport),
        ("expired", Error::AuthRequired),
        ("network", Error::Unavailable),
        ("no_result", Error::Protocol),
    ] {
        let (provider, _notices, _home) = connect(mode).await;
        let error = match provider.get_usage().await {
            Err(e) => e,
            Ok(_) => panic!("expected failure"),
        };
        assert_eq!(error, expected, "scenario: {mode}");
        assert!(!error.to_string().contains("secret"));
        provider.stop().await;
    }
}

#[tokio::test]
async fn api_keys_are_rejected() {
    let (provider, _notices, _home) = connect("api_key").await;
    assert_eq!(
        provider.auth_status().await.unwrap_err(),
        Error::UnsupportedAuth
    );
    provider.stop().await;
}

#[tokio::test]
async fn session_invalidation_drops_usage_in_flight() {
    let (provider, _notices, _home) = connect("delayed").await;
    let read = provider.get_usage();
    let invalidate = async {
        tokio::time::sleep(Duration::from_millis(30)).await;
        provider.clear_cache();
    };
    let (result, _) = tokio::join!(read, invalidate);
    assert!(matches!(result, Err(Error::AuthRequired)));
    provider.stop().await;
}

#[tokio::test]
async fn shutdown_kills_descendants_even_when_wrapper_exits_first() {
    let (provider, _notices, home) = connect("descendant").await;
    let pid: u32 = fs::read_to_string(home.path().join("_grandchild.pid"))
        .unwrap()
        .parse()
        .unwrap();
    provider.stop().await;
    tokio::time::sleep(Duration::from_millis(80)).await;
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    assert!(stat.is_empty() || stat.split_whitespace().nth(2) == Some("Z"));
}

#[tokio::test]
async fn missing_cli_is_actionable() {
    let home = tempfile::tempdir().unwrap();
    let (tx, _) = mpsc::channel(8);
    let result = CodexProvider::connect(
        &home.path().join("does-not-exist"),
        home.path(),
        "test".into(),
        1,
        tx,
    )
    .await;
    assert!(matches!(result, Err(Error::MissingCli)));
}
