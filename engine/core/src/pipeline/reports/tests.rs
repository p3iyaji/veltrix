use super::*;

/// PHPUnit's JUnit: nested suites, assertions, a failure with a message and an error with
/// only text, and a skipped test.
const PHPUNIT: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<testsuites>
  <testsuite name="Unit" tests="4" assertions="10" errors="1" failures="1" skipped="1" time="1.250000">
    <testsuite name="Tests\Unit\OrderTest" file="tests/Unit/OrderTest.php" tests="4" time="1.250000">
      <testcase name="test_total" class="Tests\Unit\OrderTest" assertions="4" time="0.500000"/>
      <testcase name="test_tax" class="Tests\Unit\OrderTest" assertions="3" time="0.250000">
        <failure type="PHPUnit\Framework\ExpectationFailedException" message="Failed asserting that 19 matches expected 20.&#10;--- Expected">trace</failure>
      </testcase>
      <testcase name="test_db" class="Tests\Unit\OrderTest" assertions="3" time="0.500000">
        <error type="PDOException"><![CDATA[
SQLSTATE[HY000] [2002] Connection refused
#0 vendor/...]]></error>
      </testcase>
      <testcase name="test_later" class="Tests\Unit\OrderTest" assertions="0" time="0.000000"><skipped/></testcase>
    </testsuite>
  </testsuite>
</testsuites>"#;

#[test]
fn phpunit_junit() {
    let j = junit(PHPUNIT.as_bytes()).unwrap();
    assert_eq!(
        (j.tests, j.passed, j.failures, j.errors, j.skipped),
        (4, 1, 1, 1, 1)
    );
    assert_eq!(j.assertions, Some(10));
    assert_eq!(j.duration_ms, Some(1250));
    assert_eq!(j.failed.len(), 2);
    assert_eq!(j.failed[0].name, "test_tax");
    assert_eq!(j.failed[0].class.as_deref(), Some("Tests\\Unit\\OrderTest"));
    assert_eq!(
        j.failed[0].message.as_deref(),
        Some("Failed asserting that 19 matches expected 20.")
    );
    assert_eq!(
        (j.failed[1].kind, j.failed[1].message.as_deref()),
        ("error", Some("SQLSTATE[HY000] [2002] Connection refused"))
    );
    assert_eq!(
        j.text(),
        "1 passed · 2 failed · 1 skipped · 10 assertions · 1s"
    );
}

#[test]
fn jest_and_vitest_junit() {
    // jest-junit: the message is the failure's text, escaped.
    let jest = r#"<testsuites name="jest tests" tests="3" failures="1" errors="0" time="65.2">
  <testsuite name="orders" tests="3" failures="1" skipped="0" time="65.2">
    <testcase classname="orders total" name="orders total adds tax" time="0.01"></testcase>
    <testcase classname="orders total" name="orders total rounds" time="0.02">
      <failure>Error: expect(received).toBe(expected) &lt;20&gt;
    at Object.&lt;anonymous&gt;</failure>
    </testcase>
    <testcase classname="orders" name="lists" time="65.17"/>
  </testsuite>
</testsuites>"#;
    let j = junit(jest.as_bytes()).unwrap();
    assert_eq!((j.tests, j.passed, j.failures), (3, 2, 1));
    assert_eq!(
        j.failed[0].message.as_deref(),
        Some("Error: expect(received).toBe(expected) <20>")
    );
    assert_eq!(j.duration_ms, Some(65200));
    assert_eq!(j.text(), "2 passed · 1 failed · 1m05");
    // A single suite as the root, no case times: the suite's.
    let one = r#"<testsuite name="x" time="2.5"><testcase name="a"/><testcase name="b"><skipped message="later"/></testcase></testsuite>"#;
    let j = junit(one.as_bytes()).unwrap();
    assert_eq!(
        (j.tests, j.passed, j.skipped, j.duration_ms),
        (2, 1, 1, Some(2500))
    );
    assert_eq!(j.text(), "1 passed · 0 failed · 1 skipped · 2s");
}

#[test]
fn bad_junit_is_an_error() {
    for bad in [
        "",
        "not xml",
        "<html><body/></html>",
        "<testsuites><testcase name=\"a\">",
        "<!DOCTYPE lolz [<!ENTITY lol \"lol\">]><testsuites/>",
    ] {
        assert!(junit(bad.as_bytes()).is_err(), "{bad:?}");
    }
}

#[test]
fn coverage_formats() {
    let clover = r#"<?xml version="1.0" encoding="UTF-8"?>
<coverage generated="1734500000">
  <project timestamp="1734500000">
    <file name="app/Order.php"><metrics statements="10" coveredstatements="9"/></file>
    <metrics files="12" loc="900" ncloc="700" classes="10" methods="80" coveredmethods="70" conditionals="20" coveredconditionals="14" statements="1429" coveredstatements="1203" elements="1529" coveredelements="1287"/>
  </project>
</coverage>"#;
    let c = coverage(clover.as_bytes()).unwrap();
    assert_eq!(
        (c.format, c.lines_covered, c.lines_total),
        ("clover", 1203, 1429)
    );
    assert_eq!((c.branches_covered, c.branches_total), (Some(14), Some(20)));
    assert_eq!(c.text(), "Lines 84.2% (1,203 of 1,429) · branches 70.0%");

    let cobertura = r#"<?xml version="1.0" ?>
<!-- generated -->
<coverage lines-valid="200" lines-covered="150" line-rate="0.75" branches-valid="0" branches-covered="0" branch-rate="0" version="1">
  <packages/>
</coverage>"#;
    let c = coverage(cobertura.as_bytes()).unwrap();
    assert_eq!(
        (c.format, c.lines_covered, c.lines_total, c.branches_total),
        ("cobertura", 150, 200, None)
    );
    assert_eq!(c.text(), "Lines 75.0% (150 of 200)");
    let rates = r#"<coverage line-rate="0.8123" branch-rate="0.5"><packages/></coverage>"#;
    let c = coverage(rates.as_bytes()).unwrap();
    assert_eq!(
        (c.lines_percent(), c.branches_percent()),
        (Some(81.2), Some(50.0))
    );

    let lcov = "TN:\nSF:src/a.ts\nDA:1,1\nLF:10\nLH:8\nBRF:4\nBRH:2\nend_of_record\nSF:src/b.ts\nLF:5\nLH:5\nend_of_record\n";
    let c = coverage(lcov.as_bytes()).unwrap();
    assert_eq!((c.format, c.lines_covered, c.lines_total), ("lcov", 13, 15));
    assert_eq!((c.branches_covered, c.branches_total), (Some(2), Some(4)));

    for bad in ["", "hello", "<report/>", "<coverage><project/></coverage>"] {
        assert!(coverage(bad.as_bytes()).is_err(), "{bad:?}");
    }
}

#[test]
fn durations_and_numbers() {
    assert_eq!(duration_text(999), "0s");
    assert_eq!(duration_text(65_000), "1m05");
    assert_eq!(duration_text(3_720_000), "1h02m");
    assert_eq!(thousands(1_234_567), "1,234,567");
}

/// Found by the junit_report fuzz target: huge totals saturate instead of overflowing.
#[test]
fn huge_totals_saturate() {
    let x = r#"<testsuite><testcase name="a" time="1e300" assertions="18446744073709551615"/><testcase name="b" time="1e300" assertions="5"/></testsuite>"#;
    let j = junit(x.as_bytes()).unwrap();
    assert_eq!(j.tests, 2);
    let _ = j.text();

    let lcov = "SF:a\nLF:18446744073709551615\nLH:18446744073709551615\nBRF:18446744073709551615\nBRH:1\nend_of_record\nSF:b\nLF:5\nLH:5\nBRF:5\nBRH:5\nend_of_record\n";
    let c = coverage(lcov.as_bytes()).unwrap();
    assert_eq!(c.lines_total, u64::MAX);
    let _ = c.text();
}
