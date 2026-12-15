# 4. Modules and projects

Status: Open.

This chapter defines modules, imports, which modules a module can see, the project file, the module files and layers. Chapter 5 (names and scopes) defines how imported names enter scope. Chapter 17 (17.17) declares the types that the project file and the module files use.

## 4.1 Modules and files

Status: Draft.

```
SourceFile  = { ImportDecl } { Declaration } .
TestFile    = { ImportDecl } { Declaration | TestDecl | SuiteDecl } .
Declaration = TypeDecl | FunctionDecl | MainDecl | EffectDecl | HandlerDecl | HandlerGroupDecl
            | MachineDecl | ConstantDecl .
```

A `let` at the top level is a constant ([bindings.constant.form]). `SourceFile` is the form of a source file ([modules.file.build]). It follows from [modules.import.top]. `TestFile` is the form of a test file, which also holds the test forms of chapter 18 ([host.test.form]).

[modules.module.folder] **Approved.** A folder that holds `.tero` files is a module. All source files in one folder form one module.

[modules.module.shared] **Approved.** The files of a module see each other's declarations. A file doesn't import a declaration from its own module.

[modules.module.order] **Draft.** The order of files in a module, and the order of declarations in a file, has no meaning. Forced by [modules.module.shared]: the files of a folder have no order.

[modules.module.unique] **Draft.** Two top-level declarations of the same kind of name (chapter 5) in one module, in the same file or in different files, can't have the same name. Forced by principle 3, which rules out overloading.

[modules.file.name] **Approved.** A source file's name is `snake_case` followed by `.tero`, such as `days_overdue.tero`. Another file name is a compile error.

[modules.file.not_in_path] **Approved.** A file's name never appears in an import. The folder is the module.

[modules.file.build] **Approved.** `project.tero` is the project file and `mod.tero` is a module file (4.6). They aren't source files. Every other `.tero` file is a source file.

[modules.module.empty_folder] **Provisional.** A folder with no `.tero` files, `mod.tero` included, isn't a module. A nested folder that holds `.tero` files is a module of its own, separate from its parent folder's module.

[modules.module.gap] **Draft.** A folder that isn't a module can't hold a module. It's a compile error. Forced by [modules.visible.near] and [modules.mod.missing]: a module's visibility, layer and `uses` come from the module above it.

[modules.module.root] **Provisional.** The project root folder holds `project.tero` and no other `.tero` file. A source file or a `mod.tero` in the project root folder is a compile error.

See [host.test.form].

## 4.2 Imports

Status: Draft.

```
ImportDecl = "from" ModulePath "import" "{" ImportItem { "," ImportItem } [ "," ] "}" ";" .
ImportItem = ImportName [ "as" ImportName ] .
ImportName = snake_name | pascal_name .
```

[modules.import.top] **Approved.** Imports sit at the top of a file, before any other declaration. An import after a declaration is a compile error.

[modules.import.one_module] **Approved.** Each import names one module, source first: `from` the module path, then `import` and the names it takes.

[modules.import.by_name] **Approved.** Every name used from another module is imported explicitly, by name. There are no wildcard imports.

[modules.import.rename] **Approved.** An imported name can be renamed with `as` only when it collides with another imported name or with a declaration of the importing module ([modules.import.collision_kind]). A rename without a collision is a compile error.

[modules.import.type_namespace] **Approved.** Importing a type brings its namespace. `Invoice.days_overdue(...)` needs only `Invoice` to be imported.

[modules.import.free] **Approved.** A free function, a capability and a machine are imported by name. So are a constant and a handler: forced by [modules.visible.declarations] and [bindings.constant.form].

[modules.import.member] **Draft.** A function in a type's namespace, and a variant, can't be imported on its own. Forced by [modules.import.type_namespace] and by the rule that such names are always written qualified by their type (chapter 5).

[modules.import.collision_kind] **Provisional.** When an imported name collides with a declaration of the importing module, a program must rename the import with `as`. A collision that isn't renamed is a compile error.

[modules.import.collision_which] **Provisional.** When two imported names collide, a program must rename at least one of them with `as`. Either one may be renamed, or both.

[modules.import.repeat] **Provisional.** A module appears in one import of a file, and a name is imported once in a file. A second import of a module, or a repeated name, is a compile error at the repeat. Follows [modules.module.unique] and [types.record.field.duplicate]: a duplicate is an error.

[modules.import.unused] **Provisional.** An imported name that the file never uses is a compile error, at the name in the import. A name counts as used where it is written in the file, and an import counts only in its own file ([names.scope.import_file]). Follows [names.unused.binding].

See [prelude.name_clash].

```tero
// Valid
from "billing/invoices" import { Invoice, InvoiceId };
from "@stripe/charges" import { Charge };
```

```tero
// Valid
from "billing/invoices" import { Invoice };
from "@stripe/invoices" import { Invoice as StripeInvoice };
```

```tero
// Invalid: [modules.import.by_name]
from "billing/invoices" import *;
```

```tero
// Invalid: [modules.import.rename]
from "billing/invoices" import { Invoice as BillingInvoice };

type Reminder = { invoice: BillingInvoice };
```

```tero
// Invalid: [modules.import.top]
type Reminder = { invoice_id: InvoiceId };

from "billing/invoices" import { InvoiceId };
```

```tero
// Invalid: [modules.import.member]
from "billing/invoices" import { Invoice.days_overdue };
```

```tero
// Invalid: [modules.import.unused]
from "billing/invoices" import { Invoice, InvoiceId };

type Reminder = { invoice: Invoice };
```

## 4.3 Module paths

Status: Draft.

```
ModulePath   = string_lit .
module_path  = project_path | package_path .
project_path = snake_name { "/" snake_name } .
package_path = "@" snake_name { "/" snake_name } .
```

[modules.path.string] **Approved.** A module path is a string literal. Its text has the form `module_path`.

[modules.path.plain] **Draft.** A module path string has no interpolation and no escape. Forced by [modules.path.string]: the text of a `module_path` holds only names, `/` and `@`.

[modules.path.project] **Approved.** A project path is the folder path from the project root, with `/` between folder names, such as `"billing/invoices"`.

[modules.path.package] **Approved.** A package path starts with `@` and the package's name from the project file (4.6), followed by the folder path inside the package, such as `"@stripe/charges"`.

[modules.path.project_file] **Approved.** The path `"project"` names the project file. Only a module file (`mod.tero`) can import it ([modules.project.import]).

[modules.path.project_reserved] **Draft.** A top-level module folder named `project` is a compile error. Forced by [modules.path.project_file]: its path would also be `"project"`.

[modules.path.standard] **Approved.** A path that starts with `@tero/`, such as `"@tero/build"` (17.17) or `"@tero/host"`, names a standard module ([library.standard.modules]). A standard module isn't a package, and the project file doesn't list it.

[modules.path.tero_reserved] **Draft.** A package named `tero` is a compile error. Forced by [modules.path.standard]: `@tero` paths name standard modules.

[modules.path.folder_case] **Draft.** Each folder name in a module path is `snake_case`. Forced by [names.case.snake] in chapter 5, which gives modules `snake_case` names.

[modules.path.unknown] **Draft.** A path that names no module, or a package path whose package isn't listed in the project file, is a compile error. Forced by [modules.path.project] and [modules.path.package]: the path has nothing to refer to.

[modules.path.package_root] **Draft.** A package's name alone, such as `"@stripe"`, isn't a module path. An import from it is a compile error. Forced by [modules.module.root]: a package's root folder holds no source file. *Note:* `"@stripe"` alone is a `uses` entry ([modules.uses.list]).

[modules.path.relative] **Provisional.** A module path is absolute. A path that starts with `.`, such as `"./billing"` or `"../billing"`, is a compile error. Both forms of 4.3 are absolute, and the one-form rule applies.

```tero
// Valid
from "billing/invoices" import { Invoice };
from "@stripe/charges" import { Charge };
```

```tero
// Invalid: [modules.file.not_in_path]
from "billing/invoices/days_overdue" import { Invoice };
```

*Note:* the invalid example assumes `days_overdue.tero` is a file in `billing/invoices`, not a folder.

```tero
// Invalid: [modules.path.plain]
from "billing/{part}" import { Invoice };
```

```tero
// Invalid: [modules.path.relative]
from "./invoices" import { Invoice };
```

## 4.4 Import cycles

Status: Approved.

[modules.cycle.none] **Approved.** Modules can't import each other in a cycle. A cycle of any length is a compile error.

```tero
// Invalid: [modules.cycle.none]
// In billing/invoices:
from "billing/reminders" import { Reminder };

// In billing/reminders:
from "billing/invoices" import { Invoice };
```

## 4.5 Visibility and exports

Status: Draft.

[modules.visible.internal] **Approved.** A module is internal by default. Another module can import it only where it is visible by this section. An import of a module that isn't visible is a compile error.

[modules.visible.near] **Approved.** A module can import its children, its siblings, and the siblings of its ancestors. *Note:* this is how names in outer blocks are found. A top-level module's siblings are the other top-level modules.

[modules.visible.export] **Approved.** A module deeper than those is visible only through the `exports` of the module above it. A child of a visible module is visible when its parent's module file exports it. `mail` can import `billing/invoices` only if `billing/mod.tero` exports `"invoices"`. A child that isn't exported is internal to its parent.

[modules.visible.chain] **Draft.** An export doesn't skip levels. To make `billing/invoices/lines` visible outside `billing`, `billing` exports `"invoices"` and `billing/invoices` exports `"lines"`. Forced by [modules.visible.export]: each step down needs the parent's export.

[modules.visible.ancestor] **Draft.** A module can't import its own parent or another ancestor. Forced by [modules.visible.near], which doesn't list them.

[modules.visible.package] **Draft.** A package's top-level modules are visible to every module of the project. A deeper module of a package is visible through the exports of the package's module files, as in the project. Forced by [modules.visible.near] and [modules.visible.export], with the package's root folder as a sibling of the project's top-level modules.

[modules.visible.declarations] **Draft.** Every top-level declaration of a visible module can be imported. A declaration has no visibility of its own. Forced by [modules.export.no_names]: visibility is given to modules, not to names.

[modules.export.children] **Approved.** `exports` names child modules, each by its folder name, such as `"invoices"`. An entry that isn't the folder name of a child module, such as a path with `/`, is a compile error.

[modules.export.path] **Approved.** An importer uses the real path of an exported module: `"billing/invoices"`, never `"billing"`.

[modules.export.no_names] **Approved.** A module can't export or re-export single names. Its exports make child modules visible. They don't make a child's declarations into its own.

See [types.opaque.build].

```
billing/
  mod.tero          exports ["invoices"]
  invoices/
    invoice.tero
  pricing/
    price.tero
mail/
  mod.tero
  send.tero
```

```tero
// Valid
// In mail/send.tero:
from "billing/invoices" import { Invoice };

type Reminder = { invoice: Invoice };
```

```tero
// Valid
// In billing/invoices/invoice.tero:
from "billing/pricing" import { Price };

type Quote = { price: Price };
```

```tero
// Invalid: [modules.visible.export]
// In mail/send.tero:
from "billing/pricing" import { Price };
```

```tero
// Invalid: [modules.export.children]
// In billing/mod.tero:
from "@tero/build" import { Module };
from "project" import { Layer };

fn module() -> Module<Layer> {
  return Module {
    layer: Layer.Domain,
    uses: [],
    exports: ["invoices/lines"],
  };
}
```

## 4.6 Project and module files

Status: Open.

```
BuildFile     = { ImportDecl } BuildItem { BuildItem } .
BuildItem     = TypeDecl | BuildFunction .
BuildFunction = "fn" ( "project" | "module" ) "(" ")" "->" Type "{" "return" BuildValue ";" "}" .
BuildValue    = RecordValue | VariantValue | ArrayValue | string_lit | int_lit | float_lit | decimal_lit .
```

`project` and `module` are keywords only in these files ([names.keyword.build_files]).

### Both files

[modules.project.file] **Approved.** A project has a project file named `project.tero`, written in Tero's syntax.

[modules.project.root] **Provisional.** The folder that holds `project.tero` is the project root. Project module paths start from it ([modules.path.project]).

[modules.mod.file] **Approved.** Each module folder may have a module file named `mod.tero`, written in Tero's syntax.

[modules.build.form] **Approved.** A project file or a module file holds imports, optional type declarations, and one function with a fixed name: `fn project() -> Project<Layer>` in `project.tero`, `fn module() -> Module<Layer>` in `mod.tero`.

[modules.build.literal] **Approved.** The function's body is a single `return` of a literal. The literal is built only from records, arrays, variants, strings and numbers. It has no calls, and its only names are types and variants, imported or declared in the file.

[modules.build.no_run] **Approved.** An implementation reads the literal. Nothing in a project file or a module file runs at compile time. *Note:* compile-time execution of a program's own code is a non-goal (1.6).

[modules.build.other] **Approved.** Anything else in a project file or a module file is a compile error, such as a second function, a function with another name, a statement before the `return`, an `effect`, a `handler` or a `machine`.

[modules.build.imports] **Draft.** A project file imports only from `"@tero/build"`. A module file imports only from `"@tero/build"` and `"project"`. Forced by [modules.build.literal]: the literal needs only the types of 17.17 and the layer type.

[modules.build.apart] **Draft.** The declarations of a module file aren't declarations of its module. A source file can't see or import them. Forced by [modules.file.build]: a module file isn't a source file.

### The project file

[modules.project.type] **Approved.** `project()` returns a `Project<Layer>` (17.17): the project's `name`, its `layers` and its `packages`.

[modules.project.layer_type] **Approved.** `project.tero` declares the project's layers as a sum type named `Layer`. Each variant is one layer.

[modules.project.layer_variants] **Draft.** The variants of `Layer` have no fields, and `layers` lists each variant exactly once. Forced by [modules.layer.order]: each layer has one place in the order.

[modules.project.import] **Approved.** A module file imports the layer type with `from "project" import { Layer };`. Only module files can import the project file.

[modules.project.packages] **Approved.** `packages` lists the project's dependencies. Each `Package` gives the package's name and its version.

[modules.project.exact] **Approved.** Each dependency is pinned to an exact version. A version that isn't exact is a compile error.

[modules.project.package_unique] **Draft.** Two packages with the same name are a compile error. Forced by [modules.path.package]: the name picks one package.

[modules.project.version_form] **Open.** The form of a version string, and which strings count as exact.

[modules.project.source] **Open.** Where a package is fetched from, and how its name maps to a source.

[modules.project.name_use] **Open.** What the project's name is used for.

[modules.project.transitive] **Open.** Whether a package's own dependencies must be listed in the project file, and what happens when two packages need different versions of one package.

### Module files

[modules.mod.type] **Approved.** `module()` returns a `Module<Layer>` (17.17): the module's `layer`, its `uses` (4.7) and its `exports` (4.5).

[modules.mod.missing] **Approved.** A module without `mod.tero` takes its parent module's layer and `uses`, and exports nothing.

[modules.mod.top_level] **Provisional.** A top-level module without `mod.tero` is a compile error.

```tero
// Valid
// In project.tero:
from "@tero/build" import { Project, Package };

type Layer =
  | App
  | Adapters
  | Domain;

fn project() -> Project<Layer> {
  return Project {
    name: "reminders",
    layers: [Layer.App, Layer.Adapters, Layer.Domain],
    packages: [Package { name: "stripe", version: "2.4.1" }],
  };
}
```

```tero
// Invalid: [modules.build.literal]
// In billing/mod.tero:
from "@tero/build" import { Module };
from "project" import { Layer };

fn module() -> Module<Layer> {
  return Module {
    layer: Layer.Domain,
    uses: Array.empty<String>(),
    exports: ["invoices"],
  };
}
```

```tero
// Invalid: [modules.build.other]
// In mail/mod.tero:
from "@tero/build" import { Module };
from "project" import { Layer };

fn module() -> Module<Layer> {
  return Module { layer: Layer.Adapters, uses: ["billing"], exports: [] };
}

fn other() -> Module<Layer> {
  return Module { layer: Layer.Adapters, uses: [], exports: [] };
}
```

## 4.7 Layers and uses

Status: Draft.

[modules.layer.order] **Approved.** `layers` in the project file lists the project's layers from top to bottom.

[modules.layer.of_module] **Approved.** A module's layer is the `layer` of its module file, or its parent's layer ([modules.mod.missing]).

[modules.uses.list] **Approved.** A module's `uses` lists every module and package that it may import, including standard modules. A module entry is a project path, such as `"billing"`. A package entry is `@` and the package's name, such as `"@stripe"`. A standard module entry is its path, such as `"@tero/host"` or `"@tero/test"`; standard modules ship with the compiler and need no entry in the project file.

[modules.uses.check] **Approved.** An implementation checks each `uses` entry: it must name a module that exists and is visible to the module (4.5), a package listed in the project file, or a standard module. Another entry is a compile error.

[modules.uses.import] **Approved.** An import in a source file that names a module or a package not in the importing module's `uses` is a compile error.

[modules.layer.downward] **Approved.** A `uses` entry that names a module in a higher layer than the module's own is a compile error. A module can use modules in its own layer and in lower ones.

[modules.uses.covers] **Draft.** A module entry in `uses` also covers the modules below it that are visible through its exports. A package entry covers every visible module of the package. *Note:* in the example below, `mail` uses `"billing"` and imports `"billing/invoices"`.

[modules.uses.own] **Draft.** An import needs no `uses` entry when the imported module takes its module file from the same folder as the importing module: the nearest folder, the module's own included, that holds a `mod.tero`. *Note:* such modules share one layer and one `uses`, so an entry would only repeat it. This keeps `billing/invoices` free to import its sibling `billing/pricing`.

[modules.layer.packages] **Draft.** A package's modules, and the standard modules, belong to no layer of the project. [modules.layer.downward] doesn't apply to a package entry or a standard module entry. The package's own project file orders the layers inside it. Forced by [modules.project.layer_type]: the project's `Layer` has no variant for a package or a standard module.

### A complete project

```
project.tero
app/
  mod.tero
  main.tero
billing/
  mod.tero
  invoices/
    invoice.tero
  pricing/
    price.tero
mail/
  mod.tero
  send.tero
```

`project.tero` is the valid example in 4.6. `billing/invoices` and `billing/pricing` have no `mod.tero`, so they are in `billing`'s layer and have its `uses` ([modules.mod.missing]).

```tero
// Valid
// In billing/mod.tero:
from "@tero/build" import { Module };
from "project" import { Layer };

fn module() -> Module<Layer> {
  return Module {
    layer: Layer.Domain,
    uses: [],
    exports: ["invoices"],
  };
}
```

```tero
// Valid
// In mail/mod.tero:
from "@tero/build" import { Module };
from "project" import { Layer };

fn module() -> Module<Layer> {
  return Module {
    layer: Layer.Adapters,
    uses: ["billing", "@stripe"],
    exports: [],
  };
}
```

```tero
// Valid
// In app/mod.tero:
from "@tero/build" import { Module };
from "project" import { Layer };

fn module() -> Module<Layer> {
  return Module {
    layer: Layer.App,
    uses: ["billing", "mail"],
    exports: [],
  };
}
```

```tero
// Valid
// In mail/send.tero:
from "billing/invoices" import { Invoice };
from "@stripe/charges" import { Charge };

fn is_paid(invoice: Invoice, charge: Charge) -> Bool {
  return charge.amount == invoice.amount;
}
```

```tero
// Invalid: [modules.visible.export]
// In mail/send.tero:
from "billing/pricing" import { Price };
```

```tero
// Invalid: [modules.uses.import]
// In billing/invoices/invoice.tero:
from "@stripe/charges" import { Charge };
```

```tero
// Invalid: [modules.layer.downward]
// In billing/mod.tero:
from "@tero/build" import { Module };
from "project" import { Layer };

fn module() -> Module<Layer> {
  return Module {
    layer: Layer.Domain,
    uses: ["mail"],
    exports: ["invoices"],
  };
}
```

## 4.8 Whole-program compilation

Status: Approved.

[modules.program.whole] **Approved.** An implementation must compile the whole program together, including its dependencies.

[modules.program.specialise] **Approved.** An implementation must specialise generic code for each use. A program can't observe this.

[modules.program.drop_unused] **Approved.** An implementation must leave out code that the program never uses.

*Note:* whole-program compilation is also where an implementation checks that each `fails E` is filled with a sum type ([failures.generic.fill]).

See [host.entry.count].

## 4.9 Prelude

Status: Open.

See [prelude.contents] and [prelude.no_import].

```tero
// Valid
fn first_due(invoices: Array<Invoice>) -> Option<Invoice> {
  return Array.get(invoices, 0i);
}
```