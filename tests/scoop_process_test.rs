use nsh_app_sundae::scoop::process::{
    ScoopOp, TaskQueue, TaskStatus, build_scoop_command, encode_powershell_script,
    encode_powershell_script_for_ps1, validate_bucket_url, validate_scoop_name,
};
use std::path::Path;
use std::time::Duration;

#[test]
fn test_scoop_op_args() {
    assert_eq!(
        ScoopOp::Install("git".into()).to_args(),
        vec!["install", "git"]
    );
    assert_eq!(
        ScoopOp::uninstall("git", false).to_args(),
        vec!["uninstall", "git"]
    );
    assert_eq!(
        ScoopOp::uninstall("git", true).to_args(),
        vec!["uninstall", "git", "--purge"]
    );
    assert_eq!(
        ScoopOp::Update("curl".into()).to_args(),
        vec!["update", "curl"]
    );
    assert_eq!(ScoopOp::UpdateAll.to_args(), vec!["update", "*"]);
    assert_eq!(
        ScoopOp::Hold("neovim".into()).to_args(),
        vec!["hold", "neovim"]
    );
    assert_eq!(
        ScoopOp::Unhold("neovim".into()).to_args(),
        vec!["unhold", "neovim"]
    );
    assert_eq!(
        ScoopOp::BucketAdd {
            name: "extras".into(),
            url: None
        }
        .to_args(),
        vec!["bucket", "add", "extras"]
    );
    assert_eq!(
        ScoopOp::BucketAdd {
            name: "custom".into(),
            url: Some("https://example.com/b".into())
        }
        .to_args(),
        vec!["bucket", "add", "custom", "https://example.com/b"]
    );
    assert_eq!(
        ScoopOp::BucketRm("extras".into()).to_args(),
        vec!["bucket", "rm", "extras"]
    );
    assert_eq!(ScoopOp::BucketUpdate.to_args(), vec!["update"]);
}

#[test]
fn test_scoop_name_and_bucket_url_validation_rejects_injection() {
    for valid in ["git", "ripgrep", "7zip", "nerd-fonts", "foo_bar.1"] {
        assert!(
            validate_scoop_name(valid).is_ok(),
            "{valid} should be valid"
        );
    }

    for invalid in [
        "",
        " ",
        " git",
        "-purge",
        "--global",
        ".hidden",
        "..",
        "git; calc.exe",
        "git && whoami",
        "git|dir",
        "$(calc)",
        "`calc`",
        "main/git",
        r"main\git",
        "git\ncalc",
    ] {
        assert!(
            validate_scoop_name(invalid).is_err(),
            "{invalid:?} must be rejected"
        );
    }

    for valid_url in [
        "https://github.com/ScoopInstaller/Extras",
        "git://git.example.com/bucket.git",
    ] {
        assert!(
            validate_bucket_url(valid_url).is_ok(),
            "{valid_url} should be valid"
        );
    }

    // Existing local directory is allowed when absolute and free of metacharacters.
    let temp_dir = std::env::temp_dir().join("sundae_valid_bucket_dir");
    std::fs::create_dir_all(&temp_dir).unwrap();
    assert!(validate_bucket_url(temp_dir.to_string_lossy().as_ref()).is_ok());
    let _ = std::fs::remove_dir_all(&temp_dir);

    for invalid_url in [
        "",
        "http://evil.example.com/bucket",
        "https://",
        "https:///missing-host",
        "https://example.com/b;calc",
        "https://example.com/$(calc)",
        "https://example.com/`whoami`",
        "https://example.com/a b",
        "https://example.com/b'foo",
        "-oProxyCommand=calc",
        r"C:\nonexistent_sundae_bucket_dir_xyz",
        "https://example.com/b\u{2018}foo",
        "https://example.com/b\u{2019};calc",
        "https://example.com/b\u{201A}foo",
        "https://example.com/b\u{201B}foo",
        r"\\server\share\bucket",
        "//server/share/bucket",
        r"\\?\UNC\server\share\bucket",
        r"\/server\share\bucket",
    ] {
        assert!(
            validate_bucket_url(invalid_url).is_err(),
            "{invalid_url:?} must be rejected"
        );
    }
}

#[test]
fn test_encoded_powershell_script_escapes_curly_quotes_in_ps1_path() {
    use base64::Engine;

    let ps1 = Path::new("C:\\Users\\O\u{2019}Brien;calc\\scoop.ps1");
    let encoded = encode_powershell_script_for_ps1(ps1, &["install".into(), "git".into()]);
    let raw = base64::engine::general_purpose::STANDARD
        .decode(encoded)
        .expect("valid base64");
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let script = String::from_utf16(&units).expect("valid utf-16le");
    assert!(
        !script.contains('\u{2019}'),
        "raw curly quote leaked: {script}"
    );
    assert!(
        script.contains("$('C:\\Users\\O' + [string][char]0x2019 + 'Brien;calc\\scoop.ps1')"),
        "expected hardened subexpression quoting, got: {script}"
    );
}

#[test]
fn test_build_scoop_command_uses_file_or_encoded_command_never_dash_command() {
    let ps1 = Path::new(r"C:\scoop\apps\scoop\current\bin\scoop.ps1");
    let cmd = build_scoop_command(&ScoopOp::Install("git".into()), Some(ps1))
        .expect("valid command")
        .expect("command present");
    let args: Vec<String> = cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(!args.iter().any(|a| a.eq_ignore_ascii_case("-Command")));
    let expected_ps1_encoded =
        encode_powershell_script_for_ps1(ps1, &["install".into(), "git".into()]);
    assert_eq!(
        args,
        vec![
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &expected_ps1_encoded,
        ]
    );

    let fallback_cmd = build_scoop_command(
        &ScoopOp::BucketAdd {
            name: "dorado".into(),
            url: Some("https://github.com/chawyehsu/dorado".into()),
        },
        None,
    )
    .expect("valid fallback command")
    .expect("command present");
    let fb_args: Vec<String> = fallback_cmd
        .get_args()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    assert!(!fb_args.iter().any(|a| a.eq_ignore_ascii_case("-Command")));
    let expected_encoded = encode_powershell_script(&[
        "bucket".into(),
        "add".into(),
        "dorado".into(),
        "https://github.com/chawyehsu/dorado".into(),
    ]);
    assert_eq!(
        fb_args,
        vec![
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-EncodedCommand",
            &expected_encoded,
        ]
    );

    // Malicious inputs fail before building any Command.
    assert!(build_scoop_command(&ScoopOp::Install("git;calc".into()), Some(ps1)).is_err());
    assert!(build_scoop_command(&ScoopOp::Install("extras/ripgrep".into()), Some(ps1)).is_ok());
    assert!(
        build_scoop_command(
            &ScoopOp::BucketAdd {
                name: "bad".into(),
                url: Some("http://insecure.example/repo".into()),
            },
            None,
        )
        .is_err()
    );
}

#[test]
fn test_task_queue_rejects_invalid_op_without_spawning() {
    let queue = TaskQueue::new();
    let status_rx = queue.subscribe_status();
    queue.enqueue(ScoopOp::Install("git;calc".into()));

    let mut failed_msg = None;
    for _ in 0..40 {
        while let Ok(st) = status_rx.try_recv() {
            if let TaskStatus::Failed { error, .. } = st {
                failed_msg = Some(error);
            }
        }
        if failed_msg.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(25));
    }

    let err = failed_msg.expect("invalid op must fail immediately");
    assert!(err.contains("参数校验失败"));
    assert_eq!(queue.pending_count(), 0);
}
