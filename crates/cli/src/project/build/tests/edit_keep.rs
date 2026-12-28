use super::*;

#[test]
fn a_store_holding_both_an_edit_and_a_keep_stops_the_build_with_both_ways_out() {
    let mut edits: BTreeMap<String, Edits> = BTreeMap::new();
    edits.insert(
        "00000001".into(),
        BTreeMap::from([(
            "FC1".into(),
            sclbench_db::Edit {
                id: 1,
                folder: "00000001".into(),
                block: "FC1".into(),
                text: Some("FUNCTION FC 1 : VOID\n".into()),
                base: "h".into(),
                note: String::new(),
                at: String::new(),
            },
        )]),
    );
    let keeps = BTreeMap::from([(
        "00000001".into(),
        BTreeMap::from([(
            "FC1".into(),
            sclbench_db::KeepDecision {
                folder: "00000001".into(),
                block: "FC1".into(),
                content_hash: "h".into(),
                hash_version: 1,
                reason: "mine".into(),
                kept_by: "user".into(),
                kept_at: String::new(),
            },
        )]),
    )]);
    let path = Path::new("PLANT.sclb");
    let err = super::refuse_both(path, &edits, &keeps).unwrap_err();
    let text = err.message();
    assert!(text.contains("FC1"), "{text}");
    assert!(
        text.contains("sclbench edit PLANT.sclb FC1 --revert"),
        "{text}"
    );
    assert!(
        text.contains("sclbench keep-original PLANT.sclb FC1 --withdraw"),
        "{text}"
    );
    // an edit only or a keep only is not both
    let no_keeps = BTreeMap::new();
    assert!(super::refuse_both(path, &edits, &no_keeps).is_ok());
    assert!(super::refuse_both(path, &BTreeMap::new(), &keeps).is_ok());
}
