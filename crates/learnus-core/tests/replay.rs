use learnus_core::*;
const FIXTURE: &[u8] = include_bytes!("../fixtures/synthetic/replay.json");
#[test]
fn offline_replay_with_no_route_fallback() -> Result<()> {
    let c = LearnUsClient::builder().replay(FIXTURE)?;
    let list = c.courses(Default::default())?;
    assert_eq!(list.courses[0].semester, "2026-Summer");
    assert_eq!(list.courses[0].name, "2026_11_여름");
    assert_eq!(c.classroom("8")?.items[0].meta.key(), "8:a:80");
    assert_eq!(c.detail("8:a:80", Default::default())?.body, "점검");
    assert_eq!(c.classroom("42").err(), Some(Fault::Missing));
    Ok(())
}
#[test]
fn replay_rejects_unknown_fields_hosts_and_unbounded_input() {
    for data in [
        r#"{}"#,
        r#"{"version":2,"pages":{"/":""}}"#,
        r#"{"version":1,"pages":{"/":""},"headers":{}}"#,
    ] {
        assert_eq!(
            LearnUsClient::builder().replay(data.as_bytes()).err(),
            Some(Fault::Invalid)
        );
    }
    for path in [
        "https://other.invalid/",
        "/course/view.php?id=1#anchor",
        "/admin/",
        "/../",
        "/course/view.php?id=33&delete=1",
    ] {
        let raw =
            serde_json::to_vec(&serde_json::json!({"version":1,"pages":{"/":"",path:""}})).unwrap();
        assert_eq!(
            LearnUsClient::builder().replay(&raw).err(),
            Some(Fault::Restricted)
        );
    }
    assert_eq!(
        LearnUsClient::builder()
            .replay(&vec![0; HTML_LIMIT as usize + 1])
            .err(),
        Some(Fault::Limit)
    );
}

#[test]
fn visible_duplicates_do_not_erase_an_explicit_restriction() -> Result<()> {
    let mut raw: serde_json::Value = serde_json::from_slice(FIXTURE).unwrap();
    let room = &mut raw["pages"]["/course/view.php?id=8"];
    let html = room.as_str().unwrap().to_owned();
    *room = serde_json::Value::String(format!(
        "{}{}",
        html,
        html.replace("<a href", "<a aria-disabled=true href")
    ));
    let c = LearnUsClient::builder().replay(&serde_json::to_vec(&raw).unwrap())?;
    c.courses(Default::default())?;
    let items = c.classroom("8")?.items;
    assert_eq!(items.len(), 1);
    assert!(items[0].restricted);
    assert_eq!(
        c.detail("8:a:80", Default::default()).err(),
        Some(Fault::Restricted)
    );
    assert_eq!(c.metadata("8:a:80", None).err(), Some(Fault::Restricted));
    Ok(())
}

#[test]
fn colliding_announcements_cannot_overwrite_a_restriction() -> Result<()> {
    let mut raw: serde_json::Value = serde_json::from_slice(FIXTURE).unwrap();
    let routes = &mut raw["pages"];
    routes["/course/view.php?id=8"] = r#"<a href="/mod/ubboard/view.php?id=1">Announcements</a><a href="/mod/ubboard/view.php?id=2">Notices</a>"#.into();
    for (module, attr) in [(1, "aria-disabled='true'"), (2, "")] {
        routes[format!("/mod/ubboard/view.php?id={module}")] =
            format!("<ul class='article-list'><li class='article-list-item'><a {attr} href='article.php?id={module}&amp;bwid=10'>Notice</a></li></ul>").into();
    }
    let c = LearnUsClient::builder().replay(&serde_json::to_vec(&raw).unwrap())?;
    c.courses(Default::default())?;
    let plan = c.classroom("8")?;
    assert_eq!(plan.items.len(), 1);
    assert!(plan.items[0].restricted);
    assert_eq!(plan.warning, Some(Fault::Partial));
    assert_eq!(
        c.detail("8:n:10", Default::default()).err(),
        Some(Fault::Restricted)
    );
    Ok(())
}
