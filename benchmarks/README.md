# Tero benchmark programs

Six programs, described by behaviour only. The language design is checked against them. Each folder holds one program and its tests, written from the Tero Reference version 0.1 before its clean-up pass, with a `gaps.md` that records what the writer couldn't find in the Reference. Some names in the programs predate later decisions, such as `ask` (now `wait`) and `Decimal.from_int` (now `Int.to_decimal`). Each program lists what it exercises and the mistakes Tero must make impossible to write or a compile error (principle 1).

Every program also has tests that replace its outside things (files, network, clock, database) with fakes.

## 1. Log summary (CLI)

Reads the log files named on the command line, counts the lines at each level (info, warning, error) and the ten most frequent error messages, and prints a report. Exits with a non-zero code if a file can't be read or there are no files. Handles files larger than memory by reading line by line.

- **Exercises:** arguments, file reading, streaming, strings, maps, sorting, exit codes.
- **Mistakes to prevent:** ignoring a file that couldn't be read; reading past the end of an array; dividing by zero on empty input; a line format that isn't handled.

## 2. Invoice API (HTTP handler)

Serves `GET /invoices/{id}` and `POST /invoices`. The POST body is JSON and is validated: the amount is positive, the currency is known and the due date is in the future. Answers 200, 201, 400, 404 or 500 with a JSON body. Uses a database.

- **Exercises:** JSON decoding and encoding, validation at the boundary, typed IDs, mapping failures to status codes, a database as an outside thing.
- **Mistakes to prevent:** using input that wasn't validated; passing a customer ID where an invoice ID is expected; a failure with no status code; a handler that uses the database without saying so.

## 3. Expression parser

Parses arithmetic with variables, such as `price * (1 + tax)`, into a tree, reports errors with line and column, and evaluates the tree with a map of variable values.

- **Exercises:** recursive sum types, strings by code point, exhaustive matching, errors as data with positions.
- **Mistakes to prevent:** a node kind that isn't handled; an unknown variable treated as zero; a position that is off by one on non-ASCII text.

## 4. Order workflow (state machine)

An order goes from created to paid, shipped and delivered, or to cancelled. Payment is retried up to three times with a delay. A shipped order can't be cancelled. The workflow is long-running and reacts to events and timers.

- **Exercises:** machines (the only mutable state), events, timers, invalid transitions.
- **Mistakes to prevent:** an event that is silently ignored in a state; a new state that existing transitions don't cover; changing state outside the machine.

## 5. Price fetcher (concurrent I/O)

Fetches prices for a list of products from several suppliers, at most five requests at a time, with a two-second timeout per request. Uses the cheapest answer per product. A product with no answers is reported, not dropped. Stops all requests when the user cancels.

- **Exercises:** concurrent tasks, limits, timeouts, cancellation, failures from many tasks combined.
- **Mistakes to prevent:** a task that keeps running after it's no longer needed; a failure that is lost; two tasks changing the same data.

## 6. Invoice reminders (scheduled job)

Runs every morning. Reads overdue invoices, decides each one's reminder stage (gentle, firm, final) from the days overdue, sends one email per invoice within a daily budget, and records what was sent so no invoice gets the same stage twice. One bad record doesn't stop the run.

- **Exercises:** time and dates, a store, a mailer, a budget, partial failure, tests with a fake clock.
- **Mistakes to prevent:** sending the same reminder twice; one failure stopping the whole run; using the real clock in tests.
