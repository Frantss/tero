use super::generate::{Seed, compile, root};
use super::*;

#[test]
fn copying_and_compacting_a_diamond_keeps_one_cell_per_level() {
    let mut stack = Stack::default();
    let outside = stack.alloc(Kind::Record, vec![Value::Num(7)]);
    let mark = stack.mark();
    let mut tree = stack.alloc(Kind::Variant(0), vec![outside.clone()]);
    for depth in 1..=40 {
        tree = stack.alloc(Kind::Record, vec![tree.clone(), tree]);
        stack.return_value(mark, &mut tree).unwrap();
        assert_eq!(stack.mark() - mark, depth + 1);
    }
    let before = stack.mark();
    let mut copy = stack.independent(&tree).unwrap();
    assert_eq!(stack.mark() - before, 42);
    for _ in 0..40 {
        let fields = &stack.cell(&copy).unwrap().fields;
        assert_eq!(fields[0], fields[1]);
        assert_ne!(copy, tree);
        copy = fields[0].clone();
        tree = stack.cell(&tree).unwrap().fields[0].clone();
    }
    assert_eq!(stack.cell(&tree).unwrap().fields[0], outside);
    let leaf = &stack.cell(&copy).unwrap().fields[0];
    assert_ne!(*leaf, outside);
    assert_eq!(stack.cell(leaf).unwrap().fields, [Value::Num(7)]);
}

#[test]
fn generated_shared_tail_graphs() {
    let mut seed = Seed(18);
    for (decl, fields, build, pattern, read) in [
        (
            "type Pair = { a: Tree, b: Tree };",
            "pair: Pair",
            "pair: Pair { a: p, b: p }",
            "pair",
            "match side { true => pair.a, false => pair.b }",
        ),
        (
            "",
            "a: Tree, b: Tree",
            "a: p, b: p",
            "a, b",
            "match side { true => a, false => b }",
        ),
        (
            "",
            "items: Array<Tree>",
            "items: [p, p]",
            "items",
            "match items { [a, b] => match side { true => a, false => b }, _ => Tree.Leaf { value: 0i } }",
        ),
        (
            "fn capture(a: Tree, b: Tree) -> (Bool) => Tree { return (side) => match side { true => a, false => b }; }",
            "pick: (Bool) => Tree",
            "pick: capture(p, p)",
            "pick",
            "pick(side)",
        ),
    ] {
        for depth in [1, 2 + seed.next(6), 8 + seed.next(12), 40] {
            let value = 1 + seed.next(99);
            let source = format!(
                "{decl}
type Tree = | Leaf {{ value: Int }} | Branch {{ {fields} }};
fn build(p: Tree, n: Int) -> Tree {{
  return match n >= {depth}i {{
    true => p,
    false => build(Tree.Branch {{ {build} }}, n + 1i),
  }};
}}
fn walk(p: Tree, side: Bool) -> Int {{
  return match p {{
    Tree.Leaf {{ value }} => value,
    Tree.Branch {{ {pattern} }} => walk({read}, side) + 1i,
  }};
}}
fn sample() -> Int {{
  let tree = build(Tree.Leaf {{ value: {value}i }}, 0i);
  return walk(tree, true) + walk(tree, false);
}}"
            );
            let program = compile(&source);
            let entry = root(&program, "sample");
            for reuse in [false, true] {
                assert_eq!(
                    run(&program, entry, reuse).unwrap(),
                    2 * (value + depth) as i64,
                    "{source}"
                );
            }
        }
    }
}
