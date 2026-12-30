use super::*;

fn fixture() -> State {
    State {
        host: Uuid::new_v4().urn().to_string(),
        client: Some("fixture-private-client".into()),
        subject: Some("fixture-private-subject".into()),
        grant: Some(Grant {
            access: "fixture-private-access".into(),
            refresh: "fixture-private-refresh".into(),
            expires: 1,
            scope: SCOPES.into(),
        }),
    }
}

#[tokio::test]
async fn fallback_warns_once_across_reads_and_saves() -> Result<()> {
    // Use a fresh process for the process-wide warning, independent of test order.
    const CHILD: &str = "ONETOOL_TEST_FALLBACK_WARNING";
    if std::env::var_os(CHILD).is_some() {
        let tmp = tempfile::tempdir()?;
        let login = Login::at(tmp.path().into())?;
        let path = tmp.path().join("session.json");
        let original = fixture();
        let bytes = serde_json::to_vec_pretty(&original)?;
        fs::write(&path, &bytes)?;
        vault::OFFLINE.set(true);
        for _ in 0..2 {
            assert!(login.account().await?.state == original);
            assert!(fs::read(&path)? == bytes);
        }
        for _ in 0..2 {
            login.account().await?.save()?;
        }
        vault::OFFLINE.set(false);
        assert!(login.account().await?.state == original);
        let sealed = fs::read(&path)?;
        let record: Sealed = serde_json::from_slice(&sealed)?;
        assert!(login.account().await?.state == original);
        vault::remove(&record.keyring_v1)?;
        let error = login
            .account()
            .await
            .err()
            .context("missing key accepted")?;
        assert!(format!("{error:#}").contains("missing test key"));
        assert!(!format!("{error:#}").contains("fixture-private"));
        assert!(fs::read(&path)? == sealed);
        return Ok(());
    }
    let output = timeout(
        Duration::from_secs(30),
        tokio::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                "auth::storage::tests::fallback_warns_once_across_reads_and_saves",
                "--nocapture",
            ])
            .env(CHILD, "1")
            .kill_on_drop(true)
            .output(),
    )
    .await??;
    let stderr = String::from_utf8(output.stderr)?;
    let stdout = String::from_utf8(output.stdout)?;
    assert!(!stderr.contains("fixture-private") && !stdout.contains("fixture-private"));
    assert!(output.status.success() && stdout.contains("1 passed"));
    assert_eq!(stderr.matches("OS keychain unavailable").count(), 1);
    assert!(stderr.contains("plaintext") && stderr.contains("session.json"));
    Ok(())
}

#[tokio::test]
async fn logout_retires_key_only_after_revocation_and_local_commit() -> Result<()> {
    use reqwest::StatusCode;
    let tmp = tempfile::tempdir()?;
    let login = Login::at(tmp.path().into())?;
    let path = tmp.path().join("session.json");
    let mut account = login.account().await?;
    account.state = fixture();
    account.save()?;
    let before = fs::read(&path)?;
    let id = serde_json::from_slice::<Sealed>(&before)?.keyring_v1;
    let error = account
        .finish_logout(StatusCode::SERVICE_UNAVAILABLE)
        .unwrap_err();
    assert!(error.to_string().contains("revocation failed"));
    assert!(!format!("{error:#}").contains("fixture-private"));
    assert!(account.state.grant.is_some() && vault::contains(&id));
    assert!(fs::read(&path)? == before);

    // Force the local write to fail without changing the existing account file.
    account.dir = tmp.path().join("missing");
    assert!(account.finish_logout(StatusCode::OK).is_err());
    drop(account);
    assert!(vault::contains(&id) && fs::read(&path)? == before);
    let mut reopened = login.account().await?;
    assert!(reopened.state.grant.is_some());
    reopened.finish_logout(StatusCode::OK)?;
    drop(reopened);
    assert!(!vault::contains(&id));
    let signed_out: State = serde_json::from_slice(&fs::read(&path)?)?;
    assert!(signed_out.grant.is_none());
    // Another account may sign in now, but not over a grant still in use.
    signed_out.admits("another-subject")?;
    fixture().admits("fixture-private-subject")?;
    let error = fixture().admits("another-subject").unwrap_err().to_string();
    assert!(error.contains("onetool logout") && !error.contains("subject"));
    assert!(login.account().await?.state == signed_out);
    Ok(())
}

#[tokio::test]
async fn failed_migration_preserves_plain_record_and_retires_uncommitted_key() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let login = Login::at(tmp.path().into())?;
    let path = tmp.path().join("session.json");
    // The existing record fits but its base64-encoded envelope exceeds the save limit.
    let mut previous = fixture();
    previous.subject = Some("x".repeat(800 * 1024));
    let bytes = serde_json::to_vec(&previous)?;
    fs::write(&path, &bytes)?;
    let error = login
        .account()
        .await
        .err()
        .context("expected size rejection")?;
    assert!(format!("{error:#}").contains("account record too large"));
    assert!(!format!("{error:#}").contains("fixture-private"));
    assert!(fs::read(&path)? == bytes);
    let id = vault::LAST_PUT
        .take()
        .context("migration did not create a key")?;
    assert!(!vault::contains(&id), "uncommitted key retained");
    Ok(())
}
