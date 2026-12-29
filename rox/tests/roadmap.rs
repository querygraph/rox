#[test]
fn unirox_progress_matches_the_rox_roadmap() {
    fn checklist(text: &str) -> String {
        let (_, section) = text.split_once("\n## UniRox roadmap\n").unwrap();
        let (list, _) = section.split_once("\n## ").unwrap();
        assert!(list.contains("- ["));
        list.trim().replace("](UNIROX.md#", "](#")
    }
    assert_eq!(checklist(include_str!("../../ROADMAP.md")), checklist(include_str!("../../UNIROX.md")));
}
