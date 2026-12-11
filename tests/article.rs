//! The article in `docs/` quotes the kernel. These tests keep it honest: every quoted excerpt must be in the source,
//! word for word (apart from line breaks and indentation), and the page that is published must be the one its
//! sources make.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

fn squeeze(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn excerpts_match_the_source() {
    let root = env!("CARGO_MANIFEST_DIR");
    let article = std::fs::read_to_string(format!("{root}/docs/src/post.html")).unwrap();
    let mut found = 0;
    for part in article.split("<pre class=\"code\" data-file=\"").skip(1) {
        let (file, rest) = part.split_once("\">").unwrap();
        let excerpt = rest.split_once("</pre>").unwrap().0;
        let plain = excerpt.replace("<span class=\"c\">", "").replace("</span>", "").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
        let source = std::fs::read_to_string(format!("{root}/src/{file}")).unwrap();
        // (an excerpt may skip over lines of the source; "<!--gap-->" marks where)
        for piece in plain.split("<!--gap-->") {
            assert!(squeeze(&source).contains(&squeeze(piece)), "an excerpt of {file} in the article is not in the source:\n{piece}");
        }
        found += 1;
    }
    assert!(found >= 8, "the article should quote the kernel; found {found} excerpts");
}

/// `docs/index.html` is made by `docs/build.sh` from `docs/src/`, and it is the file people read. It must not be
/// behind its sources: their text has to be in it, and so does the size of the kernel as it is now.
/// (The kernel inside the page is compiled code and is not compared; rebuilding the page rebuilds it.)
#[test]
fn built_page_is_current() {
    let root = env!("CARGO_MANIFEST_DIR");
    let read = |path: &str| std::fs::read_to_string(format!("{root}/{path}")).unwrap();
    let built = read("docs/index.html");
    let stale = "is not in docs/index.html: run docs/build.sh";
    for part in ["docs/src/post.css", "docs/src/post.js"] {
        assert!(built.contains(read(part).trim_end()), "{part} {stale}");
    }
    // the page itself, apart from its first lines (a note to whoever edits it) and the lines the build fills in
    let page = read("docs/src/post.html");
    let body = page.split_once("<html").unwrap().1;
    for line in body.lines().filter(|l| !["{{", "post.css", "post.js", "<!--kernel-->"].iter().any(|made| l.contains(made))) {
        assert!(built.contains(line), "this line of docs/src/post.html {stale}\n{line}");
    }
    let mut code = 0;
    for entry in std::fs::read_dir(format!("{root}/src")).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        code += text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).count();
    }
    let size = format!("{},{:03} lines of Rust", code / 1000, code % 1000);
    assert!(built.contains(&size) && !built.contains("{{"), "docs/index.html should say {size:?}: run docs/build.sh");
}
