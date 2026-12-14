use tero_conformance::{Suite, conformance_root, reference_root};

fn floor_of(level: &str) -> usize {
    let text = std::fs::read_to_string(conformance_root().join("floors.txt")).expect("floors");
    text.lines()
        .find_map(|line| line.strip_prefix(level)?.trim().parse().ok())
        .unwrap_or_else(|| panic!("no floor for {level}"))
}

#[test]
fn depth_floors_hold() {
    let suite = Suite::load(&reference_root(), &conformance_root()).expect("suite loads");
    let (reports, outcomes) = suite.report();
    let (by_chapter, _) = suite.depth_report(&outcomes);
    let sum = |pick: fn(&tero_conformance::DepthRow) -> usize| by_chapter.iter().map(pick).sum();
    let passed: usize = reports.iter().map(|report| report.passed).sum();
    let levels: [(&str, usize); 4] = [
        ("pass", passed),
        ("checks", sum(|row| row.checks)),
        ("lowers", sum(|row| row.lowers)),
        ("validates", sum(|row| row.validates)),
    ];
    for (level, reached) in levels {
        assert!(
            reached >= floor_of(level),
            "{level} reaches {reached}, below the floor {}",
            floor_of(level)
        );
    }
}
