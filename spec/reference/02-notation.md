# 2. Notation

Status: Approved.

## 2.1 Rule IDs

[notation.rule.id] **Approved.** Every rule has a stable ID in brackets, such as `[failures.try.marked]`. The first part names the chapter's area, the middle parts the topic, and the last part the rule. IDs never change when rules move. Diagnostics and conformance tests refer to rules by ID.

## 2.2 Wording

[notation.wording] **Approved.** Each rule says who it binds and what happens when it's broken:

| Wording | Meaning |
|---|---|
| "A program must ..." / "It's a compile error ..." | breaking it is a compile error |
| "An implementation must ..." | a duty of the compiler or runtime |
| "... is a defect" | the program stops at run time |
| "may" | allowed, not required |

The word "should" isn't used.

Text marked *Note:* explains a rule. It isn't normative.

## 2.3 Status

[notation.status] **Approved.** Each rule, or group of rules, has a status line: Approved, Provisional, Draft, Open or On hold (chapter 0).

## 2.4 Grammar

[notation.grammar] **Approved.** Grammar is written in EBNF, in the style of the Go specification:

```
Production  = production_name "=" [ Expression ] "." .
Expression  = Term { "|" Term } .
Term        = Factor { Factor } .
Factor      = production_name | token | Group | Option | Repetition .
Group       = "(" Expression ")" .
Option      = "[" Expression "]" .
Repetition  = "{" Expression "}" .
```

- `[ x ]` means zero or one `x`. `{ x }` means zero or more.
- Tokens are written in double quotes: `"match"`.
- Lexical productions use lower-case names; syntactic productions use PascalCase names.
- Each chapter shows the productions for its forms. Annex A collects all of them.

## 2.5 Examples

[notation.examples] **Approved.** Each group of rules has examples. A valid example is marked `// Valid`. An invalid example is marked with the ID of an existing rule that it breaks:

```tero
// Valid
let total = subtotal + tax;
```

```tero
// Invalid: [lexical.number.suffix]
let total = 42;
```

Every example is written so it can become a conformance test.
