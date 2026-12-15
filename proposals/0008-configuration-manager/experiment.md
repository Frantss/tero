# Compatibility experiment and delivery

[0008 · Configuration manager](README.md) · [Architecture](architecture.md) · [Reference schema](fixtures/.env.schema)

## What ran

On 15 December 2026, **Varlock 1.26.0** ran `load --agent` against the committed fixture with Node 26.13.1. Each invocation used a clean environment with synthetic overrides. These results describe the reference tool only.

| Overrides | Observed exit | Observed behavior |
|---|---|---|
| None | 1 | `DATABASE_URL` required and empty |
| Synthetic database URL | 0 | `PORT` was numeric 3000, `APP_ENV` was `dev`, registration was boolean true |
| Same URL, `PORT=70000` | 1 | Port outside 0–65535 |
| Same URL, `APP_ENV=unknown` | 1 | Rejected value outside `dev`, `test`, `prod` |
| Same URL, `PORT=8080 ENABLE_REGISTRATION=false` | 0 | Numeric 8080 and boolean false overrode the defaults |

The success output for the synthetic URL included its first two characters followed by mask characters. For the Tero tool, the sensitive field should have a status and no value. Compare validity, typed public values and the failing key independently of this intentional presentation difference.

## Reproduce the reference cases

Run from this proposal directory. Use the fixture as written, not a developer’s environment. The shell function checks the expected exit code of each case. Inspect the public values and failing keys against the table.

```sh
(
  set -eu
  work=$(mktemp -d)
  cp fixtures/.env.schema "$work/"
  cd "$work"
  npm install --prefix "$work" --ignore-scripts --no-audit --no-fund varlock@1.26.0
  reference() {
    expected=$1
    shift
    actual=0
    env -i PATH="$PATH" HOME="$PWD" CI=1 DO_NOT_TRACK=1 "$@" \
      ./node_modules/.bin/varlock load --agent || actual=$?
    test "$actual" -eq "$expected"
  }
  url=https://example.test/db
  reference 1
  reference 0 DATABASE_URL="$url"
  reference 1 DATABASE_URL="$url" PORT=70000
  reference 1 DATABASE_URL="$url" APP_ENV=unknown
  reference 0 DATABASE_URL="$url" PORT=8080 ENABLE_REGISTRATION=false
)
```

## What to build and check

1. **Pure parser.** Feed the fixture as text. Preserve item order, types, decorator scope, requiredness and sensitivity. Report a misspelled decorator and a malformed key at the correct location. Cover LF, CRLF and non-ASCII descriptions.
2. **Working `check`.** Use the CLI builder, a fake file handler and synthetic values, then repeat through the executable. Run the five cases above. Compare typed public values in library tests. Verify stable JSON and exit codes independently. Collect two invalid keys in one report. Ensure invalid overrides never fall back silently.
3. **Safe inspection.** Run `describe` and CLI help with an environment handler that fails the test on any read. For `check`, use different canaries in valid and invalid sensitive values. Check every output channel and ensure redaction does not depend on output format.
4. **Layering and expansion.** Test missing versus empty, override order, quoted literals, escaped references, a cycle, a missing key and a public value derived from a secret. Publish supported forms and intentional divergences next to the fixtures.
5. **Typed consumers.** Generate Tero and TypeScript interfaces twice under different environments. Require identical files. Rename a key and verify a stale typed caller fails its build. Reject colliding output identifiers before writing files.
6. **External effects.** Add a fake provider before a live one. Keep process launching separate. When a suitable host exists, prove that arguments after `--` survive exactly, the parent environment stays unchanged and a failed check never starts the child.

For [Tracker](../0006-web-servers/tracker.md), the first integration check is a bad port and missing database URL in a single startup report. Verify that no listener or connection pool starts. Supply valid settings and run the existing health check.
