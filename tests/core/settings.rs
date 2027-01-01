use listek::settings::*;

#[test]
fn settings_survive_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nová složka").join("nastaveni.json");
    let s = Settings { on_top: true, zoom: 1.2, paper: Paper::Dark, window: Some([1, -2, 3, 4]), ..Default::default() };
    s.save(&path).unwrap();
    assert_eq!(Settings::load(&path), s);
}

#[test]
fn missing_damaged_or_older_file_falls_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("n.json");
    assert_eq!(Settings::load(&path), Settings::default());
    std::fs::write(&path, "{rozbité").unwrap();
    assert_eq!(Settings::load(&path), Settings::default());
    std::fs::write(&path, r#"{"on_top":true}"#).unwrap();
    assert_eq!(Settings::load(&path), Settings { on_top: true, ..Default::default() });
    std::fs::write(&path, r#"{"zoom":900}"#).unwrap();
    assert!(Settings::load(&path).zoom <= 3.0);
}

#[test]
fn paper_is_white_and_handwritten_by_default() {
    assert_eq!(Settings::default().paper, Paper::White);
    assert_eq!(Settings::default().writing, Writing::Hand);
}
