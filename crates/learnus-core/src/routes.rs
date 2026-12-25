//! Exact read-only route families. Validation is repeated after redirects.
use crate::{Fault, Result};
use reqwest::Url;

pub(crate) fn read_route(url: &Url) -> Result<()> {
    let path = url.path();
    let ok = match path {
        "/" => url.query().is_none(),
        "/local/ubion/user/index.php" => url.query() == Some("year=all&semester=all"),
        "/course/view.php"
        | "/mod/assign/view.php"
        | "/mod/resource/view.php"
        | "/mod/ubfile/view.php"
        | "/mod/ubboard/view.php"
        | "/mod/ubboard/article.php"
        | "/mod/vod/view.php"
        | "/mod/vod/viewer.php" => {
            let mut seen = std::collections::HashSet::new();
            url.query_pairs().all(|(k, v)| {
                matches!(
                    k.as_ref(),
                    "id" | "bwid" | "page" | "articleid" | "idx" | "no" | "boardid"
                ) && seen.insert(k)
                    && (1..=20).contains(&v.len())
                    && v.bytes().all(|b| b.is_ascii_digit())
            }) && seen.contains("id")
        }
        "/mod/ubboard/download.php" | "/mod/ubfile/download.php" | "/pluginfile.php" => true,
        _ => path.starts_with("/pluginfile.php/"),
    };
    if ok { Ok(()) } else { Err(Fault::Restricted) }
}
