{
  class PersistentMap {}

  class PersistentSet {}

  function mapInsert() {
    throw new Error("todo: mapInsert");
  }

  function mapMerge() {
    throw new Error("todo: mapMerge");
  }

  function mapGet() {
    throw new Error("todo: mapGet");
  }

  function mapHas() {
    throw new Error("todo: mapHas");
  }

  function mapRemove() {
    throw new Error("todo: mapRemove");
  }

  function mapSize() {
    throw new Error("todo: mapSize");
  }

  function mapEntries() {
    throw new Error("todo: mapEntries");
  }

  function setInsert() {
    throw new Error("todo: setInsert");
  }

  function setMerge() {
    throw new Error("todo: setMerge");
  }

  function setHas() {
    throw new Error("todo: setHas");
  }

  function setRemove() {
    throw new Error("todo: setRemove");
  }

  function setSize() {
    throw new Error("todo: setSize");
  }

  function setValues() {
    throw new Error("todo: setValues");
  }

  const missing = Symbol("missing");
  const mapEmpty = new PersistentMap();
  const setEmpty = new PersistentSet();

  Object.assign(runtime, {
    PersistentMap, PersistentSet, missing,
    mapEmpty, mapInsert, mapMerge, mapGet, mapHas, mapRemove, mapSize, mapEntries,
    setEmpty, setInsert, setMerge, setHas, setRemove, setSize, setValues,
  });
}
