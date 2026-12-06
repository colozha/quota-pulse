use quota_pulse::provider::{UsageProvider, codex::CodexProvider};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::PathBuf,
};
use tokio::sync::mpsc;

fn cli_fingerprint() -> Option<u64> {
    let home = std::env::var_os("CODEX_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".codex")))?;
    let bytes = fs::read(home.join("auth.json")).ok()?;
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    Some(hash.finish())
}

#[tokio::test]
#[ignore = "requires Codex CLI; uses an empty temporary CODEX_HOME without logging in"]
async fn installed_codex_reads_empty_cli_home_without_login() {
    let before = cli_fingerprint();
    let home = tempfile::tempdir().unwrap();
    let (tx, _notices) = mpsc::channel(32);
    let provider = CodexProvider::connect(
        std::path::Path::new("codex"),
        home.path(),
        "smoke-test".into(),
        1,
        tx,
    )
    .await
    .unwrap();
    assert!(provider.auth_status().await.unwrap().is_none());
    assert!(provider.begin_login().await.is_err());
    assert!(provider.logout().await.is_err());
    provider.stop().await;
    assert_eq!(
        before,
        cli_fingerprint(),
        "CLI session must remain unchanged"
    );
    assert!(!home.path().join("auth.json").exists());
}
