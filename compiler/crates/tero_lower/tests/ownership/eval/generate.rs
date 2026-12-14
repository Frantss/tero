use super::*;

const PRELUDE: &str = r#"
type P = { x: Int, y: Int };
type W = { inner: P };
type Nest = { item: W };
fn id(p: P) -> P { return p; }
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
            "fn sample() -> Int {{\n{body}let changed = P {{ ...{base}, x: {}i }};\nreturn changed.x + {other}.x * 3i;\n}}",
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
                "\"piece {n}\"",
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
  let direct = hop0(seed, seed, seed, {initial}, [1i], 0i);
  return launch(seed) + seed.x + direct;
}}
fn launch(seed: P) -> Int {{
  return hop0({}, {}, seed, {initial}, [1i], 0i);
}}\n",
            self.point(),
            self.point(),
            self.point()
        );
        for i in 0..count {
            let offset = self.int();
            let (first, second) = if self.next(2) == 0 {
                ("left", "P { ...right, x: next }")
            } else {
                ("P { ...left, x: next }", "right")
            };
            let target = (i + 1) % count;
            source += &format!("fn hop{i}(left: P, right: P, seed: P, piece: {ty}, items: Array<Int>, n: Int) -> Int {{
  let size = {size};\n  let next = n + {offset}i + size;
  return match n >= {limit}i {{
    true => left.x + 3i * right.x + seed.x + next + Array.length(items),
    false => hop{target}({first}, {second}, seed, {fresh}, [...items, n], n + 1i),
  }};
}}\n");
        }
        source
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
    let changed = P {{ ...a, x: {}i }};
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
        match self.next(8) {
            0 | 1 => self.aliases(),
            2 => self.collections(),
            3 | 4 => self.loops(),
            5 => self.handling(),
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

fn cases(start: u64, n: u64) {
    if let Ok(seed) = std::env::var("TERO_OWNERSHIP_SEED") {
        check(seed.parse().unwrap());
    } else {
        for i in start..start + n {
            check(i);
        }
    }
}

#[test]
fn generated_programs() {
    cases(0, 2048);
}

#[test]
#[ignore]
fn extended_programs() {
    cases(2048, 32768);
}
