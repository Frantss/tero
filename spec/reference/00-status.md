# Tero Reference

Version 0.1, Draft, 2026-12-13.

## 0. Status and how to read

This is the normative reference for Tero. It states the rules a program must follow and the duties of an implementation. It's written for compiler writers and for anyone settling a question about the language. To learn the language, read the Tero Guide (not yet written).

### Status of rules

Every rule carries one status:

| Status | Meaning |
|---|---|
| **Approved** | decided. An implementation follows it. |
| **Provisional** | decided for now, and expected to be revisited. An implementation follows it. |
| **Draft** | proposed to make the reference complete, not yet decided. An implementation may follow it. |
| **Open** | not decided. The reference states the question only. |
| **On hold** | a proposal exists and waits for a decision. An implementation must not depend on it. |

A section's status is the lowest status of its rules. A chapter's status is the lowest status of its sections.

### Document set

- **Tero Reference** (this document): the rules. Normative.
- **Tero Guide**: teaches the language through complete programs. Not normative. It links to rules here and states none of its own.
- **Design notes**: the decision history. Not part of the specification.

### Chapters

0. Status and how to read
1. Introduction
2. Notation
3. Lexical structure
4. Modules and projects
5. Names and scopes
6. Types
7. Expressions
8. Bindings and blocks
9. Matching
10. Functions
11. Capabilities and handlers
12. Failures
13. Machines
14. Concurrency
15. Memory and execution
16. Host interface
17. Prelude and library
18. Testing
19. Standard modules

Annexes: A Grammar, B Diagnostics, C Open items, D Glossary and rule index.
