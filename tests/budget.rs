//! The kernel's promise is its size. This test fails when `src/` outgrows 2,000 lines of code.
//! A line of code is a line that is neither blank nor only a comment, in files formatted by `cargo fmt`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

/// Every file of the kernel with its lines of code, in alphabetical order.
fn kernel() -> Vec<(String, usize)> {
    let mut files: Vec<(String, usize)> = vec![];
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        let code = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")).count();
        files.push((path.file_name().unwrap().to_string_lossy().into_owned(), code));
    }
    files.sort();
    files
}

/// 1669 as "1,669".
fn commas(n: usize) -> String {
    if n < 1000 { n.to_string() } else { format!("{},{:03}", n / 1000, n % 1000) }
}

#[test]
fn kernel_fits_in_two_thousand_lines() {
    let files = kernel();
    let total: usize = files.iter().map(|f| f.1).sum();
    for (name, code) in &files {
        println!("{code:6}  {name}");
    }
    println!("{total:6}  total");
    assert!(total <= 2000, "the kernel is {total} lines of code; its budget is 2,000");
}

/// The README states the size of the kernel and of each file. It has to be the size they are.
#[test]
fn readme_states_the_real_counts() {
    let readme = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md")).unwrap();
    let files = kernel();
    for (name, code) in &files {
        let row = format!("| [`{name}`](src/{name}) | {code} |");
        assert!(readme.contains(&row), "the README's table should have the row {row:?}");
    }
    let total = commas(files.iter().map(|f| f.1).sum());
    for claim in [format!("in {total} lines of readable Rust"), format!("| | **{total}** |"), format!("kernel-{}_lines", total.replace(',', "%2C"))] {
        assert!(readme.contains(&claim), "the README should say {claim:?}");
    }
}
