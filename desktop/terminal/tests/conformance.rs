//! Lot L-15b: Inquiry's terminal emulation against esctest2, a standard conformance suite
//! (`docs/terminal.md`). The suite runs in a real pane, as a shell would: Inquiry's reading
//! thread, alacritty's engine, and the answers the pane writes back (cursor position, size,
//! modes, colors, and DECRQCRA, through which the suite reads each cell back). It reports every
//! test; the test passes when the failures are exactly those of
//! `conformance/expected-failures.txt`, each with its reason: a new failure fails it, and so does
//! a listed test that passes, so that the list stays true.
//!
//! The suite is not in this repository: `just esctest` downloads it at the commit of
//! `conformance/esctest.pin`. Without it the test says so and passes, unless
//! `INQUIRY_ESCTEST_REQUIRE=1` (the CI). `INQUIRY_ESCTEST` points at another copy.

// In a test module: the helpers may unwrap like the tests (clippy.toml).
#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use iced::futures::channel::mpsc;
    use terminal::pane::{GridSize, Launch, Note, Pane};

    /// The whole run, well under the CI's limit for one test (five minutes).
    const RUN_LIMIT: Duration = Duration::from_secs(270);

    fn here() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/conformance")
    }

    fn required() -> bool {
        std::env::var_os("INQUIRY_ESCTEST_REQUIRE").is_some_and(|v| v == "1")
    }

    /// The pinned revision of the suite.
    fn revision() -> String {
        let pin = std::fs::read_to_string(here().join("esctest.pin")).unwrap();
        pin.lines()
            .find(|l| !l.starts_with('#') && !l.trim().is_empty())
            .and_then(|l| l.split_whitespace().next())
            .unwrap()
            .to_owned()
    }

    /// Where the suite is: `INQUIRY_ESCTEST`, else where `just esctest` puts it.
    fn suite() -> Option<PathBuf> {
        let dir = match std::env::var_os("INQUIRY_ESCTEST") {
            Some(dir) => PathBuf::from(dir),
            None => {
                let cache = std::env::var_os("XDG_CACHE_HOME")
                    .map(PathBuf::from)
                    .or_else(|| {
                        std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache"))
                    })?;
                cache.join("sherlockos/esctest2").join(revision())
            }
        };
        dir.join("esctest/esctest.py").is_file().then_some(dir)
    }

    /// The failures the suite is expected to report, each with its reason: `## reason` heads the
    /// names that follow it.
    fn expected_failures() -> BTreeMap<String, String> {
        let text = std::fs::read_to_string(here().join("expected-failures.txt")).unwrap();
        let mut reason = None;
        let mut expected = BTreeMap::new();
        for line in text.lines().map(str::trim) {
            if let Some(why) = line.strip_prefix("## ") {
                reason = Some(why.to_owned());
            } else if !line.is_empty() && !line.starts_with('#') {
                let why = reason
                    .clone()
                    .unwrap_or_else(|| panic!("{line} is listed without a reason"));
                assert!(
                    expected.insert(line.to_owned(), why).is_none(),
                    "{line} is listed twice"
                );
            }
        }
        expected
    }

    /// What the suite's log says of each test.
    #[derive(Debug, Default)]
    struct Report {
        passed: BTreeSet<String>,
        /// xterm's own known bugs, and tests of a feature below the VT level asked for: the suite
        /// counts them apart.
        set_aside: BTreeSet<String>,
        failed: BTreeMap<String, String>,
        summary: Option<String>,
    }

    fn read_log(log: &str) -> Report {
        let mut report = Report::default();
        let mut current: Option<String> = None;
        let mut failing: Option<String> = None;
        for line in log.lines() {
            if let Some(name) = line.strip_prefix("Run test: ") {
                current = Some(name.to_owned());
                failing = None;
            } else if line.starts_with("*** ") && line.ends_with(" ***") {
                report.summary = Some(line.to_owned());
                failing = None;
            } else if let Some(name) = &current {
                if line == "Passed." {
                    report.passed.insert(name.clone());
                } else if line.starts_with("Fails as expected")
                    || line.starts_with("Skipped because")
                {
                    report.set_aside.insert(name.clone());
                } else if line.starts_with("*** TEST ") && line.ends_with(" FAILED:") {
                    report.failed.insert(name.clone(), String::new());
                    failing = Some(name.clone());
                } else if let Some(failing) = &failing
                    && let Some(detail) = report.failed.get_mut(failing)
                {
                    detail.push_str(line);
                    detail.push('\n');
                }
            }
        }
        report
    }

    /// The suite in a real pane of 80 × 25 cells; its log.
    fn run(suite: &Path, log: &Path) -> String {
        let (sender, mut receiver) = mpsc::unbounded();
        let launch = Launch {
            command: [
                "python3",
                // No environment, no user site, no bytecode written into the suite's folder.
                "-E",
                "-s",
                "-B",
                &suite.join("esctest/esctest.py").to_string_lossy(),
                "--expected-terminal=xterm",
                // Empty and blank cells both sum as a space, as xterm since patch 334.
                "--xterm-checksum=334",
                "--max-vt-level=5",
                "--no-print-logs",
                "--timeout=1",
                &format!("--logfile={}", log.display()),
            ]
            .map(String::from)
            .to_vec(),
            directory: Some(std::env::temp_dir()),
            inside: None,
            read_back: true,
        };
        let size = GridSize {
            columns: 80,
            lines: 25,
        };
        let pane = Pane::spawn(1, &launch, size, (8.0, 18.0), sender).unwrap();
        let deadline = Instant::now() + RUN_LIMIT;
        let mut code = None;
        while Instant::now() < deadline {
            match receiver.try_recv() {
                Ok((_, Note::Exited(status))) => {
                    code = Some(status);
                    break;
                }
                Ok((_, Note::Wakeup)) => pane.woken(),
                Ok(_) => {}
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        }
        drop(pane);
        let text = std::fs::read_to_string(log).unwrap_or_default();
        assert!(
            code.is_some(),
            "the suite did not end within {RUN_LIMIT:?}; its log so far:\n{}",
            tail(&text)
        );
        text
    }

    fn tail(text: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        lines[lines.len().saturating_sub(40)..].join("\n")
    }

    #[test]
    fn inquiry_passes_esctest_but_for_its_listed_failures() {
        let expected = expected_failures();
        let Some(suite) = suite() else {
            assert!(
                !required(),
                "INQUIRY_ESCTEST_REQUIRE=1 but esctest2 is missing: run `just esctest`"
            );
            eprintln!(
                "esctest2 is missing: `just esctest` downloads it; the conformance run is skipped"
            );
            return;
        };
        let dir = std::env::temp_dir().join(format!("inquiry-esctest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = run(&suite, &dir.join("esctest.log"));
        let _ = std::fs::remove_dir_all(&dir);
        let report = read_log(&log);
        let summary = report.summary.clone().unwrap_or_default();
        eprintln!(
            "esctest2: {} passed, {} set aside, {} failed ({} expected); the suite says: {summary}",
            report.passed.len(),
            report.set_aside.len(),
            report.failed.len(),
            expected.len(),
        );
        // The suite ran whole: it ends with its count, and it has hundreds of tests.
        assert!(
            !summary.is_empty(),
            "the suite did not finish:\n{}",
            tail(&log)
        );
        let ran = report.passed.len() + report.set_aside.len() + report.failed.len();
        assert!(ran > 500, "only {ran} tests ran:\n{}", tail(&log));

        let new: Vec<_> = report
            .failed
            .iter()
            .filter(|(name, _)| !expected.contains_key(*name))
            .collect();
        let fixed: Vec<_> = expected
            .keys()
            .filter(|name| !report.failed.contains_key(*name))
            .collect();
        let mut problems = String::new();
        for (name, detail) in &new {
            problems.push_str(&format!("new failure: {name}\n{detail}\n"));
        }
        for name in &fixed {
            problems.push_str(&format!(
                "listed as failing, but did not fail: {name} (remove it from expected-failures.txt)\n"
            ));
        }
        assert!(problems.is_empty(), "{problems}");
    }

    #[test]
    fn the_log_is_read_test_by_test() {
        let log = "Run test: A.test_one\nPassed.\n\nRun test: A.test_two\n*** TEST A.test_two FAILED:\n\
                   Traceback\n  boom\n\nRun test: B.test_three\nFails as expected: xterm bug\n\
                   Run test: B.test_four\nSkipped because terminal lacks requisite capability: 5\n\
                   *** 1 test passed, 1 known bug, 1 TEST FAILED ***\n";
        let report = read_log(log);
        assert_eq!(report.passed, BTreeSet::from(["A.test_one".to_owned()]));
        assert_eq!(report.set_aside.len(), 2);
        assert_eq!(report.failed["A.test_two"], "Traceback\n  boom\n\n");
        assert!(report.summary.is_some());
    }

    #[test]
    fn every_expected_failure_has_its_reason() {
        for (name, reason) in expected_failures() {
            assert!(name.contains(".test_"), "{name} is not a test's name");
            assert!(!reason.trim().is_empty(), "{name}");
        }
    }
}
