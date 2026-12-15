# 19. Standard modules

Status: Open.

A standard module ships with the compiler, and a program imports its names. This chapter states the standard modules `"@tero/host"` and `"@tero/json"`. `"@tero/build"` is in 17.17, and `"@tero/test"` in chapter 18. The prelude, which needs no import, is in chapter 17.

## 19.1 Standard modules and host capabilities

Status: Provisional.

[library.standard.modules] **Provisional.** The standard modules are `"@tero/build"` (17.17), `"@tero/host"` (19.1 to 19.8), `"@tero/json"` (19.9) and `"@tero/test"` (chapter 18). A module lists each one it imports in its `uses` ([modules.uses.list]).

[library.standard.conventions] **Provisional.** The conventions of 17.1 apply to the functions of the standard modules: [prelude.library.namespace], [prelude.library.tables], [prelude.library.tiers], [prelude.library.function_values] and [prelude.library.out_of_range]. A capability's operations are given by its `effect` declaration and by a table with the same tiers. An operation without a `fails` line can't fail ([capabilities.effect.fails]).

[host.module.contents] **Provisional.** `"@tero/host"` declares the host capabilities `Clock` (16.1), `Console`, `Args`, `Env`, `Fs`, `Http`, `Net` and `Random`, the types that their operations use, and the real handlers of these capabilities and of `Tasks`. `Tasks` itself is built in and in the prelude ([prelude.tasks.operations]). There's no database capability: database drivers are packages written over `Net` ([host.net.purpose]).

[host.native.handlers] **Provisional.** For each capability, `"@tero/host"` declares a real handler named as [host.entry.handler_names] states: `native_clock()`, `native_tasks()`, `native_console()`, `native_args()`, `native_env()`, `native_fs()`, `native_http()`, `native_net()` and `native_random()`. Each takes no parameters, and its setup can't fail. Only an entry point puts them in place ([host.entry.real_handlers], [host.test.real_handlers]).

[host.fake.handlers] **Provisional.** For each capability, `"@tero/test"` declares a fake ([host.test.fakes]) with the parameters that the capability's section states. `fake_clock(start: Instant)` and `fake_tasks()` are in chapter 18.

[host.operation.generic] **Provisional.** The operations `Fs.fold_lines`, `Random.shuffle` and `Random.pick` take type parameters, written after the operation's name as for a function: `pick<T>(items: Array<T>) -> Option<T>;`. The form is [capabilities.operation.generic]. Whether an effect declaration itself can take type parameters is [capabilities.effect.generic].

[host.text.invalid_utf8] **Provisional.** Text that comes from the host is a `String`, so it must be valid UTF-8. In arguments, environment variables and file names, a byte sequence that isn't valid UTF-8 is replaced by U+FFFD. A file's contents that aren't valid UTF-8 fail with `FsFailure.NotText` ([host.fs.text]). *Note:* a program must not stop on a strange file name, but corrupted contents are a failure that the program can report.

```tero
// Valid
from "@tero/host" import { Console, Fs, FsFailure, native_console, native_fs };

needs Console, Fs
fails FsFailure
fn print_file(path: String) -> Unit {
  let text = try Fs.read_text(path);
  Array.each(String.lines(text), (line) => Console.print(line));
}

fn main() -> ExitCode {
  with native_console();
  with native_fs();
  let printed = catch print_file("notes.txt");
  return match Result.is_ok(printed) {
    true => ExitCode.Success,
    false => ExitCode.Failure { code: 1i },
  };
}
```

```tero
// Invalid: [host.entry.real_handlers]
from "@tero/host" import { Console, native_console };

fn greet() -> Unit {
  with native_console();
  Console.print("hello");
}
```

## 19.2 Console

Status: Provisional.

```tero
effect Console {
  print(text: String) -> Unit;
  print_error(text: String) -> Unit;
  write(text: String) -> Unit;
  write_error(text: String) -> Unit;
  read_line() -> Option<String>;
}
```

| Operation | Meaning | Tier |
|---|---|---|
| `print(text: String) -> Unit` | `text` and a line break to standard output | Core |
| `print_error(text: String) -> Unit` | `text` and a line break to standard error | Core |
| `write(text: String) -> Unit` | `text` to standard output, without a line break | Common |
| `write_error(text: String) -> Unit` | `text` to standard error, without a line break | Nice |
| `read_line() -> Option<String>` | the next line of standard input ([host.console.read_line]) | Core |

[host.console.operations] **Provisional.** `"@tero/host"` declares the `Console` capability above.

[host.console.no_fail] **Provisional.** The `Console` operations can't fail. When standard output or standard error is a pipe that the reader closed, the program ends quietly with exit status 0, as a Unix tool does on SIGPIPE. Any other write error is a defect. *Note:* a `try` on every print adds noise for a case that a program can't fix.

[host.console.read_line] **Provisional.** `Console.read_line()` gives the next line of standard input without its `"\n"` or `"\r\n"`. A last line without a line break is still a line. At the end of the input it gives `Option.None`.

[host.console.fake] **Provisional.** `fake_console(input: Array<String>)` gives the items of `input` to `Console.read_line`, one per call in order, and then `Option.None`. It keeps what the program writes, so that a check of `"@tero/test"` can read it ([host.test.outcomes]).

## 19.3 Args and Env

Status: Provisional.

```tero
effect Args {
  all() -> Array<String>;
  program() -> String;
}

effect Env {
  get(name: String) -> Option<String>;
  all() -> Map<String, String>;
  current_directory() -> String;
}
```

| Operation | Meaning | Tier |
|---|---|---|
| `Args.all() -> Array<String>` | the command-line arguments, without the program name | Core |
| `Args.program() -> String` | the program name, as it was started | Nice |
| `Env.get(name: String) -> Option<String>` | the environment variable `name` | Core |
| `Env.all() -> Map<String, String>` | every environment variable, by name ([host.env.operations]) | Common |
| `Env.current_directory() -> String` | the working directory | Common |

[host.args.operations] **Provisional.** `"@tero/host"` declares the `Args` capability above. The arguments are read with `Args.all()`. There's no `Args.list`. Parsing flags is the work of a package.

[host.env.operations] **Provisional.** `"@tero/host"` declares the `Env` capability above. `Env.all()` gives the variables in the code point order of their names ([prelude.string.order]).

[host.env.no_set] **Provisional.** There's no operation that changes an environment variable or the working directory. *Note:* values are immutable, and a change to the whole process isn't safe while tasks run concurrently.

[host.args.fake] **Provisional.** `fake_args(arguments: Array<String>)` gives `arguments` to `Args.all()`, and `""` to `Args.program()`. `fake_env(variables: Map<String, String>, directory: String)` gives `variables` to `Env.get` and `Env.all`, and `directory` to `Env.current_directory()`.

```tero
// Valid
from "@tero/host" import { Args, Env };

needs Args, Env
fn target_name() -> String {
  let fallback = Option.value_or(Env.get("TARGET"), "world");
  return Option.value_or(Array.first(Args.all()), fallback);
}
```

## 19.4 Fs

Status: Provisional.

```tero
type FsFailure =
  | NotFound { path: String }
  | Denied { path: String }
  | AlreadyExists { path: String }
  | NotADirectory { path: String }
  | IsADirectory { path: String }
  | NotEmpty { path: String }
  | NotText { path: String }
  | Broken { path: String, reason: String };

type FileKind =
  | File
  | Directory
  | Link
  | Other;

type FileInfo = {
  kind: FileKind,
  size: Int,
  modified: Instant,
};

effect Fs {
  fails FsFailure
  read_text(path: String) -> String;
  fails FsFailure
  write_text(path: String, text: String) -> Unit;
  fails FsFailure
  append_text(path: String, text: String) -> Unit;
  fails FsFailure
  open(path: String) -> ReadFile;
  fails FsFailure
  read_line(file: ReadFile) -> Option<String>;
  close(file: ReadFile) -> Unit;
  fails FsFailure
  create(path: String) -> WriteFile;
  fails FsFailure
  write(file: WriteFile, text: String) -> Unit;
  fails FsFailure
  close_write(file: WriteFile) -> Unit;
  fails FsFailure
  info(path: String) -> Option<FileInfo>;
  fails FsFailure
  exists(path: String) -> Bool;
  fails FsFailure
  list(path: String) -> Array<String>;
  fails FsFailure
  create_directory(path: String) -> Unit;
  fails FsFailure
  remove_file(path: String) -> Unit;
  fails FsFailure
  remove_directory(path: String) -> Unit;
  fails FsFailure
  remove_tree(path: String) -> Unit;
  fails FsFailure
  rename(from: String, to: String) -> Unit;
  fails FsFailure
  copy(from: String, to: String) -> Unit;
  fails FsFailure
  fold_lines<A>(path: String, initial: A, combine: (A, String) => A) -> A;
}
```

`ReadFile` and `WriteFile` are opaque types of `"@tero/host"` ([host.fs.handles]).

| Operation | Meaning | Tier |
|---|---|---|
| `read_text(path: String) -> String` | the whole file as UTF-8 text ([host.fs.text]) | Core |
| `write_text(path: String, text: String) -> Unit` | creates or replaces the file with `text` | Core |
| `append_text(path: String, text: String) -> Unit` | adds `text` at the end of the file; creates it when needed | Common |
| `open(path: String) -> ReadFile` | opens the file to read it line by line ([host.fs.lines]) | Core |
| `read_line(file: ReadFile) -> Option<String>` | the next line, or `Option.None` at the end | Core |
| `close(file: ReadFile) -> Unit` | closes the file; can't fail | Core |
| `create(path: String) -> WriteFile` | opens the file for writing, replacing it ([host.fs.write_handles]) | Common |
| `write(file: WriteFile, text: String) -> Unit` | writes `text` | Common |
| `close_write(file: WriteFile) -> Unit` | flushes, then closes; fails when the flush fails | Common |
| `info(path: String) -> Option<FileInfo>` | facts about what is at `path`, or `Option.None` when nothing is ([host.fs.info]) | Common |
| `exists(path: String) -> Bool` | something is at `path` | Core |
| `list(path: String) -> Array<String>` | the names in a directory ([host.fs.directories]) | Core |
| `create_directory(path: String) -> Unit` | creates a directory and its missing parents | Core |
| `remove_file(path: String) -> Unit` | removes a file | Core |
| `remove_directory(path: String) -> Unit` | removes an empty directory | Common |
| `remove_tree(path: String) -> Unit` | removes a directory and all it holds | Common |
| `rename(from: String, to: String) -> Unit` | moves or renames a file or directory | Common |
| `copy(from: String, to: String) -> Unit` | copies a file | Common |
| `fold_lines<A>(path: String, initial: A, combine: (A, String) => A) -> A` | `combine` applied to each line, with no handle to close | Nice |

[host.fs.operations] **Provisional.** `"@tero/host"` declares `FsFailure`, `FileKind`, `FileInfo`, `ReadFile`, `WriteFile` and the `Fs` capability above. Every operation except `close` can fail with `FsFailure`.

[host.fs.paths] **Provisional.** A path is a `String`. A relative path is read from the working directory. A program joins paths with interpolation: `"{directory}/{name}"`. *Note:* a `Path` type with `join`, `parent`, `name` and `extension` is a candidate if programs show path bugs.

[host.fs.text] **Provisional.** `Fs.read_text` reads the whole file as UTF-8 and fails with `FsFailure.NotText` when it isn't valid UTF-8. `Fs.write_text` creates the file, or replaces what it holds. `Fs.append_text` creates the file when it doesn't exist. A missing file fails with `FsFailure.NotFound`, a missing permission with `FsFailure.Denied`, and a directory where a file is expected with `FsFailure.IsADirectory`. Another error of the host fails with `FsFailure.Broken`, with the host's reason.

[host.fs.lines] **Provisional.** A program reads a file line by line in one of two ways. `Fs.open` gives a `ReadFile`, `Fs.read_line` gives each line in turn, and `Fs.close` closes it. A program that holds a `ReadFile` in a handler closes it in the handler's `cleanup` block. `Fs.fold_lines` opens the file, applies `combine` to each line in order, and closes it, so no handle can stay open. Both give each line without its `"\n"` or `"\r\n"`, give a last line without a line break as a line, and fail with `FsFailure.NotText` at a line that isn't valid UTF-8. A `read_line` after `close` on the same `ReadFile` is a defect.

[host.fs.write_handles] **Provisional.** `Fs.create` opens a file for writing and replaces what it holds. `Fs.write` adds text to it. `Fs.close_write` writes what's still buffered and closes the file, and it fails when that write fails. A `write` after `close_write` on the same `WriteFile` is a defect. Text written to a `WriteFile` that is never closed with `close_write` may be lost.

[host.fs.handles] **Provisional.** `ReadFile` and `WriteFile` are opaque types of `"@tero/host"`. A program gets their values only from `Fs.open` and `Fs.create`, and can't read their fields.

[host.fs.info] **Provisional.** `Fs.info` gives `Option.None` when nothing is at `path`. It doesn't follow a symbolic link: for a link, `kind` is `FileKind.Link`. `size` is in bytes, and `modified` is the time of the last change. `Fs.exists` gives `true` for anything at `path`, including a link.

[host.fs.directories] **Provisional.** `Fs.list` gives the names of the entries of a directory, without the directory's path, without `.` and `..`, in code point order. `Fs.create_directory` creates the missing parents too, and it doesn't fail when the directory exists. It fails with `FsFailure.AlreadyExists` when a file is at `path`. `Fs.remove_directory` fails with `FsFailure.NotEmpty` for a directory that holds entries. `Fs.copy` copies a file only, and fails with `FsFailure.IsADirectory` for a directory.

[host.fs.fake] **Provisional.** `fake_fs(files: Map<String, String>)` holds the files of `files`, by path, with their text. The directories of a fake are the parents of its file paths. The operations change only the fake's files.

```tero
// Valid
from "@tero/host" import { Fs, FsFailure };

needs Fs
fails FsFailure
fn count_errors(path: String) -> Int {
  return try Fs.fold_lines(
    path,
    0i,
    (count, line) => match String.contains(line, "ERROR") {
      true => count + 1i,
      false => count,
    },
  );
}
```

```tero
// Valid
from "@tero/host" import { Fs, FsFailure };

effect LogLines {
  fails FsFailure
  next() -> Option<String>;
}

needs Fs
fails FsFailure
handler log_file(path: String) -> LogLines {
  let file = try Fs.open(path);

  next() {
    return try Fs.read_line(file);
  }

  cleanup {
    Fs.close(file);
  }
}
```

## 19.5 Http

Status: Provisional.

```tero
type Method =
  | Get
  | Head
  | Post
  | Put
  | Patch
  | Delete
  | Options;

type Header = {
  name: String,
  value: String,
};

type Request = {
  method: Method,
  url: String,
  headers: Array<Header>,
  body: String,
};

type Response = {
  status: Int,
  headers: Array<Header>,
  body: String,
};

type HttpFailure =
  | InvalidUrl { url: String }
  | Unreachable { url: String, reason: String }
  | Broken { url: String, reason: String };

type ServeFailure =
  | PortInUse { port: Int }
  | Denied { port: Int };

type Url = brand String;

effect Http {
  fails HttpFailure
  send(request: Request) -> Response;
  fails HttpFailure
  get(url: String) -> Response;
  fails HttpFailure
  post(url: String, content_type: String, body: String) -> Response;
  fails HttpFailure
  post_form(url: String, fields: Map<String, String>) -> Response;
  fails ServeFailure
  serve(port: Int, handle: (Request) => Response) -> Unit;
}
```

| Operation | Meaning | Tier |
|---|---|---|
| `send(request: Request) -> Response` | sends any request; a response with any status is a success ([host.http.status]) | Core |
| `get(url: String) -> Response` | `send` with `Method.Get`, no headers and an empty body | Core |
| `post(url: String, content_type: String, body: String) -> Response` | `send` with `Method.Post`, a `Content-Type` header and `body` | Common |
| `post_form(url: String, fields: Map<String, String>) -> Response` | `post` with `fields` as a form body ([host.http.client]) | Nice |
| `serve(port: Int, handle: (Request) => Response) -> Unit` | serves HTTP on `port` until the program stops ([host.http.serve]) | Core |

| Function | Meaning | Tier |
|---|---|---|
| `fn Request.header(request: Request, name: String) -> Option<String>` | the value of the first header named `name`, ignoring ASCII case ([host.http.headers]) | Core |
| `fn Response.header(response: Response, name: String) -> Option<String>` | the value of the first header named `name`, ignoring ASCII case | Core |
| `fn Response.text(status: Int, body: String) -> Response` | a response with `Content-Type: text/plain; charset=utf-8` | Common |
| `fn Response.json(status: Int, body: String) -> Response` | a response with `Content-Type: application/json` | Common |
| `fn Request.path(request: Request) -> String` | the `url` without its query and fragment ([host.http.request]) | Common |
| `fn Request.query(request: Request, name: String) -> Option<String>` | the first query value for `name`, percent-decoded | Common |
| `fn Url.encode_component(text: String) -> String` | `text` with percent-encoding ([host.http.url]) | Common |
| `fn Url.decode_component(text: String) -> Option<String>` | `text` with percent-encoding removed | Common |

[host.http.module] **Provisional.** The `Http` capability, its types and the server are in `"@tero/host"`. There's no `"@tero/http"` module, and importing it is a compile error ([modules.uses.check]).

[host.http.operations] **Provisional.** `"@tero/host"` declares `Method`, `Header`, `Request`, `Response`, `HttpFailure`, `ServeFailure`, `Url` and the `Http` capability above. One `Request` type serves both the client and the server.

[host.http.status] **Provisional.** A status is an `Int`. Every response is a success of `Http.send`, `Http.get`, `Http.post` and `Http.post_form`, whatever its status: a `404i` is an answer, not a failure. They fail only when no response comes: `HttpFailure.InvalidUrl` for a URL that can't be read, `HttpFailure.Unreachable` when no connection can be made, and `HttpFailure.Broken` when the exchange breaks after it starts, or when the response body isn't valid UTF-8.

[host.http.headers] **Provisional.** Headers are an `Array<Header>`, which keeps their order and repeated names, such as several `Set-Cookie` headers. `Request.header` and `Response.header` compare names without regard to ASCII case.

[host.http.request] **Provisional.** The `url` of a request that a program sends is an absolute URL. The `url` of a request that `Http.serve` receives is its path and query: `"/invoices?page=2"`. `Request.path` gives `url` without the query and the fragment. `Request.query` gives the first value of `name` in the query, percent-decoded, or `Option.None`. Bodies are text. In a request body that the server receives, bytes that aren't valid UTF-8 are replaced by U+FFFD.

[host.http.client] **Provisional.** `Http.get` sends `Method.Get` with no headers and an empty body. `Http.post` sends `Method.Post` with a `Content-Type` header of `content_type` and `body`. `Http.post_form` sends `Method.Post` with `Content-Type: application/x-www-form-urlencoded` and the fields percent-encoded in map order.

[host.http.time_limit] **Provisional.** No HTTP operation takes a time limit. A program limits a call with `Tasks.within` ([prelude.tasks.operations]). The real handler gives up a connection that isn't made within 30 seconds, with `HttpFailure.Unreachable`.

[host.http.serve] **Provisional.** `Http.serve(port, handle)` serves as [host.entry.server] and [host.entry.requests] state. It fails with `ServeFailure.PortInUse` when another program has the port, and with `ServeFailure.Denied` when the host doesn't allow the program to use it. Once it serves, it ends only when the program stops.

[host.http.url] **Provisional.** `Url` is a brand of `String` that holds URL text. `Url.encode_component` percent-encodes the UTF-8 bytes of every code point except `A` to `Z`, `a` to `z`, `0` to `9`, `-`, `_`, `.` and `~`. `Url.decode_component` gives `Option.None` for a `%` that isn't followed by two hexadecimal digits, and for bytes that aren't valid UTF-8. *Note:* `Request.url` is a `String`, as paths are ([host.fs.paths]).

[host.http.fake] **Provisional.** `fake_http(handle: (Request) => Response)` answers each client operation with `handle` and never fails. A test of a server calls the program's handling function directly.

```tero
// Valid
from "@tero/host" import { Http, Request, Response, native_http };

fn handle(request: Request) -> Response {
  return match Request.path(request) {
    "/health" => Response.text(200i, "ok"),
    _ => Response.text(404i, "not found"),
  };
}

fn main() -> ExitCode {
  with native_http();
  let served = catch Http.serve(8_080i, (request) => handle(request));
  return match Result.is_ok(served) {
    true => ExitCode.Success,
    false => ExitCode.Failure { code: 1i },
  };
}
```

```tero
// Invalid: [host.http.module]
from "@tero/http" import { Request, Response };

fn handle(request: Request) -> Response {
  return Response.text(200i, Request.path(request));
}
```

## 19.6 Net and Bytes

Status: Open.

```tero
type NetFailure =
  | Unreachable { host: String, port: Int, reason: String }
  | Closed
  | Broken { reason: String };

type Security =
  | Plain
  | Tls;

type ByteOrder =
  | BigEndian
  | LittleEndian;

effect Net {
  fails NetFailure
  connect(host: String, port: Int, security: Security) -> Connection;
  fails NetFailure
  start_tls(connection: Connection, host: String) -> Connection;
  fails NetFailure
  send(connection: Connection, data: Bytes) -> Unit;
  fails NetFailure
  receive(connection: Connection, most: Int) -> Option<Bytes>;
  close(connection: Connection) -> Unit;
  fails NetFailure
  listen(port: Int) -> Listener;
  fails NetFailure
  accept(listener: Listener) -> Connection;
  close_listener(listener: Listener) -> Unit;
}
```

`Connection`, `Listener` and `Bytes` are opaque types of `"@tero/host"` ([host.net.handles], [host.bytes.type]).

| Operation | Meaning | Tier |
|---|---|---|
| `connect(host: String, port: Int, security: Security) -> Connection` | a TCP connection, with TLS for `Security.Tls` ([host.net.tls]) | Core |
| `start_tls(connection: Connection, host: String) -> Connection` | the connection, upgraded to TLS | Common |
| `send(connection: Connection, data: Bytes) -> Unit` | sends all of `data` | Core |
| `receive(connection: Connection, most: Int) -> Option<Bytes>` | up to `most` bytes, or `Option.None` when the other side closed ([host.net.receive]) | Core |
| `close(connection: Connection) -> Unit` | closes the connection; can't fail | Core |
| `listen(port: Int) -> Listener` | starts to accept TCP connections on `port` ([host.net.server]) | Nice |
| `accept(listener: Listener) -> Connection` | waits for the next connection | Nice |
| `close_listener(listener: Listener) -> Unit` | stops accepting connections; can't fail | Nice |

| Function | Meaning | Tier |
|---|---|---|
| `fn Bytes.from_string(text: String) -> Bytes` | the UTF-8 encoding of `text` | Core |
| `fn Bytes.to_string(data: Bytes) -> Option<String>` | the text, or `Option.None` when `data` isn't valid UTF-8 | Core |
| `fn Bytes.length(data: Bytes) -> Int` | the number of bytes | Core |
| `fn Bytes.get(data: Bytes, index: Int) -> Option<Int>` | the byte at `index`, as an Int from 0 to 255 | Core |
| `fn Bytes.slice(data: Bytes, start: Int, end: Int) -> Bytes` | the bytes from `start` up to `end`, clamped ([host.bytes.functions]) | Core |
| `fn Bytes.concat(data: Bytes, other: Bytes) -> Bytes` | `data`, then `other` | Core |
| `fn Bytes.from_array(items: Array<Int>) -> Option<Bytes>` | the bytes, or `Option.None` when an item is outside 0 to 255 | Common |
| `fn Bytes.read_int(data: Bytes, index: Int, size: Int, order: ByteOrder) -> Option<Int>` | the Int in `size` bytes at `index` ([host.bytes.integers]) | Common |
| `fn Bytes.from_int(value: Int, size: Int, order: ByteOrder) -> Bytes` | `value` in `size` bytes | Common |

[host.net.purpose] **Provisional.** `"@tero/host"` has a minimal TCP client with TLS, so that packages written in Tero, such as database drivers, can speak network protocols. *Note:* packages can't call C ([host.reach.foreign]).

[host.net.operations] **Provisional.** `"@tero/host"` declares `NetFailure`, `Security`, `ByteOrder`, `Connection`, `Listener`, `Bytes` and the `Net` capability above. `connect` fails with `NetFailure.Unreachable` when no connection can be made. An operation on a connection that either side closed fails with `NetFailure.Closed`. Another error fails with `NetFailure.Broken`, with the host's reason.

[host.net.handles] **Provisional.** `Connection` and `Listener` are opaque types. A program gets their values only from the `Net` operations. A `Connection` given to `start_tls` must not be used again: a later use is a defect. A program that holds a connection in a handler closes it in the handler's `cleanup` block.

[host.net.tls] **Provisional.** With `Security.Tls`, and after `start_tls`, the connection checks the server's certificate against the host's trusted roots and against `host`. A certificate that fails the check fails with `NetFailure.Broken`. *Note:* `start_tls` serves protocols that upgrade a plain connection, such as PostgreSQL's `SSLRequest` and SMTP's `STARTTLS`.

[host.net.receive] **Provisional.** `receive` waits until at least one byte arrives, and gives from 1 to `most` bytes. It gives `Option.None` when the other side closed the connection. A `most` below `1i` is a defect.

[host.net.server] **Provisional.** `listen` fails with `NetFailure.Broken` when the port is in use or not allowed. `accept` waits for the next client and gives its connection. UDP isn't provided.

[host.net.fake] **Open.** The parameters of `fake_net`, and how it models the other side of a connection.

[host.bytes.type] **Provisional.** `Bytes` is an immutable sequence of bytes in `"@tero/host"`. It isn't in the prelude. HTTP bodies and file contents are `String`. *Note:* an `Array<Int>` takes 8 bytes for each byte. Byte bodies and `Fs.read_bytes` are candidates when a need is shown.

[host.bytes.functions] **Provisional.** `Bytes.get` gives `Option.None` outside the data. `Bytes.slice` clamps as `Array.slice` does ([prelude.array.clamp]).

[host.bytes.integers] **Provisional.** `Bytes.read_int(data, index, size, order)` reads `size` bytes from `index` in big-endian or little-endian order. Sizes 1, 2 and 4 read a value of 0 or more, and size 8 reads a two's complement `Int`. It gives `Option.None` when the bytes go past the end. `Bytes.from_int(value, size, order)` writes `value` in `size` bytes. A size other than 1, 2, 4 or 8 is a defect, and so is a value that doesn't fit in `size` bytes as `read_int` reads them.

```tero
// Valid
from "@tero/host" import { Bytes, ByteOrder };

fn frame(payload: Bytes) -> Bytes {
  let length = Bytes.from_int(Bytes.length(payload), 4i, ByteOrder.BigEndian);
  return Bytes.concat(length, payload);
}
```

## 19.7 Random

Status: Provisional.

```tero
effect Random {
  int(start: Int, end: Int) -> Int;
  float() -> Float;
  bool() -> Bool;
  bytes(count: Int) -> Bytes;
  shuffle<T>(items: Array<T>) -> Array<T>;
  pick<T>(items: Array<T>) -> Option<T>;
  uuid() -> String;
}
```

| Operation | Meaning | Tier |
|---|---|---|
| `int(start: Int, end: Int) -> Int` | from `start` up to but not including `end` ([host.random.range]) | Core |
| `float() -> Float` | from `0.0f` up to but not including `1.0f` | Core |
| `bool() -> Bool` | `true` or `false` | Common |
| `pick<T>(items: Array<T>) -> Option<T>` | one item, or `Option.None` for an empty array | Common |
| `shuffle<T>(items: Array<T>) -> Array<T>` | the items in a random order | Common |
| `bytes(count: Int) -> Bytes` | `count` random bytes, for tokens and keys | Common |
| `uuid() -> String` | the text of a random version 4 UUID | Nice |

[host.random.operations] **Provisional.** `"@tero/host"` declares the `Random` capability above. Every value is equally likely: each Int of the range, each item of `pick`, each order of `shuffle`. `uuid` gives lower-case text in the form `xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`.

[host.random.range] **Provisional.** `Random.int(start, end)` doesn't include `end`, as `Array.range` ([prelude.array.range]). An `end` at or before `start` is a defect, and so is a negative `count` for `Random.bytes`. *Note:* an empty range is a bug, not an absent value.

[host.random.native] **Provisional.** `native_random()` takes its values from a secure random source of the operating system.

[host.random.fake] **Provisional.** `fake_random(seed: Int)` gives values that depend only on `seed`: the same seed and the same calls give the same values.

```tero
// Valid
from "@tero/host" import { Random };

needs Random
fn roll_die() -> Int {
  return Random.int(1i, 7i);
}
```

## 19.8 Clock and Tasks

Status: Provisional.

`Clock` is in 16.1 ([host.clock.capability]). `Tasks` is built in (chapter 14, [prelude.tasks.operations]). Their real handlers `native_clock()` and `native_tasks()` are in `"@tero/host"` ([host.native.handlers]), and their fakes `fake_clock(start)` and `fake_tasks()` in `"@tero/test"` ([host.test.fakes]).

## 19.9 JSON

Status: Provisional.

```tero
type Json =
  | Null
  | Bool { value: Bool }
  | Number { value: Decimal }
  | Text { value: String }
  | List { items: Array<Json> }
  | Object { fields: Map<String, Json> };

type JsonFailure =
  | Syntax { line: Int, column: Int, reason: String }
  | Mismatch { path: String, expected: String }
  | Missing { path: String }
  | UnknownVariant { path: String, name: String };
```

| Function | Meaning | Tier |
|---|---|---|
| `fails JsonFailure fn Json.parse(text: String) -> Json` | RFC 8259 text as a tree ([json.parse.failure]) | Core |
| `fn Json.encode(json: Json) -> String` | compact text ([json.encode]) | Core |
| `fn Json.encode_pretty(json: Json) -> String` | text with a two-space indent | Common |
| `fn Json.field(json: Json, name: String) -> Option<Json>` | the field `name` of an object ([json.read]) | Common |
| `fn Json.text_field(json: Json, name: String) -> Option<String>` | the field `name`, when it's a string | Common |
| `fn Json.decimal_field(json: Json, name: String) -> Option<Decimal>` | the field `name`, when it's a number | Common |
| `fn Json.int_field(json: Json, name: String) -> Option<Int>` | the field `name`, when it's a whole number in the range of `Int` | Common |
| `fn Json.bool_field(json: Json, name: String) -> Option<Bool>` | the field `name`, when it's `true` or `false` | Common |
| `fn Json.at(json: Json, pointer: String) -> Option<Json>` | the value at a JSON Pointer | Nice |
| `fn Json.from_value<T>(value: T) -> Json` | the built-in encoding of a value ([json.codec]) | Core |
| `fails JsonFailure fn Json.to_value<T>(json: Json) -> T` | the built-in decoding of a tree | Core |
| `fails JsonFailure fn Json.decode<T>(text: String) -> T` | `Json.parse`, then `Json.to_value` | Common |
| `fn Json.write<T>(value: T) -> String` | `Json.from_value`, then `Json.encode` | Common |

[json.module] **Provisional.** `"@tero/json"` declares `Json`, `JsonFailure` and the functions in the table.

[json.tree] **Provisional.** A JSON number is a `Decimal`, so money never passes through binary floating point. A JSON object is a `Map<String, Json>` in insertion order ([prelude.map.order]): the order of the text when parsed, and the order of the map when encoded. The array variant is `List`, so that it doesn't read as the prelude type `Array`.

[json.parse.failure] **Provisional.** `Json.parse` reads text as RFC 8259 states, with any value at the top level and white space around it. It fails with `JsonFailure.Syntax` when it can't, with the line and the column of the problem, both counted from 1, the column in code points. A number that a `Decimal` can't hold fails with `JsonFailure.Syntax`, and so does an object with the same key twice. *Note:* parsing fails, and doesn't give an Option ([prelude.number.text]), because the line and the column matter.

[json.encode] **Provisional.** `Json.encode` writes no white space between tokens. It writes object fields in map order, a number as `Decimal.to_string` writes it, and a string with `"`, `\` and the control characters U+0000 to U+001F escaped, and other code points as they are. `Json.encode_pretty` puts each item and each field on its own line, indented two spaces for each level, with `": "` after each key. An empty array is `[]` and an empty object is `{}` in both.

[json.read] **Provisional.** `Json.field` gives `Option.None` when `json` isn't an object or has no field `name`. `Json.text_field`, `Json.decimal_field`, `Json.int_field` and `Json.bool_field` also give `Option.None` when the field has another kind. `Json.int_field` accepts a whole number with a zero fraction, such as `2.0`. `Json.at` reads a JSON Pointer of RFC 6901: `""` is the whole value, `/items/2/amount` goes through the field `items`, the item at index 2 and the field `amount`, and `~1` and `~0` stand for `/` and `~` in a name.

[json.codec] **Provisional.** `Json.from_value<T>` and `Json.to_value<T>` are built in for data types, as `==` is: an implementation makes them for each type `T` that the program uses, and checks them over the whole program, as it checks [types.generic.equality]. It's a compile error to fill `T` with a type that holds a function value, a `Result` or `Unit`. A program wraps such a value in its own type. *Note:* the compiler already makes a copy of a generic function for each type ([modules.program.specialise]), so the codec needs no type information at run time.

[json.codec.shape] **Provisional.** The built-in codec uses this shape:

| Tero value | JSON |
|---|---|
| record | an object, with each field under its name as written, in snake_case |
| sum type variant | an object with `"type"` set to the variant's name, and the variant's fields: `{"type": "Final", "sent_on": "2026-12-14"}`; `{"type": "NotDue"}` for a variant without fields |
| `Option<T>` | the value, or `null` for `Option.None`. A missing field decodes as `Option.None` |
| brand | its wrapped value |
| `Int` | a number. Decoding a number with a fraction that isn't zero, or out of range, fails with `JsonFailure.Mismatch` |
| `Float` | a number. NaN and the infinities encode as `null` |
| `Decimal` | a number with its scale |
| `Bool`, `String` | `true` or `false`, a string |
| time types | a string, the Temporal text ([prelude.time.text]) |
| `Array<T>`, `Set<T>` | an array |
| `Map<String, V>`, and a map keyed by a brand of `String` | an object |
| other maps | an array of `{"key": ..., "value": ...}` objects |

A variant with a field named `type` is a compile error for the codec. A set decoded from an array keeps one of each `==` item, and a map decoded from an array of entries keeps the last value of a key, as `Map.from_array` does.

[json.codec.decode] **Provisional.** `Json.to_value` fails with `JsonFailure.Mismatch` when a value has another kind than the type expects, with `JsonFailure.Missing` when a field that isn't an `Option` is absent, and with `JsonFailure.UnknownVariant` when `"type"` names no variant of the sum type. A sum type object without `"type"` is `JsonFailure.Missing` with the path of `type`. The `path` of each failure is a JSON Pointer to the value, such as `/items/2/amount`.

[json.codec.unknown_fields] **Provisional.** `Json.to_value` ignores object fields that the type doesn't have, so an API can add fields. *Note:* duplicate keys fail at parsing ([json.parse.failure]), so two parsers can't read one text in two ways.

[json.codec.opaque] **Provisional.** It's a compile error to fill `T` of `Json.to_value` or `Json.decode` with a type that holds, at any depth, an opaque type of another module ([types.opaque.build]). A program decodes a plain boundary type, then calls the module's validation function. Encoding an opaque value is allowed.

[json.codec.no_rename] **Provisional.** The codec has no renaming and no custom hook. When the shape on the wire differs from a type, the program declares a boundary type with the wire shape and converts it.

```tero
// Valid
from "@tero/json" import { Json, JsonFailure };

type NewInvoice = {
  customer: String,
  amount: Decimal,
  due_date: Date,
};

fails JsonFailure
fn read_new_invoice(body: String) -> NewInvoice {
  return try Json.decode(body);
}

fn invoice_json(invoice: NewInvoice) -> String {
  return Json.write(invoice);
}
```

```tero
// Valid
from "@tero/json" import { Json };

fn customer_name(json: Json) -> String {
  return Option.value_or(Json.text_field(json, "customer"), "unknown");
}
```

```tero
// Invalid: [json.codec.opaque]
from "billing/invoices" import { ValidInvoice };
from "@tero/json" import { Json, JsonFailure };

fails JsonFailure
fn read_invoice(body: String) -> ValidInvoice {
  return try Json.decode(body);
}
```

```tero
// Invalid: [json.codec]
from "@tero/json" import { Json };

fn rule_json(rule: Rule) -> String {
  return Json.write(rule);
}
```

*Note:* `Rule` holds a function value (6.14).