# 3. Lexical structure

Status: Open.

This chapter defines the tokens of a Tero source file and the layout rules that apply to all forms. Keywords are listed in chapter 5 (names and scopes). File names and folders are in chapter 4 (modules and projects).

## 3.1 Source files

Status: Open.

[lexical.source.encoding] **Provisional.** A source file must be UTF-8. A byte order mark at the start of a file is a compile error.

[lexical.source.line_end] **Open.** Which character sequences end a line: line feed only, or also carriage return and line feed.

## 3.2 Whitespace and line breaks

Status: Open.

```
whitespace = " " | tab | newline .
tab        = /* the character U+0009 */ .
newline    = /* the character U+000A */ .
```

Whether a carriage return before `newline` is also part of a line end is [lexical.source.line_end].

[lexical.space.separator] **Approved.** Whitespace separates tokens. It has no other meaning, except that whitespace before `<` decides whether it opens type arguments ([lexical.token.angle]).

[lexical.space.line_break] **Approved.** Line breaks never change the meaning of a program. A form that spans several lines means the same as the form written on one line.

*Note:* line breaks can still make a program invalid. The comma rules in 3.12 and the string rules in 3.7 and 3.8 depend on them.

[lexical.space.indentation] **Draft.** Indentation has no meaning outside multi-line strings. Forced by [lexical.space.line_break]: a meaning for indentation would depend on line breaks.

[lexical.space.tab] **Open.** Whether a tab character is allowed outside strings and comments.

```tero
// Valid
let overdue_ids = invoices
  |> Array.filter(%, (invoice) => Invoice.days_overdue(invoice, today) > 30i)
  |> Array.map(%, (invoice) => invoice.id);
```

## 3.3 Comments

Status: Approved.

```
comment = "//" { any character except newline } .
```

[lexical.comment.line] **Approved.** A comment starts with `//` and runs to the end of the line. A comment is whitespace.

[lexical.comment.no_block] **Approved.** There are no block comments. `/*` doesn't start a comment.

[lexical.comment.no_doc] **Approved.** There are no doc comments. A comment never has a meaning to the compiler, whatever its first characters are.

[lexical.comment.in_string] **Approved.** `//` inside a string literal is part of the string, not a comment.

```tero
// Valid
// Invoices more than 30 days late get a firm reminder.
let limit = 30i;
```

```tero
// Invalid: [lexical.comment.no_block]
/* Invoices more than 30 days late get a firm reminder. */
let limit = 30i;
```

## 3.4 Names

Status: Open.

```
snake_name  = lower_letter { lower_letter | digit } { "_" lower_word } .
pascal_name = upper_word { upper_word } .
lower_word  = ( lower_letter | digit ) { lower_letter | digit } .
upper_word  = upper_letter { lower_letter | digit } .
lower_letter = "a" … "z" .
upper_letter = "A" … "Z" .
```

`digit` is defined in 3.6. Whether letters outside ASCII are allowed is [lexical.name.letters].

[lexical.name.forms] **Approved.** A name has one of two forms. A `snake_case` name is lower-case words joined by `_`, such as `days_overdue`. A `PascalCase` name is words that each start with a capital letter, joined with nothing between them, such as `InvoiceId`. Chapter 5 states which kind of declaration takes which form. The compiler enforces it.

[lexical.name.keyword] **Approved.** A keyword is not a name. Chapter 5 lists the keywords and where each one is reserved.

[lexical.name.digits] **Provisional.** A name may contain the decimal digits `0` to `9` anywhere after its first character, as in `utf8_text` or `Sha256`. A name that starts with a digit is a compile error.

[lexical.name.letters] **Open.** Whether letters outside ASCII are allowed in names.

[lexical.name.acronym] **Open.** How an acronym is written in a `PascalCase` name (`HttpRequest` or `HTTPRequest`), and whether a one-letter word is allowed between others.

[lexical.name.single_letter] **Draft.** A single capital letter, such as `T` or `E`, is a `PascalCase` name. Forced by the approved generic forms `type Page<T>` and `fails E`.

[lexical.name.wildcard] **Draft.** `_` is a token of its own, not a name. It can't be bound or read. Forced by its use as the pattern that matches any number or string (chapter 9), and by [lexical.name.forms], which gives `_` neither form.

```tero
// Valid
type InvoiceId = brand String;
let days_overdue = 12i;
```

```tero
// Invalid: [lexical.name.forms]
let daysOverdue = 12i;
```

## 3.5 Boolean and unit literals

Status: Approved.

```
bool_lit = "true" | "false" .
unit_lit = "(" ")" .

Literal  = int_lit | float_lit | decimal_lit | string_lit | multi_line_lit | bool_lit | unit_lit | time_lit .
```

`Literal` collects the literal forms of 3.5 to 3.8 and 3.13. Chapters 7 and 9 use it.

[lexical.bool.literal] **Approved.** `true` and `false` are the two values of type Bool.

[lexical.unit.literal] **Approved.** `()` is the one value of type Unit.

```tero
// Valid
let is_paid = false;
let nothing = ();
```

## 3.6 Number literals

Status: Open.

```
int_lit      = int_part "i" .
float_lit    = int_part "." fraction "f" .
decimal_lit  = int_part "." fraction "d" .
int_part     = digit [ digit [ digit ] ] { "_" digit digit digit } .
fraction     = digit { digit } .
digit        = "0" … "9" .
```

[lexical.number.suffix] **Approved.** A number literal always ends with a suffix that gives its type: `i` for Int, `f` for Float, `d` for Decimal. A number without a suffix is a compile error.

[lexical.number.grouping] **Approved.** When the integer part has more than three digits, it is grouped in threes with `_`, counted from the right: `1_000_000i`, `12_500.75d`. When it has three digits or fewer, it has no `_`. Any other grouping, or no grouping, is a compile error.

[lexical.number.no_space] **Draft.** The suffix follows the last digit with no whitespace between them. Forced by [lexical.number.suffix]: `42 i` is the number `42` with no suffix, followed by the name `i`.

[lexical.number.fraction_form] **Provisional.** A Float or Decimal literal must have a fraction: `5.0f`, `5.0d`. A Float or Decimal literal without a fraction, such as `5f` or `5d`, is a compile error.

[lexical.number.fraction_grouping] **Open.** Whether the fraction can or must be grouped with `_`.

[lexical.number.leading_zero] **Open.** Whether an integer part with more than one digit can start with `0` (`007i`).

[lexical.number.bases] **Open.** Whether hexadecimal, octal or binary literals exist.

[lexical.number.exponent] **Open.** Whether a Float literal can have an exponent (`1.5e3f`).

[lexical.number.negative] **Provisional.** In an expression, a `-` before a number literal is the unary `-` operator (chapter 7). In a pattern, a `-` directly before a number literal, with no whitespace between them, is part of the literal: `-5i..=0i`.

[lexical.number.range] **Provisional.** An Int literal whose value is outside the 64-bit signed range is a compile error. A Float literal gives the nearest IEEE 754 binary64 value. A Decimal literal with more than 28 significant digits is a compile error.

```tero
// Valid
let count = 42i;
let ratio = 1.5f;
let price = 12_500.75d;
let population = 1_000_000i;
```

```tero
// Invalid: [lexical.number.suffix]
let count = 42;
```

```tero
// Invalid: [lexical.number.grouping]
let population = 1000000i;
```

```tero
// Invalid: [lexical.number.grouping]
let population = 10_00_000i;
```

```tero
// Invalid: [lexical.number.grouping]
let count = 1_00i;
```

```tero
// Invalid: [lexical.number.fraction_form]
let ratio = 5f;
```

## 3.7 String literals

Status: Open.

```
string_lit  = `"` { string_char | escape | interpolation } `"` .
string_char = any character except `"`, `\`, "{" and newline .
escape      = `\` ( "n" | "t" | `"` | `\` | "{" ) .
```

[lexical.string.quotes] **Approved.** A string literal is written between double quotes. Its value is a String.

[lexical.string.one_line] **Approved.** A double-quoted string can't span more than one line. A line break inside it is a compile error. Text on several lines uses a multi-line string (3.8).

[lexical.string.escapes] **Approved.** The escapes are `\n` (line feed), `\t` (tab), `\"` (double quote), `\\` (backslash) and `\{` (left brace).

[lexical.string.escape_closed] **Draft.** A backslash followed by any other character is a compile error. Forced by [lexical.string.escapes], which gives the complete list.

[lexical.string.brace] **Draft.** An unescaped `{` always starts an interpolation (3.9). A literal `{` is written `\{`. Forced by [lexical.string.escapes], which gives `\{` for this purpose.

[lexical.string.close_brace] **Open.** Whether a `}` that doesn't close an interpolation is allowed as plain text.

[lexical.string.unicode_escape] **Open.** Whether an escape exists for a code point given by number, and for other control characters such as carriage return.

```tero
// Valid
let greeting = "Dear customer,\nyour invoice is late.";
let hint = "Type \\ to start an escape.";
```

```tero
// Invalid: [lexical.string.one_line]
let greeting = "Dear customer,
your invoice is late.";
```

```tero
// Invalid: [lexical.string.escape_closed]
let path = "C:\temp\docs";
```

## 3.8 Multi-line string literals

Status: Provisional.

```
multi_line_lit    = "`" newline { multi_line_char | multi_line_escape | interpolation } "`" .
multi_line_char   = /* any character except "`", "\" and "{" */ .
multi_line_escape = "\" ( "n" | "t" | "\" | "{" | "`" ) .
```

A `newline` inside the literal is a `multi_line_char`. Escapes in a backtick string are [lexical.multi_line.escapes].

[lexical.multi_line.backtick] **Approved.** A multi-line string literal is written between backticks. Its value is a String.

[lexical.multi_line.span] **Approved.** A backtick string must span more than one line. A backtick string on one line is a compile error. With [lexical.string.one_line], this gives each string one form.

[lexical.multi_line.indent] **Approved.** The indentation common to the lines of a backtick string is removed from its value.

[lexical.multi_line.interpolation] **Approved.** A backtick string can hold interpolations (3.9), like a double-quoted string.

[lexical.multi_line.edges] **Provisional.** The line break right after the opening backtick isn't part of the value. The line break and the indentation right before the closing backtick aren't part of the value. The indentation common to the lines is removed ([lexical.multi_line.indent]).

[lexical.multi_line.blank_lines] **Provisional.** Blank lines and lines of only spaces and tabs are ignored when the common indentation is found. In the value each of them is an empty line: its white space is removed and its line break stays.

[lexical.multi_line.escapes] **Provisional.** A backtick string has the escapes of a double-quoted string except `\"`: `\n`, `\t`, `\\` and `\{`. It also has `` \` ``, which writes a backtick. Any other backslash sequence, `\"` included, is a compile error. A double quote is written as it is.

[lexical.multi_line.mixed_indent] **Provisional.** The indentation of the lines is compared character by character. When two lines that hold text start with white space that differs within the shorter one's indentation, such as a tab where the other line has a space, it's a compile error.

```tero
// Valid
let body = `
  Hello {customer.name},
  invoice {invoice.id} is {days} days overdue.
  `;
```

```tero
// Invalid: [lexical.multi_line.span]
let label = `overdue`;
```

```tero
// Valid
let name = "Ada";
let letter = `
  Dear {name},

  Your order uses \`express\` shipping and costs \{about 10 euros.
  `;
```

```tero
// Invalid: [lexical.multi_line.escapes]
let quote = `
  She said \"hello\".
  `;
```

```tero
// Invalid: [lexical.multi_line.mixed_indent]
let note = `
  one
	two
  `;
```

## 3.9 Interpolation

Status: Open.

```
interpolation = "{" field_path "}" .
field_path    = snake_name { "." snake_name } .
```

[lexical.interpolation.form] **Approved.** Inside a string literal, `{` and `}` hold an interpolation. An interpolation holds only a name or a field path, such as `{days}` or `{invoice.id}`. Any other expression inside the braces, such as a call or an operator, is a compile error.

[lexical.interpolation.printable] **Approved.** An interpolated value must be of a primitive type, a brand or a time type (chapter 17, 17.14). Any other type, such as a record, is a compile error.

[lexical.interpolation.not_printable] **Provisional.** Unit and Never values aren't printable. A brand is printable only if its wrapped type is printable. It's a compile error to interpolate a value that isn't printable.

[lexical.interpolation.text] **Provisional.** An interpolated value gives this text. An Int gives its decimal digits, with a leading `-` when it's negative. A Float gives the shortest digits that read back as the same value, in plain decimal notation. The exception is a magnitude of 10^21 or more, or below 10^-6, which uses an exponent, placed as JavaScript's `toString` places it. A Float always looks like a Float: a whole number keeps `.0`, and the mantissa of an exponent form always has a fractional part. The examples below show the text. A Decimal gives its digits and keeps its scale: `2.50d` gives `2.50`. A Bool gives `true` or `false`. A String gives its own text. A brand gives the text of its wrapped value. A time value gives its Temporal text ([prelude.time.text]).

| Float value | Text |
|---|---|
| `0.001f` | `0.001` |
| `1000.0f` | `1000.0` |
| `100.0f` | `100.0` |
| `0.0f` | `0.0` |
| `-0.0f` | `-0.0` |
| `1.5f` | `1.5` |
| 10^21 | `1.0e21` |
| 1.5 × 10^-10 | `1.5e-10` |
| 10^-7 | `1.0e-7` |

NaN and the infinities have no text yet.

[lexical.interpolation.spacing] **Open.** Whether whitespace is allowed inside the braces (`{ days }`).

*Note:* a string pattern such as `"inv_{number}"` uses the same braces to bind names. Chapter 9 (matching) defines it.

```tero
// Valid
let notice = "{invoice.id} is {days} days late";
```

```tero
// Invalid: [lexical.interpolation.form]
let notice = "{Invoice.days_overdue(invoice, today)} days late";
```

```tero
// Invalid: [lexical.interpolation.printable]
type Invoice = { id: InvoiceId, amount: Decimal };

fn describe(invoice: Invoice) -> String {
  return "Invoice: {invoice}";
}
```

## 3.10 Operators and punctuation

Status: Open.

[lexical.token.list] **Approved.** These are the operator and punctuation tokens:

```
+    -    *    /    ==   !=   <    <=   >    >=
=    =>   ->   |>   %    |    .    ..   ..=  ...
,    ;    :    (    )    {    }    [    ]    #{   #[
```

*Note:* chapter 7 (expressions) gives the meaning of the operators. A module path is a string (chapter 4). `@` starts a time literal (3.13).

[lexical.token.words] **Approved.** `and`, `or` and `not` are the logic operators. They are keywords, not symbols.

[lexical.token.longest] **Provisional.** An implementation must form tokens by longest match: at each point, the token is the longest sequence of characters that forms a token. `..=` is one token, not `..` followed by `=`.

[lexical.token.hash] **Open.** Whether `#{` and `#[` are single tokens, or whether whitespace is allowed between `#` and the bracket.

[lexical.token.angle] **Provisional.** A `<` directly after a name or after the keyword `catch`, with no whitespace between them, opens type arguments, and its matching `>` closes them: `Array.empty<Invoice>()`, `Db<Primary>`. A program must write whitespace before and after each comparison operator `<`, `<=`, `>` and `>=`. A comparison operator without that whitespace is a compile error.

## 3.11 Terminators

Status: Provisional.

[lexical.end.semicolon] **Approved.** A statement ends with `;`. This includes `let` (a top-level constant included), `return`, `fail`, a `with` statement, a call written as a statement ([bindings.block.drop]) and a `match` written as a statement ([bindings.match.statement]).

[lexical.end.block_declaration] **Approved.** A `fn`, `effect`, `handler` or `machine` declaration ends at its closing `}`, with no `;`.

[lexical.end.test_declaration] **Provisional.** A `test`, `integration test` or `suite` declaration ends at its closing `}`, with no `;`, like `fn`.

[lexical.end.semicolon_declaration] **Approved.** A `type` or `import` declaration ends with `;`.

[lexical.end.signature_lines] **Approved.** A `needs` line and a `fails` line have no terminator.

*Note:* chapters 11 and 13 give the terminators of the forms inside an `effect`, a `handler` and a `machine`.

```tero
// Valid
type InvoiceId = brand String;

fn answer() -> Int {
  return 42i;
}
```

```tero
// Invalid: [lexical.end.semicolon]
let count = 42i
```

```tero
// Invalid: [lexical.end.block_declaration]
fn answer() -> Int {
  return 42i;
};
```

## 3.12 Comma-separated lists

Status: Provisional.

[lexical.comma.multi_line] **Approved.** A comma-separated list that spans several lines ends every item with `,`, the last one included. This applies to every such list, including fields, arguments, array, map and set items, variant fields, match arms and import items.

[lexical.comma.one_line] **Approved.** A comma-separated list on one line has no trailing comma.

[lexical.comma.breaking] **Provisional.** A comma-separated list spans several lines when its closing bracket is on a different line from its opening bracket. Otherwise it's on one line, even when one of its items spans several lines.

```tero
// Valid
type Invoice = {
  id: InvoiceId,
  amount: Decimal,
  due_date: Date,
};

let invoice = Invoice { id, amount: 120.0d, due_date };
```

```tero
// Invalid: [lexical.comma.multi_line]
type Invoice = {
  id: InvoiceId,
  amount: Decimal,
  due_date: Date
};
```

```tero
// Invalid: [lexical.comma.one_line]
let invoice = Invoice { id, amount: 120.0d, due_date, };
```

## 3.13 Time literals

Status: Draft.

```
time_lit    = "@" ( date_text [ "T" clock_text [ utc_offset ] ] | clock_text ) .
date_text   = ( digit digit digit digit | ( "+" | "-" ) digit digit digit digit digit digit ) "-" digit digit "-" digit digit .
clock_text  = digit digit ":" digit digit [ ":" digit digit [ "." digit { digit } ] ] .
utc_offset  = "Z" | ( "+" | "-" ) digit digit ":" digit digit .
```

[lexical.time.form] **Approved.** A time literal is `@` followed directly by ISO 8601 text, as Temporal reads it. Its form gives its type:

| Literal | Type |
|---|---|
| `@2026-12-14` | `Date` |
| `@09:00`, `@09:00:30`, `@09:00:30.250` | `Time` |
| `@2026-12-14T09:00` | `DateTime` |
| `@2026-12-14T08:00:00Z`, `@2026-12-14T09:00:00+01:00` | `Instant` |

[lexical.time.checked] **Approved.** An implementation checks a time literal at compile time, as Temporal's `from` checks the same text. A literal that names a date or time that doesn't exist, such as `@2026-02-30` or `@25:00`, is a compile error.

[lexical.time.no_zoned] **Approved.** `ZonedDateTime` has no literal. A time zone in brackets after a time literal, as in `@2026-12-14T09:00[Europe/Madrid]`, is a compile error.

[lexical.time.fraction] **Draft.** The fraction of a second has 1 to 9 digits. More digits are a compile error. Forced by: the smallest unit is the nanosecond ([prelude.time.range]).

[lexical.time.extended_year] **Provisional.** A year outside 0000 to 9999 is written with a sign and six digits, as in `@+275760-09-13` and `@-000001-01-01`, the form of [prelude.time.text]. A year of four digits has no sign.

[lexical.time.forms_only] **Draft.** A time literal has only the forms of `time_lit`. The other forms that Temporal reads, such as `20261214` or a space in place of `T`, are written as text given to a `from` function (chapter 17). A `:` right after a time literal is not part of it unless two digits follow it as the seconds of a clock, so `#{ @2026-12-14: 1i }` is a map entry. Forced by: an implementation must find where a literal ends.

[lexical.time.at_digit] **Draft.** `@` outside a string or a comment always starts a time literal. `@` not followed directly by a digit, or by `+` or `-` and a digit, is a compile error. Forced by: [lexical.time.form], and `@` has no other use outside strings. A package path is inside a string (chapter 4).

```tero
// Valid
let due_date = @2026-12-14;
let opens = @09:00;
let meeting = @2026-12-14T09:00;
let sent_at = @2026-12-14T08:00:00Z;
let last_day = @+275760-09-13;
let before_year_zero = @-000001-01-01;
```

```tero
// Invalid: [lexical.time.checked]
let due_date = @2026-02-30;
```

```tero
// Invalid: [lexical.time.no_zoned]
let meeting = @2026-12-14T09:00[Europe/Madrid];
```