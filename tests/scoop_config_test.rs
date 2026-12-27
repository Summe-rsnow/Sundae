use nsh_app_sundae::scoop::config::{ScoopConfig, SundaePrefs};
use std::fs;

#[test]
fn test_scoop_config_parse_and_serialize_preserves_extra() {
    let json = r#"{
        "proxy": "127.0.0.1:7890",
        "gh_token": "ghp_secret123",
        "aria2-enabled": true,
        "aria2-split": 8,
        "scoop_repo": "https://gitee.com/scoop-installer/scoop",
        "scoop_branch": "develop",
        "use_sqlite_cache": true,
        "last_update": "2026-11-22T00:00:00Z",
        "root_path": "D:\\Scoop"
    }"#;

    let cfg = ScoopConfig::from_json(json).expect("parse config");
    assert_eq!(cfg.proxy, Some("127.0.0.1:7890".to_string()));
    assert_eq!(cfg.gh_token, Some("ghp_secret123".to_string()));
    assert!(cfg.aria2_enabled);
    assert_eq!(cfg.aria2_split, 8);
    assert_eq!(cfg.scoop_branch, "develop");
    assert!(cfg.use_sqlite_cache);
    assert_eq!(
        cfg.extra.get("last_update").and_then(|v| v.as_str()),
        Some("2026-11-22T00:00:00Z")
    );

    let serialized = cfg.to_json_pretty().expect("serialize config");
    assert!(serialized.contains("127.0.0.1:7890"));
    assert!(serialized.contains("aria2-enabled"));
    assert!(serialized.contains("last_update"));
    assert!(serialized.contains("root_path"));
}

#[test]
fn test_sundae_prefs_round_trip() {
    let temp_dir = std::env::temp_dir().join("sundae_test_prefs");
    let _ = fs::remove_dir_all(&temp_dir);
    let path = temp_dir.join("prefs.json");

    // Missing file returns sensible defaults
    let default_prefs = SundaePrefs::load_from(&path);
    assert_eq!(default_prefs.theme_mode, "system");
    assert_eq!(default_prefs.close_behavior, "ask");

    // Save custom theme_mode & close_behavior
    let prefs = SundaePrefs {
        theme_mode: "dark".to_string(),
        close_behavior: "tray".to_string(),
    };
    prefs.save_to(&path).expect("save prefs");

    let reloaded = SundaePrefs::load_from(&path);
    assert_eq!(reloaded, prefs);

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_scoop_config_load_surfaces_parse_error_and_saves_atomically() {
    let temp_dir = std::env::temp_dir().join("sundae_test_scoop_cfg_atomic");
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();
    let path = temp_dir.join("config.json");

    // Missing file returns default config cleanly.
    let missing_cfg = ScoopConfig::load_from(&path).expect("missing file uses default");
    assert_eq!(missing_cfg, ScoopConfig::default());

    // Corrupt JSON must error instead of silently returning Default.
    fs::write(&path, "{ invalid json").unwrap();
    let err = ScoopConfig::load_from(&path).expect_err("corrupt JSON must return Err");
    assert!(err.contains("解析"));

    // Atomic save writes target cleanly and leaves no sibling .tmp file behind.
    let cfg = ScoopConfig {
        proxy: Some("127.0.0.1:7890".to_owned()),
        gh_token: Some("ghp_keepme".to_owned()),
        ..ScoopConfig::default()
    };
    cfg.save_to(&path).expect("atomic save succeeds");
    let reloaded = ScoopConfig::load_from(&path).expect("reloaded config valid");
    assert_eq!(reloaded, cfg);

    let leftovers: Vec<_> = fs::read_dir(&temp_dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "expected no leftover .tmp files");

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_scoop_config_strips_utf8_bom() {
    let bom_json =
        "\u{feff}{\"proxy\":\"127.0.0.1:7890\",\"aria2-enabled\":true,\"aria2-split\":6}";
    let cfg = ScoopConfig::from_json(bom_json).expect("BOM-prefixed JSON should parse");
    assert_eq!(cfg.proxy.as_deref(), Some("127.0.0.1:7890"));
    assert!(cfg.aria2_enabled);
    assert_eq!(cfg.aria2_split, 6);

    let temp_dir = std::env::temp_dir().join("sundae_test_scoop_cfg_bom");
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).unwrap();
    let path = temp_dir.join("config.json");
    fs::write(&path, bom_json.as_bytes()).unwrap();

    let loaded = ScoopConfig::load_from(&path).expect("load_from should parse BOM JSON");
    assert_eq!(loaded, cfg);

    let _ = fs::remove_dir_all(&temp_dir);
}
