# Annex A. Grammar

Status: Open.

This annex collects every production from chapters 3 to 18 into one grammar. It adds no rule of its own: each production keeps the meaning and the status of the chapter it comes from, given after each block as a section number. Notation is in chapter 2 (2.4). Lexical productions are lower case. Syntactic productions are PascalCase.

Where a chapter and this annex differ, the chapter is right, and the difference is a defect of this annex. A.11 records that no production is Open.

## A.1 Lexical structure

```
whitespace = " " | tab | newline .
tab        = /* the character U+0009 */ .
newline    = /* the character U+000A */ .
comment = "//" { any character except newline } .
snake_name  = lower_letter { lower_letter | digit } { "_" lower_word } .
pascal_name = upper_word { upper_word } .
lower_word  = ( lower_letter | digit ) { lower_letter | digit } .
upper_word  = upper_letter { lower_letter | digit } .
lower_letter = "a" … "z" .
upper_letter = "A" … "Z" .
type_name       = pascal_name .
variant_name    = pascal_name .
capability_name = pascal_name .
tag_name        = pascal_name .
field_name      = snake_name .
operation_name  = snake_name .
handler_name    = snake_name .
bool_lit = "true" | "false" .
unit_lit = "(" ")" .
int_lit      = int_part "i" .
float_lit    = int_part "." fraction [ exponent ] "f" .
decimal_lit  = int_part "." fraction "d" .
int_part     = "0" | nonzero_digit [ digit [ digit ] ] { "_" digit digit digit } .
fraction     = digit { digit } .
exponent     = "e" [ "+" | "-" ] digit { digit } .
digit        = "0" … "9" .
nonzero_digit = "1" … "9" .
string_lit  = `"` { string_char | escape | interpolation } `"` .
string_char = any character except `"`, `\`, "{" and newline .
escape      = `\` ( "n" | "t" | `"` | `\` | "{" | unicode_escape ) .
unicode_escape = "u{" hex_digit { hex_digit } "}" .
hex_digit   = digit | "a" … "f" | "A" … "F" .
multi_line_lit = "`" newline { multi_line_char | interpolation } "`" .
multi_line_char = /* any character except "`" and "{" */ .
interpolation = "{" field_path "}" .
field_path    = snake_name { "." snake_name } .
time_lit    = "@" ( date_text [ "T" clock_text [ utc_offset ] ] | clock_text ) .
date_text   = ( digit digit digit digit | ( "+" | "-" ) digit digit digit digit digit digit ) "-" digit digit "-" digit digit .
clock_text  = digit digit ":" digit digit [ ":" digit digit [ "." digit { digit } ] ] .
utc_offset  = "Z" | ( "+" | "-" ) digit digit ":" digit digit .
binary_op     = "+" | "-" | "*" | "/" | "==" | "!=" | "<" | "<=" | ">" | ">=" | "and" | "or" .
unary_op      = "-" | "not" .
module_path  = project_path | package_path .
project_path = snake_name { "/" snake_name } .
package_path = "@" snake_name { "/" snake_name } .
```

From: `whitespace` 3.2, `tab` 3.2, `newline` 3.2, `comment` 3.3, `snake_name` 3.4, `pascal_name` 3.4, `lower_word` 3.4, `upper_word` 3.4, `lower_letter` 3.4, `upper_letter` 3.4, `type_name`, `variant_name`, `capability_name`, `tag_name`, `field_name`, `operation_name` and `handler_name` 5.1, `bool_lit` 3.5, `unit_lit` 3.5, `int_lit` 3.6, `float_lit` 3.6, `decimal_lit` 3.6, `int_part` 3.6, `fraction` 3.6, `exponent` 3.6, `digit` 3.6, `nonzero_digit` 3.6, `string_lit` 3.7, `string_char` 3.7, `escape` 3.7, `unicode_escape` 3.7, `hex_digit` 3.7, `multi_line_lit` 3.8, `multi_line_char` 3.8, `interpolation` 3.9, `field_path` 3.9, `time_lit` 3.13, `date_text` 3.13, `clock_text` 3.13, `utc_offset` 3.13, `binary_op` 7.1, `unary_op` 7.1, `module_path` 4.3, `project_path` 4.3, `package_path` 4.3.

The operator and punctuation tokens are listed in 3.10 ([lexical.token.list]). The keywords are listed in 5.7 ([names.keyword.list], [names.keyword.else_for]) and 5.8 ([names.keyword.contextual], [names.keyword.test_files], [names.keyword.build_files]). A time literal starts with `@` (3.13). `module_path` is the text inside a `ModulePath` string (4.3).

## A.2 Files and declarations

```
SourceFile  = { ImportDecl } { Declaration } .
TestFile    = { ImportDecl } { Declaration | TestDecl | SuiteDecl } .
Declaration = TypeDecl | FunctionDecl | MainDecl | EffectDecl | HandlerDecl | HandlerGroupDecl
            | MachineDecl | ConstantDecl .
ImportDecl = "from" ModulePath "import" "{" ImportItem { "," ImportItem } [ "," ] "}" ";" .
ImportItem = ImportName [ "as" ImportName ] .
ImportName = snake_name | pascal_name .
ModulePath   = string_lit .
ConstantDecl = "let" snake_name "=" Expression ";" .
FunctionDecl  = [ NeedsLine ] [ FailsLine ] "fn" [ pascal_name "." ] snake_name [ TypeParams ]
                "(" [ ParameterList ] ")" "->" Type Block .
FunctionName = [ pascal_name "." ] snake_name .
NeedsLine     = "needs" CapabilityRef { "," CapabilityRef } .
FailsLine     = "fails" Type { "," Type } .
ParameterList = Parameter { "," Parameter } [ "," ] .
Parameter     = ( snake_name | "_" ) ":" Type .
MainDecl = [ FailsLine ] "fn" "main" "(" ")" "->" "ExitCode" Block .
```

From: `SourceFile` 4.1, `TestFile` 4.1, `Declaration` 4.1, `ImportDecl` 4.2, `ImportItem` 4.2, `ImportName` 4.2, `ModulePath` 4.3, `ConstantDecl` 8.5, `FunctionDecl` 10.1, `FunctionName` 5.3, `NeedsLine` 10.2 and 11.3, `FailsLine` 10.2 and 12.3, `ParameterList` 10.4, `Parameter` 10.4, `MainDecl` 16.2.

A top-level `let` is a `ConstantDecl` ([bindings.constant.form]). `MainDecl` is the one form of a function named `main` ([host.entry.signature]); every other function is a `FunctionDecl`. `NeedsLine` is shown in 10.2 and 11.3, and `FailsLine` in 10.2 and 12.3, with the same text.

## A.3 Types

```
TypeDecl      = [ "opaque" ] "type" type_name [ TypeParams ] "=" TypeBody ";" .
TypeBody      = RecordType | SumType | BrandType .
TypeParams    = "<" type_name { "," type_name } [ "," ] ">" .
Type          = NamedType | FunctionType .
NamedType     = type_name [ TypeArgs ] .
TypeArgs      = "<" TypeArg { "," TypeArg } [ "," ] ">" .
TypeArg       = Type | UnionType .
UnionType     = NamedType "|" NamedType { "|" NamedType } .
FunctionType  = "(" [ Type { "," Type } [ "," ] ] ")" "=>" Type .
RecordType   = "{" [ FieldDecl { "," FieldDecl } [ "," ] ] "}" .
FieldDecl    = field_name ":" Type .
SumType  = Variant { Variant } .
Variant  = "|" variant_name [ RecordType ] .
BrandType = "brand" Type .
```

From: `TypeDecl` 6.4, `TypeBody` 6.4, `TypeParams` 6.4, `Type` 6.4, `NamedType` 6.4, `TypeArgs` 6.4, `TypeArg` 6.4, `UnionType` 6.4, `FunctionType` 6.4, `RecordType` 6.5, `FieldDecl` 6.5, `SumType` 6.6, `Variant` 6.6, `BrandType` 6.8.

A union (`A | B`, [types.union.form]) appears only as the error type of a `Result` and in the type list of `catch<...>` ([failures.union.where]). A `fails` line separates its types with `,`. A tag is a `TypeDecl` with an empty `RecordType` ([capabilities.tag.declare]).

## A.4 Expressions

```
Literal  = int_lit | float_lit | decimal_lit | string_lit | multi_line_lit | bool_lit | unit_lit | time_lit .
Expression    = UnaryExpr | Expression binary_op Expression | PipeExpr | FunctionValue .
UnaryExpr     = Operand | unary_op UnaryExpr .
Operand       = Literal | snake_name | "(" Expression ")" | FieldAccess | Call | MarkedCall
              | RecordValue | VariantValue | CollectionValue | WithBlock | MatchExpr
              | FailExpr | Transition | "%" .
Call          = [ Namespace "." ] snake_name [ TypeArgs ] "(" [ ArgumentList ] ")" .
Namespace     = pascal_name [ TypeArgs ] .
ArgumentList  = Expression { "," Expression } [ "," ] .
FieldAccess   = Operand "." snake_name .
PipeExpr      = Expression "|>" PipeStep "|>" PipeStep { "|>" PipeStep } .
PipeStep      = Call | MarkedCall .
FunctionValue = "(" [ ValueParameter { "," ValueParameter } [ "," ] ] ")" "=>" ( Expression | Block ) .
ValueParameter = snake_name | "_" .
RecordValue  = type_name "{" [ FieldInit { "," FieldInit } [ "," ] ] "}" .
FieldInit    = field_name [ ":" Expression ] | "..." Expression .
VariantValue = type_name "." variant_name [ TypeArgs ] [ "{" [ VariantField { "," VariantField } [ "," ] ] "}" ] .
VariantField = field_name [ ":" Expression ] .
ArrayValue  = "[" [ ArrayItem { "," ArrayItem } [ "," ] ] "]" .
ArrayItem   = Expression | "..." Expression .
MapValue    = "#{" [ MapEntry { "," MapEntry } [ "," ] ] "}" .
MapEntry    = Expression ":" Expression .
SetValue    = "#[" [ Expression { "," Expression } [ "," ] ] "]" .
CollectionValue = ArrayValue | MapValue | SetValue .
MatchExpr     = "match" Expression { "," Expression } "{" Arm { "," Arm } [ "," ] "}" .
Arm           = PatternRow [ Guard ] "=>" ( Expression | Block ) .
PatternRow    = Pattern { "," Pattern } .
Guard         = "when" Expression .
```

From: `Literal` 3.5, `Expression` 7.1, `UnaryExpr` 7.1, `Operand` 7.1, `Call` 7.6, `Namespace` 7.6, `ArgumentList` 7.6, `FieldAccess` 7.7, `PipeExpr` 7.8, `PipeStep` 7.8, `FunctionValue` 7.10, `ValueParameter` 7.10, `RecordValue` 6.5, `FieldInit` 6.5, `VariantValue` 6.7, `VariantField` 6.7, `ArrayValue` 6.13, `ArrayItem` 6.13, `MapValue` 6.13, `MapEntry` 6.13, `SetValue` 6.13, `CollectionValue` 6.13, `MatchExpr` 9.1, `Arm` 9.1, `PatternRow` 9.1, `Guard` 9.1.

Operator precedence and grouping are in 7.2 to 7.4; the grammar above doesn't encode them. A map literal starts with `#{` and a set literal with `#[` (6.13). A string template is a `string_lit` or `multi_line_lit` that holds an `interpolation` (3.9). A capability operation is called with the `Call` form, as `Clock.now(zone)` and `Db<Primary>.find(id)` (11.3). A `Block` is not an `Operand`: it appears only as a `let` value, an arm value, a function value body and the bodies listed in [bindings.block.only].

## A.5 Statements and blocks

```
Block               = "{" { Statement } "}" .
Statement           = LetStatement | WithStatement | ReturnStatement | FailStatement | ExpressionStatement .
LetStatement = "let" Pattern "=" ( Expression | Block ) ";" .
ReturnStatement     = "return" Expression ";" .
ExpressionStatement = Expression ";" .
```

From: `Block` 8.4, `Statement` 8.4, `LetStatement` 8.1, `ReturnStatement` 8.4, `ExpressionStatement` 8.4.

`let _ = value;` is a `LetStatement` whose pattern is `_`; it drops any value ([bindings.block.drop]). A `match` whose arms are all Unit or `fail` is written as an `ExpressionStatement` ([bindings.match.statement]). A call that returns Unit, and a `WithBlock` of type Unit ([bindings.with.statement]), are written the same way. `WithStatement` is in A.7 and `FailStatement` in A.7. `CheckStatement` (A.9) is a statement only of a `TestBody` ([host.test.check_placement]).

## A.6 Patterns

```
Pattern       = AltPattern [ "as" snake_name ] .
AltPattern    = SinglePattern { "|" SinglePattern } .
SinglePattern = "_" | snake_name | Literal | "-" NumberLiteral | RangePattern | VariantPattern
              | RecordPattern | ArrayPattern | TemplatePattern | TypePattern .
RangePattern  = RangeBound "..=" RangeBound | "..=" RangeBound | RangeBound ".." .
RangeBound    = [ "-" ] ( int_lit | decimal_lit ) .
NumberLiteral = int_lit | float_lit | decimal_lit .
VariantPattern = pascal_name "." pascal_name [ FieldPatterns ] .
RecordPattern = pascal_name FieldPatterns .
FieldPatterns = "{" [ FieldPattern { "," FieldPattern } [ "," "..." ] | "..." ] [ "," ] "}" .
FieldPattern  = snake_name [ ":" Pattern ] .
ArrayPattern  = "[" [ ArrayPatternItem { "," ArrayPatternItem } [ "," ] ] "]" .
ArrayPatternItem = Pattern | "..." [ snake_name ] .
TemplatePattern = string_lit .
TypePattern   = pascal_name .
```

From: `Pattern` 9.3, `AltPattern` 9.3, `SinglePattern` 9.3, `RangePattern` 9.3, `RangeBound` 9.3, `NumberLiteral` 9.3, `VariantPattern` 9.3, `RecordPattern` 9.3, `FieldPatterns` 9.3, `FieldPattern` 9.3, `ArrayPattern` 9.3, `ArrayPatternItem` 9.3, `TemplatePattern` 9.3, `TypePattern` 9.3.

A `TemplatePattern` is a string literal whose interpolations bind names (9.3). A `TypePattern` names one member of a union of failure types ([matching.type.pattern]). `_` in a `let` pattern drops any value; elsewhere it can't stand for a sum type ([bindings.block.drop]).

## A.7 Effects, handlers and failures

```
EffectDecl    = "effect" capability_name "{" { OperationDecl } "}" .
OperationDecl = [ FailsLine ] operation_name [ TypeParams ] "(" [ ParameterList ] ")" "->" Type ";" .
CapabilityRef = capability_name [ "<" tag_name ">" ] .
HandlerDecl   = [ NeedsLine ] [ FailsLine ] "handler" handler_name "(" [ ParameterList ] ")" "->" capability_name HandlerBody .
HandlerBody   = "{" { LetStatement } { OperationImpl } [ Cleanup ] "}" .
OperationImpl = operation_name "(" [ ValueParameter { "," ValueParameter } [ "," ] ] ")" Block .
Cleanup       = "cleanup" Block .
HandlerGroupDecl = [ NeedsLine ] [ FailsLine ] "handler" handler_name "(" [ ParameterList ] ")" "{" WithStatement { WithStatement } "}" .
WithStatement = "with" [ "try" ] HandlerCall [ "for" CapabilityRef ] ";" .
WithBlock     = "with" [ "try" ] HandlerCall [ "for" CapabilityRef ] Block .
HandlerCall   = handler_name "(" [ ArgumentList ] ")" | MachineRun .
FailExpr      = "fail" Expression .
FailStatement = FailExpr ";" .
MarkedCall = TryExpr | CatchExpr .
TryExpr    = "try" ( Call | CatchCall ) [ "else" FunctionValue ] .
CatchExpr   = CatchCall | CatchBlock .
CatchCall   = "catch" [ "<" FailureList ">" ] Call .
CatchBlock  = "catch" Block .
FailureList = Type { "|" Type } .
```

From: `EffectDecl` 11.2, `OperationDecl` 11.2, `CapabilityRef` 11.3, `HandlerDecl` 11.5, `HandlerBody` 11.5, `OperationImpl` 11.5, `Cleanup` 11.5, `HandlerGroupDecl` 11.6a, `WithStatement` 11.6, `WithBlock` 11.6, `HandlerCall` 11.6, `FailExpr` 12.4, `FailStatement` 12.4, `MarkedCall` 12.5, `TryExpr` 12.5, `CatchExpr` 12.6, `CatchCall` 12.6, `CatchBlock` 12.6, `FailureList` 12.6.

`with handler() for Capability<Tag>;` puts a handler in place for a tagged capability (11.6). `try call else (error) => value` is a `TryExpr` with `else` ([failures.try.else]). `catch { ... }` is a `CatchBlock` (12.6).

## A.8 Machines

```
MachineDecl = [ NeedsLine ] "machine" type_name "(" [ ParameterList ] ")" "->" MachineType MachineBody .
MachineType = "Machine" "<" Type "," Type "," Type ">" .
MachineBody = "{" [ Initial ] State { State } "}" .
Initial = "initial" Block .
State       = StartState | PlainState | FinalState .
StartState  = "start" "state" type_name StateBody .
PlainState  = "state" type_name [ StateFields ] StateBody .
FinalState  = "final" "state" type_name ";" .
StateFields = "{" FieldDecl { "," FieldDecl } [ "," ] "}" .
StateBody   = "{" [ Work ] { After } { On } "}" .
On = "on" Pattern [ "when" Expression ] "=>" Outcome ";" .
Outcome    = Transition | Rejection | MatchExpr .
Transition = ( Target | "stay" ) [ SetClause ] .
Target     = type_name [ "{" FieldInit { "," FieldInit } [ "," ] "}" ] .
SetClause  = "set" "{" FieldInit { "," FieldInit } [ "," ] "}" .
Rejection  = "reject" Expression .
Work = "work" "catch" Call "{" Arm { "," Arm } [ "," ] "}" .
After = "after" Expression "=>" Outcome ";" .
MachineRun = type_name "." "run" "(" ")" .
```

From: `MachineDecl` 13.1, `MachineType` 13.1, `MachineBody` 13.1, `Initial` 13.2, `State` 13.3, `StartState` 13.3, `PlainState` 13.3, `FinalState` 13.3, `StateFields` 13.3, `StateBody` 13.3, `On` 13.4, `Outcome` 13.5, `Transition` 13.5, `Target` 13.5, `SetClause` 13.5, `Rejection` 13.5, `Work` 13.7, `After` 13.8, `MachineRun` 13.11.

The words of 5.8 are keywords only inside a `machine` block ([names.keyword.contextual]).

## A.9 Tests

```
TestDecl = [ "integration" ] "test" string_lit TestBody .
TestBody = "{" { Statement | CheckStatement } "}" .
SuiteDecl      = [ NeedsLine ] "suite" pascal_name [ "(" ParameterList ")" ] "{" { SuiteCase } "}" .
SuiteCase      = string_lit TestBody .
CheckStatement = "check" pascal_name [ "(" CheckArgument { "," CheckArgument } [ "," ] ")" ] ";" .
CheckArgument  = Expression | GeneratedArgument .
GeneratedArgument = "any" ( RangePattern | Type ) .
```

From: `TestDecl` 18.2, `TestBody` 18.2, `SuiteDecl` 18.5, `SuiteCase` 18.5, `CheckStatement` 18.5, `CheckArgument` 18.5, `GeneratedArgument` 18.7.

These forms appear only in test files ([host.test.form], [host.test.suite]), where `test`, `integration`, `suite`, `check` and `any` are keywords ([names.keyword.test_files]). A test or suite declaration ends at its closing `}` ([lexical.end.test_declaration]). `any` in a `GeneratedArgument` asks for generated values (18.7).

## A.10 Project and module files

```
BuildFile     = { ImportDecl } BuildItem { BuildItem } .
BuildItem     = TypeDecl | BuildFunction .
BuildFunction = "fn" ( "project" | "module" ) "(" ")" "->" Type "{" "return" BuildValue ";" "}" .
BuildValue    = RecordValue | VariantValue | ArrayValue | string_lit | int_lit | float_lit | decimal_lit .
```

From: `BuildFile` 4.6, `BuildItem` 4.6, `BuildFunction` 4.6, `BuildValue` 4.6.

`project.tero` and every `mod.tero` have this form ([modules.file.build]). `project` and `module` are keywords only there ([names.keyword.build_files]).

## A.11 Open productions

Every name that a production uses is defined, and every form that the chapters use has a production. No production is Open.
