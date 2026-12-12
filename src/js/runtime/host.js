{
  const { waitFor, waitForTimer } = runtime;
  const { ok, err } = runtime;

  function* terminal(evidence) {
    return {
      *print(line) {
        console.log(line);
      },
      *print_error(line) {
        console.error(line);
      },
    };
  }

  function* native_clock(evidence) {
    return {
      *now() {
        return Date.now();
      },
      *sleep(duration) {
        yield waitForTimer(duration.milliseconds);
      },
    };
  }

  function* native_fs(evidence) {
    return {
      *read_text(path) {
        try {
          return ok(require("fs").readFileSync(path, "utf8"));
        } catch (error) {
          return err(fsError(path, error));
        }
      },
      *write_text(path, text) {
        try {
          require("fs").writeFileSync(path, text, "utf8");
          return ok(undefined);
        } catch (error) {
          return err(fsError(path, error));
        }
      },
    };
  }

  function* native_http(evidence) {
    return {
      *get(url) {
        return yield waitFor(request(url));
      },
      *post(url, body) {
        return yield waitFor(request(url, body));
      },
    };
  }

  function fsError(path, error) {
    if (error && error.code === "ENOENT") return { $tag: 0, path };
    return { $tag: 1, path, reason: error instanceof Error ? error.message : String(error) };
  }

  async function request(url, body) {
    try {
      const response = await fetch(url, body === undefined ? {} : { method: "POST", body });
      return { status: response.status, body: await response.text() };
    } catch (error) {
      return { status: 0, body: error instanceof Error ? error.message : String(error) };
    }
  }

  Object.assign(runtime.handlers, { terminal, native_clock, native_fs, native_http });
}
