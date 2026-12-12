{
  function native_tasks() {
    throw new Error("todo: native_tasks");
  }

  function seeded_tasks() {
    throw new Error("todo: seeded_tasks");
  }

  function spawn_scope() {
    throw new Error("todo: spawn_scope");
  }

  function feed_from() {
    throw new Error("todo: feed_from");
  }

  Object.assign(runtime.handlers, { native_tasks, seeded_tasks, spawn_scope, feed_from });
}
