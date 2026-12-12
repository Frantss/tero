{
  const {
    some, none, equals, callPlain, invoke,
    mapEmpty, mapInsert, mapGet, mapHas, mapRemove, mapSize, mapEntries, missing,
    setHas, setRemove, setSize, setValues,
    intAdd, intModulo, intPower, intAbs, normalizeInt,
    decimal, decimalFromInt, decimalRound,
  } = runtime;

  function Array_length(items) {
    return items.length;
  }

  function Array_is_empty(items) {
    return items.length === 0;
  }

  function Array_get(items, index) {
    if (index >= 0 && index < items.length) return some(items[Number(index)]);
    return none;
  }

  function Array_first(items) {
    return items.length === 0 ? none : some(items[0]);
  }

  function Array_last(items) {
    return items.length === 0 ? none : some(items[items.length - 1]);
  }

  function Array_map(items, transform) {
    const result = [];
    for (const item of items) result.push(callPlain(transform, item));
    return result;
  }

  function Array_flat_map(items, transform) {
    const result = [];
    for (const item of items) {
      for (const mapped of callPlain(transform, item)) result.push(mapped);
    }
    return result;
  }

  function Array_filter(items, keep) {
    const result = [];
    for (const item of items) {
      if (callPlain(keep, item)) result.push(item);
    }
    return result;
  }

  function Array_reduce(items, initial, combine) {
    let accumulator = initial;
    for (const item of items) accumulator = callPlain(combine, accumulator, item);
    return accumulator;
  }

  function Array_find(items, matches) {
    for (const item of items) {
      if (callPlain(matches, item)) return some(item);
    }
    return none;
  }

  function Array_some(items, matches) {
    for (const item of items) {
      if (callPlain(matches, item)) return true;
    }
    return false;
  }

  function Array_every(items, matches) {
    for (const item of items) {
      if (!callPlain(matches, item)) return false;
    }
    return true;
  }

  function Array_for_each(items, action) {
    for (const item of items) callPlain(action, item);
  }

  function Array_includes(items, value) {
    for (const item of items) {
      if (equals(item, value)) return true;
    }
    return false;
  }

  function Array_sum(number, items) {
    let total = number.zero;
    for (const item of items) total = number.add(total, item);
    return total;
  }

  function Array_sort(compare, items, key) {
    const decorated = items.map((item, index) => ({ item, key: callPlain(key, item), index }));
    decorated.sort((left, right) => compare(left.key, right.key) || left.index - right.index);
    return decorated.map((entry) => entry.item);
  }

  function Array_first_by(compare, items, key) {
    if (items.length === 0) return none;
    let best = items[0];
    let bestKey = callPlain(key, best);
    for (let index = 1; index < items.length; index += 1) {
      const candidate = items[index];
      const candidateKey = callPlain(key, candidate);
      if (compare(candidateKey, bestKey) < 0) {
        best = candidate;
        bestKey = candidateKey;
      }
    }
    return some(best);
  }

  function Array_index_by(items, key) {
    let result = mapEmpty;
    for (const item of items) result = mapInsert(result, callPlain(key, item), item);
    return result;
  }

  function Array_reverse(items) {
    return items.slice().reverse();
  }

  function clampCount(count, length) {
    return Math.max(0, Math.min(length, Number(count)));
  }

  function Array_take(items, count) {
    return items.slice(0, clampCount(count, items.length));
  }

  function Array_drop(items, count) {
    return items.slice(clampCount(count, items.length));
  }

  function Array_range(from, until) {
    const result = [];
    let current = from;
    while (current < until) {
      result.push(current);
      current = intAdd(current, 1);
    }
    return result;
  }

  function Map_get(map, key) {
    const found = mapGet(map, key);
    return found === missing ? none : some(found);
  }

  function Map_has(map, key) {
    return mapHas(map, key);
  }

  function Map_remove(map, key) {
    return mapRemove(map, key);
  }

  function Map_size(map) {
    return mapSize(map);
  }

  function Map_keys(map) {
    return mapEntries(map).map(([key]) => key);
  }

  function Map_values(map) {
    return mapEntries(map).map(([, value]) => value);
  }

  function Map_entries(map) {
    return mapEntries(map).map(([key, value]) => ({ key, value }));
  }

  function Set_has(set, value) {
    return setHas(set, value);
  }

  function Set_remove(set, value) {
    return setRemove(set, value);
  }

  function Set_size(set) {
    return setSize(set);
  }

  function Set_to_array(set) {
    return setValues(set);
  }

  function Int_modulo(value, divisor) {
    return intModulo(value, divisor);
  }

  function Int_power(base, exponent) {
    return intPower(base, exponent);
  }

  function Int_abs(value) {
    return intAbs(value);
  }

  function Int_parse(text) {
    if (!/^-?[0-9]+$/.test(text)) return none;
    return some(normalizeInt(BigInt(text)));
  }

  function Float_from_int(value) {
    return Number(value);
  }

  function Float_power(base, exponent) {
    return Math.pow(base, exponent);
  }

  function Float_parse(text) {
    if (!/^-?[0-9]+(\.[0-9]+)?([eE][+-]?[0-9]+)?$/.test(text)) return none;
    const value = Number(text);
    return Number.isFinite(value) ? some(value) : none;
  }

  function Decimal_from_int(value) {
    return decimalFromInt(value);
  }

  function Decimal_round_down(value, places) {
    return decimalRound(value, places, "down");
  }

  function Decimal_round_up(value, places) {
    return decimalRound(value, places, "up");
  }

  function Decimal_round_half_even(value, places) {
    return decimalRound(value, places, "half_even");
  }

  function Decimal_parse(text) {
    const match = /^(-?)([0-9]+)(?:\.([0-9]+))?$/.exec(text);
    if (match === null) return none;
    const fraction = match[3] || "";
    return some(decimal(BigInt(match[1] + match[2] + fraction), fraction.length === 0 ? 0 : -fraction.length));
  }

  function NonZero_of(number, value) {
    return number.isZero(value) ? none : some(value);
  }

  function String_length(text) {
    return [...text].length;
  }

  function String_is_empty(text) {
    return text.length === 0;
  }

  function String_split(text, separator) {
    return separator === "" ? [...text] : text.split(separator);
  }

  function String_join(parts, separator) {
    return parts.join(separator);
  }

  function String_trim(text) {
    return text.trim();
  }

  function String_contains(text, part) {
    return text.includes(part);
  }

  function String_starts_with(text, prefix) {
    return text.startsWith(prefix);
  }

  function String_ends_with(text, suffix) {
    return text.endsWith(suffix);
  }

  function String_to_upper(text) {
    return text.toUpperCase();
  }

  function String_to_lower(text) {
    return text.toLowerCase();
  }

  function Instant_parse(text) {
    const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2})(?:\.(\d{1,3}))?)?Z?$/.exec(text);
    if (match === null) return none;
    const year = Number(match[1]);
    const month = Number(match[2]);
    const day = Number(match[3]);
    const hour = Number(match[4]);
    const minute = Number(match[5]);
    const second = match[6] === undefined ? 0 : Number(match[6]);
    const milliseconds = match[7] === undefined ? 0 : Number(match[7].padEnd(3, "0"));
    const date = new Date(0);
    date.setUTCFullYear(year, month - 1, day);
    date.setUTCHours(hour, minute, second, milliseconds);
    const valid = date.getUTCFullYear() === year
      && date.getUTCMonth() === month - 1
      && date.getUTCDate() === day
      && date.getUTCHours() === hour
      && date.getUTCMinutes() === minute
      && date.getUTCSeconds() === second
      && date.getUTCMilliseconds() === milliseconds;
    return valid ? some(normalizeInt(date.getTime())) : none;
  }

  function* Array_map$waits(evidence, items, transform) {
    const result = [];
    for (const item of items) result.push(yield* invoke(transform, evidence, item));
    return result;
  }

  function* Array_flat_map$waits(evidence, items, transform) {
    const result = [];
    for (const item of items) {
      const mapped = yield* invoke(transform, evidence, item);
      for (const value of mapped) result.push(value);
    }
    return result;
  }

  function* Array_filter$waits(evidence, items, keep) {
    const result = [];
    for (const item of items) {
      if (yield* invoke(keep, evidence, item)) result.push(item);
    }
    return result;
  }

  function* Array_reduce$waits(evidence, items, initial, combine) {
    let accumulator = initial;
    for (const item of items) accumulator = yield* invoke(combine, evidence, accumulator, item);
    return accumulator;
  }

  function* Array_find$waits(evidence, items, matches) {
    for (const item of items) {
      if (yield* invoke(matches, evidence, item)) return some(item);
    }
    return none;
  }

  function* Array_some$waits(evidence, items, matches) {
    for (const item of items) {
      if (yield* invoke(matches, evidence, item)) return true;
    }
    return false;
  }

  function* Array_every$waits(evidence, items, matches) {
    for (const item of items) {
      if (!(yield* invoke(matches, evidence, item))) return false;
    }
    return true;
  }

  function* Array_for_each$waits(evidence, items, action) {
    for (const item of items) yield* invoke(action, evidence, item);
  }

  Object.assign(runtime.natives, {
    Array_length,
    Array_is_empty,
    Array_get,
    Array_first,
    Array_last,
    Array_map,
    Array_flat_map,
    Array_filter,
    Array_reduce,
    Array_find,
    Array_some,
    Array_every,
    Array_for_each,
    Array_includes,
    Array_sum,
    Array_sort,
    Array_first_by,
    Array_index_by,
    Array_reverse,
    Array_take,
    Array_drop,
    Array_range,
    Map_get,
    Map_has,
    Map_remove,
    Map_size,
    Map_keys,
    Map_values,
    Map_entries,
    Set_has,
    Set_remove,
    Set_size,
    Set_to_array,
    Int_modulo,
    Int_power,
    Int_abs,
    Int_parse,
    Float_from_int,
    Float_power,
    Float_parse,
    Decimal_from_int,
    Decimal_round_down,
    Decimal_round_up,
    Decimal_round_half_even,
    Decimal_parse,
    NonZero_of,
    String_length,
    String_is_empty,
    String_split,
    String_join,
    String_trim,
    String_contains,
    String_starts_with,
    String_ends_with,
    String_to_upper,
    String_to_lower,
    Instant_parse,
    Array_map$waits,
    Array_flat_map$waits,
    Array_filter$waits,
    Array_reduce$waits,
    Array_find$waits,
    Array_some$waits,
    Array_every$waits,
    Array_for_each$waits,
  });
}
