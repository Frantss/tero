use super::*;

const PRELUDE: &str = r#"
type P = { x: Int, y: Int };
type W = { inner: P };
type Nest = { item: W };
fn id(p: P) -> P { return p; }
fn ids(items: Array<Int>) -> Array<Int> { return items; }
fn keep(p: P) -> () => P { return () => p; }
effect Store { read() -> P; }
handler holder(initial: P) -> Store {
  read() { return initial; }
}
needs Store
fn fetch() -> P { return Store.read(); }
type Broken = | Bad { code: Int };
"#;

pub(super) struct Seed(pub u64);

impl Seed {
    pub(super) fn next(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut n = self.0;
        n = (n ^ (n >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        n = (n ^ (n >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((n ^ (n >> 31)) % count as u64) as usize
    }

    fn int(&mut self) -> usize {
        1 + self.next(90)
    }

    fn point(&mut self) -> String {
        format!("P {{ x: {}i, y: {}i }}", self.int(), self.int())
    }

    fn aliases(&mut self) -> String {
        let mut body = format!("let a = {};\n", self.point());
        let mut prev = String::from("a");
        for i in 0..2 + self.next(7) {
            let expression = match self.next(7) {
                0 => format!("id({prev})"),
                1 => {
                    body += &format!("let f{i} = keep({prev});\n");
                    format!("f{i}()")
                }
                2 => {
                    body += &format!("let w{i} = Nest {{ item: W {{ inner: {prev} }} }};\n");
                    format!("w{i}.item.inner")
                }
                3 => format!(
                    "match {}i < {}i {{ true => {prev}, false => {} }}",
                    self.int(),
                    self.int(),
                    self.point()
                ),
                4 => format!(
                    "match [W {{ inner: {prev} }}] {{ [w] => w.inner, _ => {} }}",
                    self.point()
                ),
                5 => format!("with holder({prev}) {{ return fetch(); }}"),
                _ => {
                    body += &format!("let o{i} = Option.Some {{ value: {prev} }};\n");
                    format!(
                        "match o{i} {{ Option.Some {{ value }} => value, Option.None => {} }}",
                        self.point()
                    )
                }
            };
            body += &format!("let p{i} = {expression};\n");
            prev = format!("p{i}");
        }
        let (base, other) = if self.next(2) == 0 {
            ("a", prev.as_str())
        } else {
            (prev.as_str(), "a")
        };
        format!(
            "fn sample() -> Int {{\n{body}let changed = P {{ x: {}i, ...{base} }};\nreturn changed.x + {other}.x * 3i;\n}}",
            self.int() + 100
        )
    }

    pub(super) fn collections(&mut self) -> String {
        let mut body = format!(
            "let a0 = [{}i];\nlet s0 = #[{}i];\nlet m0 = #{{ 0i: {}i }};\n",
            self.int(),
            self.int(),
            self.int()
        );
        let mut terms = vec![];
        let len = 2 + self.next(6);
        for i in 1..=len {
            let base = self.next(i);
            let item = self.int();
            let next = match self.next(3) {
                0 => format!("[...a{base}, {item}i]"),
                1 => format!("[{item}i, ...a{base}]"),
                _ => format!("Array.concat(a{base}, [{item}i, {item}i])"),
            };
            let k = self.next(3);
            body += &format!(
                "let a{i} = {next};\nlet s{i} = Set.insert(s{}, {item}i);\nlet m{i} = Map.insert(m{}, {k}i, {item}i);\n",
                self.next(i),
                self.next(i)
            );
            body +=
                &format!("let len{i} = Array.length(a{i});\nlet text{i} = \"item {{len{i}}}\";\n");
            terms.push(format!(
                "String.length(text{i}) + Set.size(s{i}) + Map.size(m{i})"
            ));
        }
        body += &format!(
            "let found = match Map.get(m{}, 0i) {{ Option.Some {{ value }} => value, Option.None => 0i }};\n",
            self.next(len + 1)
        );
        format!(
            "fn sample() -> Int {{\n{body}return found + Array.length(a0) + Set.size(s0) + Map.size(m0) + {};\n}}",
            terms.join(" + ")
        )
    }

    pub(super) fn loops(&mut self) -> String {
        let mut source = String::new();
        let count = 1 + self.next(3);
        let limit = count + 1 + self.next(5);
        let (ty, initial, fresh, size) = match self.next(8) {
            0 => ("Array<Int>", "[2i]", "[n, next]", "Array.length(piece)"),
            1 => (
                "String",
                "\"start {seed.x}\"",
                [
                    "\"piece {n}\"",
                    "\"{piece}{n};\"",
                    "\"{piece}[{n}]{piece}\"",
                    "\"{piece}piece {n}\"",
                ][self.next(4)],
                "String.length(piece)",
            ),
            2 => (
                "Map<Int, Int>",
                "#{ 1i: seed.x }",
                "#{ n: next }",
                "Map.size(piece)",
            ),
            3 => ("Set<Int>", "#[ seed.x ]", "#[next]", "Set.size(piece)"),
            4 => (
                "() => P",
                "keep(seed)",
                "keep(P { x: n, y: next })",
                "piece().x",
            ),
            5 => (
                "Array<P>",
                "[seed]",
                "[...piece, P { x: n, y: next }]",
                "Array.length(piece)",
            ),
            6 => (
                "Array<String>",
                "[\"a\"]",
                "[...piece, \"item {n}\"]",
                "Array.length(piece)",
            ),
            _ => (
                "Nest",
                "Nest { item: W { inner: seed } }",
                "Nest { item: W { inner: P { x: next, y: n } } }",
                "piece.item.inner.x",
            ),
        };
        source += &format!(
            "fn sample() -> Int {{
  let seed = {};
  let direct = hop0(seed, seed, seed, {initial}, [1i], seed, keep(seed), 0i);
  return launch(seed) + seed.x + direct;
}}
fn launch(seed: P) -> Int {{
  return hop0({}, {}, seed, {initial}, [1i], seed, keep(seed), 0i);
}}\n",
            self.point(),
            self.point(),
            self.point()
        );
        for i in 0..count {
            let offset = self.int();
            let (first, second) = if self.next(2) == 0 {
                ("left", "P { x: next, ...right }")
            } else {
                ("P { x: next, ...left }", "right")
            };
            let target = (i + 1) % count;
            source += &format!("fn hop{i}(left: P, right: P, seed: P, piece: {ty}, items: Array<Int>, tag: P, held: () => P, n: Int) -> Int {{
  let size = {size};
  let probe = held();
  let next = n + {offset}i + size;
  return match n >= {limit}i {{
    true => left.x + 3i * right.x + seed.x + next + Array.length(items) + probe.x + tag.x,
    false => hop{target}({first}, {second}, seed, {fresh}, [...items, n], P {{ x: n, y: next }}, held, n + 1i),
  }};
}}\n");
        }
        source
    }

    pub(super) fn strings(&mut self) -> String {
        let mut body = format!(
            "let seed = {};\nlet s0 = \"start {{seed.x}}\";\n",
            self.point()
        );
        let len = 2 + self.next(5);
        let mut used = vec![false; len + 1];
        used[0] = true;
        for i in 1..=len {
            let fresh = (0..i).rev().find(|j| !used[*j]);
            let base = match fresh {
                Some(j) if i > 1 && self.next(3) != 0 => j,
                _ if i == 1 => 0,
                _ => self.next(i),
            };
            used[base] = true;
            let tail = match self.next(3) {
                0 => ";".to_string(),
                1 => format!("-{i}"),
                _ => "+".to_string(),
            };
            body += &format!("let s{i} = \"{{s{base}}}{tail}\";\n");
        }
        let mut terms = vec!["String.length(s0)".to_string()];
        for (j, taken) in used.iter().enumerate().skip(1) {
            if !taken || self.next(3) == 0 {
                terms.push(format!("String.length(s{j})"));
            }
        }
        format!(
            "fn sample() -> Int {{\n{body}return {};\n}}",
            terms.join(" + ")
        )
    }

    pub(super) fn reads(&mut self) -> String {
        let mut body = format!("let a0 = [{}i];\n", self.int());
        let len = 2 + self.next(5);
        for i in 1..=len {
            let (before, k) = (i - 1, self.int());
            body += &match self.next(3) {
                0 => format!(
                    "let n{i} = Array.length(a{before});\nlet a{i} = [...a{before}, n{i} + {k}i];\n"
                ),
                1 => format!("let a{i} = [...a{before}, Array.length(a{before}) + {k}i];\n"),
                _ => format!("let a{i} = [...a{before}, {k}i];\n"),
            };
        }
        format!("fn sample() -> Int {{\n{body}return Array.length(a{len});\n}}")
    }

    pub(super) fn aliased_reads(&mut self) -> String {
        format!(
            "fn sample() -> Int {{\nlet a0 = [{}i];\nlet v = ids(a0);\nlet a1 = [...a0, {}i];\nreturn Array.length(a1) + Array.length(v);\n}}",
            self.int(),
            self.int()
        )
    }

    pub(super) fn mappers(&mut self, fail: bool, handler: bool) -> String {
        let last = if fail {
            "fail Broken.Bad { code: n }"
        } else {
            "n"
        };
        let limit = 1 + self.next(6);
        let saved = match self.next(3) {
            0 => "let saved = [n, n];",
            1 => "let saved = [n];",
            _ => "let saved = [n, seed.x, n];",
        };
        let (needs, binding, point, caught) = if handler {
            (
                "needs Store\n",
                "let current = fetch();",
                "current",
                "with holder(seed) { return catch descend(0i, seed); }",
            )
        } else {
            ("", "", "seed", "catch descend(0i, seed)")
        };
        format!("{needs}fails Broken
fn descend(n: Int, seed: P) -> Int {{
  {saved}
  {binding}
  let nested = Nest {{ item: W {{ inner: P {{ x: n, y: {}i }} }} }};
  return match n >= {limit}i {{
    true => {last},
    false => try descend(n + 1i, seed) else (error) => match error {{
      Broken.Bad {{ code }} => Broken.Bad {{ code: code * 2i + {point}.x + nested.item.inner.y + Array.length(saved) }},
    }},
  }};
}}
fn sample() -> Int {{
  let seed = {};
  let result = {caught};
  return match result {{
    Result.Ok {{ value }} => value,
    Result.Err {{ error: Broken.Bad {{ code }} }} => code,
  }};
}}", self.int(), self.point())
    }

    pub(super) fn handling(&mut self) -> String {
        format!(
            "fn sample() -> Int {{
  let a = {};
  let before = a.x;
  let result = with holder(a) {{
    let changed = P {{ x: {}i, ...a }};
    let original = fetch();
    return original.x + changed.x;
  }};
  return result + before;
}}",
            self.point(),
            self.int() + 100
        )
    }

    fn generate(&mut self) -> String {
        match self.next(10) {
            0 | 1 => self.aliases(),
            2 => self.collections(),
            3 | 4 => self.loops(),
            5 => self.handling(),
            6 => self.reads(),
            8 | 9 => self.strings(),
            _ => {
                let fail = self.next(4) != 0;
                self.mappers(fail, self.0 & 4 != 0)
            }
        }
    }
}

pub(super) fn compile(body: &str) -> Program {
    super::super::project(&format!(
        "{PRELUDE}\n{body}\nfn main() -> ExitCode {{ return ExitCode.Failure {{ code: sample() }}; }}"
    ))
}

pub(super) fn root(p: &Program, name: &str) -> FunctionId {
    FunctionId(p.functions.iter().position(|f| f.name == name).unwrap() as u32)
}

fn check(seed: u64) {
    let source = Seed(seed).generate();
    let p = compile(&format!("// seed {seed}\n{source}"));
    let entry = root(&p, "sample");
    let expected = run(&p, entry, false);
    let actual = run(&p, entry, true);
    assert!(
        expected.is_ok() && expected.as_ref().ok() == actual.as_ref().ok(),
        "seed {seed}: {expected:?} vs {actual:?}\n{source}\n{}",
        print_program(&p)
    );
}

pub fn selected_seeds(start: u64, n: u64, selection: Option<&str>) -> Vec<u64> {
    match selection {
        None => (start..start + n).collect(),
        Some(list) => list
            .split(',')
            .filter_map(|seed| seed.trim().parse::<u64>().ok())
            .filter(|seed| (start..start + n).contains(seed))
            .collect(),
    }
}

pub fn environment_seeds(start: u64, n: u64) -> Vec<u64> {
    selected_seeds(start, n, std::env::var("TERO_SEEDS").ok().as_deref())
}

fn cases(start: u64, n: u64) {
    for seed in environment_seeds(start, n) {
        check(seed);
    }
}

#[test]
fn a_seed_selection_keeps_the_listed_seeds_inside_the_range_of_the_test() {
    assert_eq!(selected_seeds(10, 3, None), [10, 11, 12]);
    assert_eq!(selected_seeds(10, 3, Some("3, 11,12,13,x")), [11, 12]);
    assert!(selected_seeds(10, 3, Some("")).is_empty());
}

#[test]
fn generated_programs() {
    cases(0, 2048);
}

#[test]
#[ignore = "slow"]
fn extended_programs() {
    cases(2048, 32768);
}

#[test]
fn generated_programs_cover_the_shapes_that_recover_reuse() {
    let (mut concats, mut passes, mut hops) = (0, 0, 0);
    for seed in 0..512 {
        let p = compile(&Seed(seed).generate());
        let text = print_program(&p);
        concats +=
            usize::from(text.lines().any(|line| {
                line.contains("grow concat String") && line.ends_with("consumes true")
            }));
        let copies: Vec<usize> = p
            .functions
            .iter()
            .enumerate()
            .filter(|(_, f)| f.instance.source == "$copy" && f.name == "copy<Function>")
            .map(|(i, _)| i)
            .collect();
        let loops = text
            .split("\nfn ")
            .filter(|b| b.contains(" hop") && !b.contains("piece: () => P"));
        for block in loops {
            hops += 1;
            passes += usize::from(block.contains("owned_pass_through"));
            for id in &copies {
                assert!(
                    !block.contains(&format!("call f{id}(")),
                    "seed {seed}: a loop copies its callback\n{block}"
                );
            }
        }
    }
    for seed in 0..64 {
        let text = print_program(&compile(&Seed(seed).reads()));
        assert!(
            !text.contains("consumes false") && text.contains("consumes true"),
            "seed {seed}: a read that keeps nothing stopped a grow from consuming\n{text}"
        );
    }
    assert!(concats >= 20, "consuming string appends: {concats}");
    assert!(
        hops >= 100 && passes * 2 >= hops,
        "pass-through: {passes} of {hops}"
    );
}
