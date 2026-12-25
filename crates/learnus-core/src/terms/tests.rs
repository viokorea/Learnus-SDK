use super::*;
use crate::{
    mock::{Response, Server},
    parser::dashboard,
    transport::jar,
};

#[test]
fn four_periods_and_only_explicit_non_calendar_folders() {
    for (code, label, key) in [
        ("10", "1학기", "1"),
        ("11", "여름계절수업", "Summer"),
        ("20", "2학기", "2"),
        ("21", "겨울계절수업", "Winter"),
    ] {
        assert_eq!(school_term("2024", code), Some(format!("2024-{key}")));
        assert_eq!(school_term("2024", label), Some(format!("2024-{key}")));
    }
    let order = [
        "기타",
        "비교과",
        "2024-1",
        "2024-Summer",
        "2024-2",
        "2024-Winter",
        "2025-1",
    ];
    assert!(order.windows(2).all(|w| rank(w[0]) < rank(w[1])));
    for bad in [
        "",
        "?",
        "기타/",
        "2026-21",
        "20aa-2",
        "2026-1/..",
        "비교과\\..",
        "2099-Winter ",
    ] {
        assert!(!valid(bad));
    }
}

#[test]
fn authenticated_empty_home_can_still_find_old_classes() {
    let mut list = dashboard("<a href='/local/ubion/user/index.php'>과거강좌조회</a>").unwrap();
    let row = "<tr><td>2025</td><td>1학기</td><td><a class='coursefullname' href='/course/view.php?id=8&amp;token=secret'>같은 이름</a></td></tr>";
    let other = row.replace("id=8", "id=9");
    let foreign = row.replace("/course/view", "https://example.org/course/view");
    let malformed = row.replace("2025", "../");
    let table = format!(
        "<table class='table-coursemos'><tbody>{row}{row}{other}{foreign}{malformed}</tbody></table>"
    );
    assert_eq!(merge(&table, &mut list), Err(Fault::Partial));
    assert_eq!(list.len(), 2);
    assert_eq!(
        list[0].url.as_str(),
        "https://ys.learnus.org/course/view.php?id=8"
    );
    assert!(!serde_json::to_string(&list).unwrap().contains("secret"));
    let conflict = row.replace("2025", "2026");
    assert_eq!(
        merge(
            &format!("<table class='table-coursemos'>{row}{conflict}</table>"),
            &mut list
        ),
        Err(Fault::Partial)
    );
    assert_eq!(list[0].semester, OTHER);
}

#[test]
fn empty_history_is_distinct_from_incomplete_or_expired_history() {
    let mut list = Vec::new();
    assert_eq!(
        merge(
            "<table class='table-coursemos'><tr><td colspan=3>참여중인 강좌가 없습니다.</td></tr></table>",
            &mut list
        ),
        Ok(())
    );
    let home = dashboard("<div class='course-box'><a class='course-link' href='/course/view.php?id=41'></a><div class='course-title'>강의</div></div>").unwrap();
    for (body, expected) in [
        ("unexpected", Fault::Parse),
        ("<a class='btn-sso'></a>", Fault::Auth),
    ] {
        let server = Server::run(move |_| Response::new(200, body));
        let mut session = Session::new(jar()).unwrap();
        session.test_origin = Some(server.base.clone());
        let ctrl = Control::default();
        let result = session.with_history(home.clone(), &ctrl);
        if expected == Fault::Auth {
            assert_eq!(result.err(), Some(expected))
        } else {
            let (rows, issue) = result.unwrap();
            assert_eq!(issue, Some(expected));
            assert_eq!(rows[0].semester, OTHER);
        }
        ctrl.cancel();
        assert_eq!(
            session.with_history(home.clone(), &ctrl).err(),
            Some(Fault::Cancelled)
        );
    }
}
