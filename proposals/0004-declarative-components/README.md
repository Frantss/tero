# 0004 · Declarative components and typed events

**Status: Draft** · 14 December 2026

[Proposal index](../README.md) · [Project-aware extensions](../0002-checked-literals/README.md)

## Decision to explore

Can Tero support a small interactive component model using declarative HTML, ordinary function calls and machine events? Try a template adapter and one browser host operation. Measure what they buy over handwritten view constructors before adding syntax to Tero.

The programmer writes markup to describe **what is visible**, functions to decide **which components to compose**, and machines to decide **what happens next**. A component has no implicit instance or mutable state. Many components can display the same machine. A static component needs none.

Chapter 1 §1.6 puts front-end UI out of scope for now. This is an experiment to evaluate a narrow exception. Adopting browser interaction would require a separate Reference decision. Keep the JavaScript host behind a capability; the application still targets Wasm.

## The component author’s view

Two proposed `.view` files in a Tero module. Each header explicitly names a pure function and its parameters. The body is a restricted HTML tree. These are design sketches, not accepted Tero syntax.

**`action_button.view`**

```html
view action_button<E>(label: String, click: E) -> View<E>

<button type="button" on:click={click}>{label}</button>
```

**`counter_panel.view`**

```html
view counter_panel<E>(total: Int, add: View<E>, reset: View<E>) -> View<E>

<section aria-label="Counter">
  <output aria-live="polite">{total}</output>
  {add}
  {reset}
</section>
```

`E` is the event type the parent chooses. The same button can add one item, reset a counter or request a dialog. `on:click` binds a value, not a function that executes while rendering. `add` and `reset` are typed child slots. A `String` is text even if it looks like a tag. A `View<E>` inserts structure. The `Int` hole uses Tero’s normal decimal presentation.

## Interaction is Tero

The application owns the event vocabulary and the machine. The template adapter contributes `action_button` and `counter_panel`. Rendering a snapshot does not start work.

```tero
type CounterEvent =
  | Add { amount: Int }
  | Reset;

type CounterContext = {
  total: Int,
};

machine Counter() -> Machine<CounterContext, CounterEvent, Never> {
  initial {
    return CounterContext { total: 0i };
  }

  start state Counting {
    on CounterEvent.Add { amount } => stay set { total: context.total + amount };
    on CounterEvent.Reset => stay set { total: 0i };
  }
}

fn counter_view(total: Int) -> View<CounterEvent> {
  let add = action_button("Add one", CounterEvent.Add { amount: 1i });
  let reset = action_button("Reset", CounterEvent.Reset);
  return counter_panel(total, add, reset);
}

needs Counter
fails MachineEnded
fn update(counter: Address<Counter>, event: CounterEvent) -> View<CounterEvent> {
  let next = try Counter.wait(counter, event);
  return counter_view(next.context.total);
}
```

A click on “Add one” produces `CounterEvent.Add { amount: 1i }`. `Counter.wait` gives the snapshot after processing the event. `stay set` changes context without changing the state name, so comparing only state names would miss the update. `Counter.send` alone cannot provide the post-event snapshot.

The template can only read names and fields from its parameters. Put formatting, conditions, `match`, list transformations and component calls in Tero. Compose a child with a different event vocabulary by translating its events explicitly. Test whether a pure `View.map` over already constructed event values is sufficient before adding a new component-call syntax.

## One complete interaction loop

This application-specific effect is a stand-in for the browser boundary, not a proposed effect declaration for every component. It presents a view, suspends until an event arrives and returns `Option.None` when the mount closes. The controller returns the final snapshot. A test handler could supply the same events without a browser.

```tero
effect CounterUi {
  present(view: View<CounterEvent>) -> Option<CounterEvent>;
}

needs CounterUi, Counter
fails MachineEnded
fn interact(counter: Address<Counter>, view: View<CounterEvent>) -> Snapshot<Counter> {
  let event = CounterUi.present(view);
  return match event {
    Option.None => try Counter.snapshot(counter),
    Option.Some { value } => {
      let next = try update(counter, value);
      return try interact(counter, next);
    },
  };
}

needs CounterUi
fails MachineEnded
fn run_counter() -> Snapshot<Counter> {
  with Counter.run();
  let counter = Counter.start();
  let initial = try Counter.snapshot(counter);
  return try interact(counter, counter_view(initial.context.total));
}
```

The application starts the machine once, outside the render loop. `Counter.run()` owns its lifetime. The host does not store a Tero closure that captures a handler, a task or a stack pointer. In particular, `[capabilities.lambda.escape]` rules out copying React’s effectful callback pattern directly.

The loop assumes one source of updates and a machine that does not reject events. It does **not** handle background work changing the state while the host waits for a click. `snapshot` is a queued read, not a subscription. A later pilot must evaluate explicit change notification, missed updates, cancellation and cleanup before claiming general reactivity. Polling the machine every frame is not the default.

## Browser boundary

1. The proposed adapter produces a static DOM layout and typed slots. The compiler checks signatures, element and attribute positions, child types and event types. No executable expressions in HTML attributes.
2. A host mounts real elements and updates the changing text, properties and children. Start with stable positions in a fixed layout. Preserve focus and selection. Never rebuild the entire root on each click.
3. Keep typed event values in Tero-owned storage for the current presentation. The browser sends a mount ID, revision and binding ID. Resolve them against that presentation before returning an event. Do not serialize arbitrary `E` values into the DOM.
4. Retire bindings when replaced or closed, detach listeners and ignore late messages. Discard only events that genuinely target a retired binding. Exercise rapid clicks on a surviving button; define queue limits and ordering before shipping.
5. A real browser boundary needs explicit failure behaviour for mount errors, disconnection and malformed input. The example models only normal closure.

The existing web worker has no DOM. A browser experiment needs a small main-thread adapter and messages to the run worker. A static renderer can consume the same tree without creating subscriptions. A server-rendered string by itself cannot make a button interactive.

## Wasm rendering experiment

Start with compiled DOM updates for a fixed layout. The compiler can identify static elements and dynamic slots from either template spelling. In the browser, the Tero program and runtime run as Wasm in a worker. A small JavaScript adapter on the main thread owns DOM nodes and browser listeners. Application authors write Tero and markup.

For the counter, mount the section, output and buttons once. On “Add one”, the adapter forwards the binding ID. Tero resolves the event and calls `Counter.wait`. If only the total changes, send one text update for the output. Keep both button nodes and keyboard focus. If reset leaves the total at zero, send no DOM change. The host must still know when the next presentation is ready for input.

Batch updates for each presentation. Apply them in order and acknowledge the applied revision. Keep queues bounded and reject messages from a closed mount. The current worker transports program output and control messages; DOM patches and event replies need a new protocol.

**First browser check:** compare the worker with a main-thread Wasm instance using the same counter. Record input-to-paint latency, messages and bytes per update, focus retention and memory over repeated mounts. Use the result to choose where Wasm runs. Defer variable-length lists, server rendering and hydration until the fixed-layout path works.
## The next hard case: text input

A click can carry a value known at render time. An input’s next value is known only when the user types. Try a typed event constructor binding that fills one designated `String` field from the browser. Compare it with a pure `(String) => E` mapping that runs in Tero after the input arrives. A callback design must satisfy `[capabilities.lambda.escape_check]`, including its restriction on storing function parameters. Do not assume an effectful closure can be saved.

Use a live filter over a list as the test: type rapidly, reorder rows and activate a row by its stable ID. Verify that focus, selection, composition input and row identity survive. Keep edits and validation in ordinary Tero. Revisit list keys and input event shapes only with this example in hand.

## What the prototype established

The existing Wasm compiler checked the machine, composition, update and controller above against this handwritten stand-in for the two templates. It models their data only, not HTML output:

```tero
type View<E> =
  | Button { label: String, click: E }
  | Panel { total: Int, add: View<E>, reset: View<E> };

fn action_button<E>(label: String, click: E) -> View<E> {
  return View.Button { label, click };
}

fn counter_panel<E>(total: Int, add: View<E>, reset: View<E>) -> View<E> {
  return View.Panel { total, add, reset };
}
```

Changing the reset event to the string `"reset"` produced `expected View<CounterEvent>, found View<String>` at the panel call (`[types.subtype.none]`). This confirms that the existing generic type checker can enforce child event compatibility. The check used an unrelated entry point. No template parser, rendering, browser event delivery or runtime loop was executed.

## Stages and exit checks

| Stage | Evidence |
|---|---|
| 1. Ordinary Tero | Run a fake presentation sequence: add, add, reset, close. Confirm observed totals 0, 1, 2, 0 and final snapshot 0. Compare hand-built nodes with mapped components. |
| 2. Template adapter | Pass both templates through 0002’s virtual project approach. Reject bad slots, mismatched tags, unsupported attributes and event types at original source locations. Display hostile-looking text as text. |
| 3. Browser counter | Mount, click, use the keyboard, close and remount. Check focus, rapid input, stale bindings, listener cleanup and bounded memory. |
| 4. Input and lists | Exercise the filter example with dynamic payloads and reordered children. Compare external templates with an inline JSX-style alternative using the same interaction contract. |
| 5. Independent updates | Demonstrate a timer or work result updating the mounted view without input. Decide whether the required notification semantics justify expanding the scope. |

Exclude routing, stores, hooks, signals, CSS tooling, hydration and a general DOM API. If the template adapter saves little over constructors or obscures control flow, keep the ordinary Tero representation.

## Reference dependencies

`[modules.file.not_in_path]` and `[modules.import.by_name]` keep component imports ordinary. `[types.function.effects]`, `[capabilities.lambda.escape]` and `[capabilities.lambda.escape_check]` constrain callbacks. `[machines.capability.run]`, `[machines.wait_event]`, `[machines.snapshot.call]` and `[machines.snapshot.copy]` define lifetime and update ordering. `[machines.wait_event.never]` is Draft. `[functions.tail.marked]` is Provisional; test long-running stack use rather than assuming the loop is free. The host and template contract would require new rules.
