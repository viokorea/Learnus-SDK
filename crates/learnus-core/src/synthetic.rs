//! Deterministic in-process responses. No fallback to sockets.
use crate::{Fault, Result};
use reqwest::{Method, ResponseBuilderExt, Url, blocking::Response};
macro_rules! page {
    ($name:literal) => {
        include_str!(concat!("../fixtures/synthetic/", $name, ".html"))
    };
}

pub(crate) fn response(method: &Method, url: &Url) -> Result<Response> {
    let mut builder = http::Response::builder().url(url.clone());
    let mut file = false;
    let body = match url
        .as_str()
        .strip_prefix("https://ys.learnus.org")
        .ok_or(Fault::Restricted)?
    {
        "/" => page!("home"),
        "/local/ubion/user/index.php?year=all&semester=all" => page!("history"),
        "/course/view.php?id=42" => page!("room"),
        "/course/view.php?id=7" => "<li class='section'></li>",
        "/course/view.php?id=99" => {
            "<li class='section'></li><a href='/mod/ubboard/view.php?id=55'>Q&amp;A</a>"
        }
        "/course/view.php?id=100" => "<a class='btn-sso'></a>",
        "/mod/ubboard/view.php?id=10" => page!("board"),
        "/mod/ubboard/view.php?id=10&page=2" => page!("board2"),
        "/mod/ubboard/view.php?id=11" => "<ul class='article-list'>No posts</ul>",
        "/mod/ubboard/view.php?id=12" => {
            "<table class='ubboard_table'><tr><td>1</td><td><a href='article.php?id=12&amp;bwid=31'>예시</a></td></tr></table>"
        }
        "/mod/ubboard/view.php?id=55" => return Err(Fault::Forbidden),
        "/mod/ubboard/article.php?id=10&bwid=31" => page!("notice"),
        "/mod/ubboard/article.php?id=10&bwid=30" | "/mod/ubboard/article.php?id=12&bwid=31" => {
            "<div class='ubboard_view'><div class='text_to_html'>Example</div></div>"
        }
        "/mod/assign/view.php?id=21" => page!("assignment"),
        "/mod/resource/view.php?id=20" => page!("resource"),
        "/mod/ubfile/view.php?id=23" => "<div data-download='false'>View only</div>",
        "/pluginfile.php/20/mod_resource/content/notes.txt"
        | "/mod/ubboard/download.php?id=40"
        | "/pluginfile.php/21/mod_assign/intro/guide.txt"
        | "/pluginfile.php/21/assignsubmission_file/submission_files/1/mine.txt" => {
            file = true;
            "Synthetic LearnUs file.\n"
        }
        _ => return Err(Fault::Missing),
    };
    if file {
        builder = builder
            .header("content-disposition", "attachment")
            .header("content-type", "text/plain");
    } else {
        builder = builder.header("content-type", "text/html");
    }
    builder
        .header("content-length", body.len())
        .body(if method == Method::HEAD { "" } else { body })
        .map(Response::from)
        .map_err(|_| Fault::Parse)
}
