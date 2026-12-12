{
  const { equals, hash } = runtime;
  const BITS = 5;
  const MASK = 31;
  const HASH_BITS = 32;

  class PersistentMap {
    constructor(root, count) {
      this.root = root;
      this.count = count;
    }
  }

  class PersistentSet {
    constructor(map) {
      this.map = map;
    }
  }

  const missing = Symbol("missing");

  function popcount(bits) {
    let value = bits >>> 0;
    let count = 0;
    while (value !== 0) {
      value = (value & (value - 1)) >>> 0;
      count += 1;
    }
    return count;
  }

  function leafNode(hashValue, key, value) {
    return { kind: "leaf", hash: hashValue, key, value };
  }

  function collisionNode(hashValue, entries) {
    return { kind: "collision", hash: hashValue, entries };
  }

  function branchNode(bitmap, children) {
    return { kind: "branch", bitmap, children };
  }

  function nodeEntries(node) {
    if (node.kind === "leaf") return [{ hash: node.hash, key: node.key, value: node.value }];
    return node.entries;
  }

  function findValue(node, shift, hashValue, key) {
    let current = node;
    let currentShift = shift;
    while (current !== null) {
      if (current.kind === "leaf") {
        return current.hash === hashValue && equals(current.key, key) ? current.value : missing;
      }
      if (current.kind === "collision") {
        if (current.hash !== null && current.hash !== hashValue) return missing;
        for (const entry of current.entries) {
          if (entry.hash === hashValue && equals(entry.key, key)) return entry.value;
        }
        return missing;
      }
      const index = (hashValue >>> currentShift) & MASK;
      const bit = (1 << index) >>> 0;
      if ((current.bitmap & bit) === 0) return missing;
      current = current.children[popcount(current.bitmap & (bit - 1))];
      currentShift += BITS;
    }
    return missing;
  }

  function mergeNodes(left, right, shift) {
    if (left === null) return right;
    if (right === null) return left;
    const leftEntries = nodeEntries(left);
    const rightEntries = nodeEntries(right);
    if (shift >= HASH_BITS) return collisionNode(null, leftEntries.concat(rightEntries));
    const leftHash = left.hash;
    const rightHash = right.hash;
    if (leftHash === null || rightHash === null) return collisionNode(null, leftEntries.concat(rightEntries));
    if (leftHash === rightHash) return collisionNode(leftHash, leftEntries.concat(rightEntries));
    const leftIndex = (leftHash >>> shift) & MASK;
    const rightIndex = (rightHash >>> shift) & MASK;
    const leftBit = (1 << leftIndex) >>> 0;
    const rightBit = (1 << rightIndex) >>> 0;
    if (leftIndex === rightIndex) {
      return branchNode(leftBit, [mergeNodes(left, right, shift + BITS)]);
    }
    if (leftIndex < rightIndex) return branchNode((leftBit | rightBit) >>> 0, [left, right]);
    return branchNode((leftBit | rightBit) >>> 0, [right, left]);
  }

  function insertNode(node, shift, hashValue, key, value) {
    if (node === null) return leafNode(hashValue, key, value);
    if (node.kind === "leaf") {
      if (node.hash === hashValue) {
        if (equals(node.key, key)) return leafNode(hashValue, key, value);
        return collisionNode(hashValue, [
          { hash: hashValue, key: node.key, value: node.value },
          { hash: hashValue, key, value },
        ]);
      }
      return mergeNodes(node, leafNode(hashValue, key, value), shift);
    }
    if (node.kind === "collision") {
      if (node.hash !== hashValue && node.hash !== null) {
        return mergeNodes(node, leafNode(hashValue, key, value), shift);
      }
      const entries = node.entries.slice();
      for (let index = 0; index < entries.length; index += 1) {
        if (entries[index].hash === hashValue && equals(entries[index].key, key)) {
          entries[index] = { hash: hashValue, key, value };
          return collisionNode(node.hash, entries);
        }
      }
      entries.push({ hash: hashValue, key, value });
      return collisionNode(node.hash, entries);
    }
    const index = (hashValue >>> shift) & MASK;
    const bit = (1 << index) >>> 0;
    const position = popcount(node.bitmap & (bit - 1));
    const children = node.children.slice();
    if ((node.bitmap & bit) === 0) {
      children.splice(position, 0, leafNode(hashValue, key, value));
      return branchNode((node.bitmap | bit) >>> 0, children);
    }
    children[position] = insertNode(node.children[position], shift + BITS, hashValue, key, value);
    return branchNode(node.bitmap, children);
  }

  function removeNode(node, shift, hashValue, key) {
    if (node === null) return null;
    if (node.kind === "leaf") {
      return node.hash === hashValue && equals(node.key, key) ? null : node;
    }
    if (node.kind === "collision") {
      if (node.hash !== null && node.hash !== hashValue) return node;
      const entries = node.entries.filter((entry) => !(entry.hash === hashValue && equals(entry.key, key)));
      if (entries.length === node.entries.length) return node;
      if (entries.length === 0) return null;
      if (entries.length === 1) return leafNode(entries[0].hash, entries[0].key, entries[0].value);
      return collisionNode(node.hash, entries);
    }
    const index = (hashValue >>> shift) & MASK;
    const bit = (1 << index) >>> 0;
    if ((node.bitmap & bit) === 0) return node;
    const position = popcount(node.bitmap & (bit - 1));
    const updated = removeNode(node.children[position], shift + BITS, hashValue, key);
    if (updated === node.children[position]) return node;
    const children = node.children.slice();
    if (updated === null) {
      const bitmap = (node.bitmap & ~bit) >>> 0;
      if (bitmap === 0) return null;
      children.splice(position, 1);
      return branchNode(bitmap, children);
    }
    children[position] = updated;
    return branchNode(node.bitmap, children);
  }

  function collectEntries(node, result) {
    if (node === null) return;
    if (node.kind === "leaf") {
      result.push([node.key, node.value]);
      return;
    }
    if (node.kind === "collision") {
      for (const entry of node.entries) result.push([entry.key, entry.value]);
      return;
    }
    for (const child of node.children) collectEntries(child, result);
  }

  function mapInsert(map, key, value) {
    const hashValue = hash(key);
    const root = insertNode(map.root, 0, hashValue, key, value);
    const count = findValue(map.root, 0, hashValue, key) === missing ? map.count + 1 : map.count;
    return new PersistentMap(root, count);
  }

  function mapMerge(left, right) {
    let result = left;
    for (const [key, value] of mapEntries(right)) result = mapInsert(result, key, value);
    return result;
  }

  function mapGet(map, key) {
    return findValue(map.root, 0, hash(key), key);
  }

  function mapHas(map, key) {
    return mapGet(map, key) !== missing;
  }

  function mapRemove(map, key) {
    const hashValue = hash(key);
    const root = removeNode(map.root, 0, hashValue, key);
    if (root === map.root) return map;
    return new PersistentMap(root, map.count - 1);
  }

  function mapSize(map) {
    return map.count;
  }

  function mapEntries(map) {
    const result = [];
    collectEntries(map.root, result);
    return result;
  }

  const mapEmpty = new PersistentMap(null, 0);

  function setInsert(set, value) {
    return new PersistentSet(mapInsert(set.map, value, true));
  }

  function setMerge(left, right) {
    return new PersistentSet(mapMerge(left.map, right.map));
  }

  function setHas(set, value) {
    return mapHas(set.map, value);
  }

  function setRemove(set, value) {
    return new PersistentSet(mapRemove(set.map, value));
  }

  function setSize(set) {
    return mapSize(set.map);
  }

  function setValues(set) {
    return mapEntries(set.map).map(([value]) => value);
  }

  const setEmpty = new PersistentSet(mapEmpty);

  Object.assign(runtime, {
    PersistentMap, PersistentSet, missing,
    mapEmpty, mapInsert, mapMerge, mapGet, mapHas, mapRemove, mapSize, mapEntries,
    setEmpty, setInsert, setMerge, setHas, setRemove, setSize, setValues,
  });
}
