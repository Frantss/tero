{
  function terminal() {
    throw new Error("todo: terminal");
  }

  function native_clock() {
    throw new Error("todo: native_clock");
  }

  function native_fs() {
    throw new Error("todo: native_fs");
  }

  function native_http() {
    throw new Error("todo: native_http");
  }

  Object.assign(runtime.handlers, { terminal, native_clock, native_fs, native_http });
}
