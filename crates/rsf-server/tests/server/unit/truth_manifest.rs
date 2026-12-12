use rsf_server::truth::build_version;

#[test]
fn build_version_is_branch_hash_changeset() {
    let m = r#"{"buildInfo":{"Scm":{"Branch":"release","ChangeId":"168909"}}}"#;
    assert_eq!(build_version(m).unwrap().as_deref(), Some("release#168909"));
    assert_eq!(build_version("{}").unwrap(), None);
}
