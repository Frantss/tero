# Tero specification

Version 0.1, Draft, 2026-12-13.

This folder holds the Tero Reference: the normative rules of the Tero language. It's for compiler writers and for anyone who settles a question about the language. To learn Tero, read the Tero Guide (not yet written).

## Contents

- `reference/00-status.md`: what each rule status means, and the list of chapters.
- `reference/01-introduction.md`: what Tero is, its targets, its memory model, its ranked principles and its non-goals.
- `reference/02-notation.md`: rule IDs, wording, grammar notation and examples.
- `reference/03-lexical-structure.md` to `reference/19-standard-modules.md`: the rules, one chapter per area.
- `reference/A-grammar.md`: all grammar productions in one place.
- `reference/B-diagnostics.md`: every rule a program can break, as the base of the diagnostics catalogue.
- `reference/C-open-items.md`: every rule not yet decided, and which ones block a first compiler.
- `reference/D-glossary.md`: terms and the index of all rule IDs.

## Status

The reference is a draft. It has 991 rules: 529 Approved, 236 Provisional, 125 Draft and 101 Open. None is On hold. 414 of them are rules a program can break (Annex B), and no Open rule blocks a first compiler (Annex C). Each chapter's status is the lowest status of its rules. Chapter 0 defines the statuses.

## How to read it

1. Read chapters 0 to 2 first. They explain statuses, the principles and the notation.
2. Each rule starts with an ID in brackets and its status, such as `[failures.try.marked] **Approved.**`. Approved and Provisional rules bind an implementation. Draft rules may be followed. Open and On hold rules decide nothing.
3. Examples marked `// Valid` compile. Examples marked `// Invalid: [rule]` break that rule.
4. Look up a term in Annex D, and an undecided question in Annex C.
