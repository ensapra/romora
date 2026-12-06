//! What the verification found, one row per check, printed and written as Markdown for the
//! pull request's check summary and the daily issue.

use std::fmt::Write as _;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    /// Worth a look, but not proof the entry is broken (e.g. a game that crashed on a test
    /// machine without a GPU).
    Warn,
    /// The entry does not work as written: the pull request can't merge.
    Fail,
}

impl Status {
    fn label(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Warn => "warn",
            Status::Fail => "FAIL",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Status::Ok => "✅",
            Status::Warn => "⚠️",
            Status::Fail => "❌",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Row {
    pub entry: String,
    pub platform: String,
    pub check: &'static str,
    pub status: Status,
    pub detail: String,
}

#[derive(Debug, Default)]
pub struct Report {
    rows: Vec<Row>,
}

impl Report {
    pub fn add(&mut self, entry: &str, platform: &str, check: &'static str, status: Status, detail: impl Into<String>) {
        let row = Row { entry: entry.into(), platform: platform.into(), check, status, detail: detail.into() };
        println!("{:4} {:22} {:15} {:8} {}", row.status.label(), row.entry, row.platform, row.check, row.detail);
        self.rows.push(row);
    }

    pub fn count(&self, status: Status) -> usize {
        self.rows.iter().filter(|r| r.status == status).count()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// Problems first, then a collapsed list of everything that passed.
    pub fn markdown(&self, host: &str) -> String {
        let (fails, warns) = (self.count(Status::Fail), self.count(Status::Warn));
        let mut out = format!("### Catalog verification on {host}\n\n");
        if self.rows.is_empty() {
            out.push_str("No catalog entry to verify on this system.\n");
            return out;
        }
        let _ = writeln!(out, "{} checks passed, {warns} warnings, {fails} failures.\n", self.count(Status::Ok));
        let table = |out: &mut String, rows: &mut dyn Iterator<Item = &Row>| {
            out.push_str("| | Entry | Platform | Check | Details |\n| --- | --- | --- | --- | --- |\n");
            for r in rows {
                let detail = r.detail.replace('|', "\\|").replace('\n', " ");
                let _ = writeln!(out, "| {} | {} | {} | {} | {detail} |", r.status.icon(), r.entry, r.platform, r.check);
            }
        };
        if fails + warns > 0 {
            table(&mut out, &mut self.rows.iter().filter(|r| r.status != Status::Ok));
            out.push('\n');
        }
        if fails > 0 {
            out.push_str("See [How entries are verified](https://github.com/ensapra/romora/blob/main/docs/catalog-format.md#how-entries-are-verified) for what each check means and how to fix it.\n\n");
        }
        out.push_str("<details><summary>Every check</summary>\n\n");
        table(&mut out, &mut self.rows.iter());
        out.push_str("\n</details>\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_lists_problems_before_everything_else() {
        let mut r = Report::default();
        r.add("ares", "linux-x86_64", "program", Status::Ok, "ares");
        r.add("mgba", "windows-x86_64", "release", Status::Fail, "no file | matches");
        let md = r.markdown("Linux");
        assert!(md.contains("1 checks passed, 0 warnings, 1 failures"));
        let problem = md.find("| ❌ | mgba").unwrap();
        assert!(problem < md.find("<details>").unwrap());
        assert!(md.contains("no file \\| matches"), "pipes are escaped");
    }
}
