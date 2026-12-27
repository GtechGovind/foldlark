//! Compares a log with the lines a story promised. See `.context/logging.md`.

/// Finds the ```log block of `story`, such as "M1-05", in the text of a story file.
pub fn proof_of<'a>(story: &str, file: &'a str) -> Option<&'a str> {
    let after = file.split(&format!("## {story} ")).nth(1)?;
    let own = after.split("\n## ").next()?;
    own.split("```log\n").nth(1)?.split("```").next()
}

/// Checks the latest run in `log` against `proof`. The error names the first line that does not match.
pub fn check(proof: &str, log: &str) -> Result<(), String> {
    let wanted: Vec<Wanted> = proof.lines().filter(|line| !line.trim().is_empty()).map(Wanted::parse).collect();
    let first = wanted.iter().find(|line| line.rule == Rule::Must).ok_or("the story has no log lines")?;
    let lines: Vec<&str> = log.lines().collect();
    let start = lines
        .iter()
        .rposition(|line| text(line, "event") == Some(first.event))
        .ok_or_else(|| format!("missing: {}", first.event))?;

    let mut next = start;
    let mut jobs: Vec<(&str, &str)> = Vec::new();
    for want in wanted.iter().filter(|line| line.rule != Rule::MustNot) {
        let base = base_of(want.event);
        let job = jobs.iter().find(|(name, _)| *name == base).map(|(_, job)| *job);
        let found = (next..lines.len()).find(|&index| {
            text(lines[index], "event") == Some(want.event) && (job.is_none() || field(lines[index], "job") == job)
        });
        let Some(index) = found else {
            if want.rule == Rule::May {
                continue;
            }
            return Err(format!("missing: {}", want.event));
        };
        want.check_limits(lines[index])?;
        if let (None, Some(job)) = (job, field(lines[index], "job")) {
            jobs.push((base, job));
        }
        next = index + 1;
    }
    for never in wanted.iter().filter(|line| line.rule == Rule::MustNot) {
        if lines[start..].iter().any(|line| text(line, "event") == Some(never.event)) {
            return Err(format!("must not appear: {}", never.event));
        }
    }
    Ok(())
}

#[derive(PartialEq)]
enum Rule {
    Must,
    May,
    MustNot,
}

struct Wanted<'a> {
    rule: Rule,
    event: &'a str,
    limits: Vec<&'a str>,
}

impl<'a> Wanted<'a> {
    fn parse(line: &'a str) -> Self {
        let line = line.trim();
        let (rule, line) = match line.as_bytes()[0] {
            b'!' => (Rule::MustNot, &line[1..]),
            b'?' => (Rule::May, &line[1..]),
            _ => (Rule::Must, line),
        };
        let mut words = line.split_whitespace();
        Self { rule, event: words.next().unwrap_or_default(), limits: words.collect() }
    }

    fn check_limits(&self, line: &str) -> Result<(), String> {
        for limit in &self.limits {
            let (name, number, most) = if let Some((name, number)) = limit.split_once("<=") {
                (name, number, true)
            } else if let Some((name, number)) = limit.split_once(">=") {
                (name, number, false)
            } else {
                return Err(format!("cannot read this limit: {limit}"));
            };
            let limit_value: u64 = number.parse().map_err(|_| format!("cannot read this limit: {limit}"))?;
            let value: Option<u64> = field(line, name).and_then(|value| value.parse().ok());
            if !value.is_some_and(|value| if most { value <= limit_value } else { value >= limit_value }) {
                let shown = value.map_or("nothing".to_owned(), |value| value.to_string());
                return Err(format!("{}: wanted {limit}, got {shown}", self.event));
            }
        }
        Ok(())
    }
}

/// `folder.open` for `folder.open.done`.
fn base_of(event: &str) -> &str {
    event.rsplit_once('.').map_or(event, |(base, _)| base)
}

/// The raw value of a field. Our log lines never hold quotes or commas inside a value.
fn field<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let rest = line.split_once(&format!("\"{name}\":"))?.1;
    rest.split([',', '}']).next()
}

fn text<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    field(line, name).map(|value| value.trim_matches('"'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROOF: &str = "folder.open.start\nfolder.open.first_rows ms<=30\nfolder.open.done\n!folder.open.failed\n";

    fn line(event: &str, job: u32, ms: u32) -> String {
        format!("{{\"time\":\"t\",\"level\":\"info\",\"event\":\"{event}\",\"job\":{job},\"ms\":{ms}}}\n")
    }

    #[test]
    fn a_good_log_passes_even_with_other_jobs_between() {
        let log = line("folder.open.start", 1, 0)
            + &line("folder.open.first_rows", 1, 20)
            + &line("drives.list.done", 2, 5)
            + &line("folder.open.done", 1, 40);
        assert_eq!(check(PROOF, &log), Ok(()));
    }

    #[test]
    fn the_first_wrong_line_is_named() {
        let start = line("folder.open.start", 1, 0);
        assert_eq!(check(PROOF, ""), Err("missing: folder.open.start".into()));
        assert_eq!(check(PROOF, &start), Err("missing: folder.open.first_rows".into()));
        let slow = start.clone() + &line("folder.open.first_rows", 1, 31);
        assert_eq!(check(PROOF, &slow), Err("folder.open.first_rows: wanted ms<=30, got 31".into()));
    }

    #[test]
    fn an_ending_of_another_job_does_not_count() {
        let log =
            line("folder.open.start", 1, 0) + &line("folder.open.first_rows", 1, 1) + &line("folder.open.done", 9, 1);
        assert_eq!(check(PROOF, &log), Err("missing: folder.open.done".into()));
    }

    #[test]
    fn a_forbidden_line_fails() {
        let log = line("folder.open.start", 1, 0)
            + &line("folder.open.first_rows", 1, 1)
            + &line("folder.open.done", 1, 1)
            + &line("folder.open.failed", 2, 1);
        assert_eq!(check(PROOF, &log), Err("must not appear: folder.open.failed".into()));
    }

    #[test]
    fn the_proof_comes_from_the_right_story() {
        let file = "## M1-01 A\n```log\na.start\n```\n## M1-02 B\nno log\n## M1-03 C\n```log\nc.start\n```\n";
        assert_eq!(proof_of("M1-01", file), Some("a.start\n"));
        assert_eq!(proof_of("M1-02", file), None);
        assert_eq!(proof_of("M1-03", file), Some("c.start\n"));
    }
}
