{
  const MAX_SAFE_INTEGER = BigInt(Number.MAX_SAFE_INTEGER);
  const MIN_SAFE_INTEGER = BigInt(Number.MIN_SAFE_INTEGER);
  const DECIMAL_DIGITS = 34;
  const TEN = 10n;

  class Decimal {
    constructor(coefficient, exponent) {
      this.coefficient = coefficient;
      this.exponent = exponent;
    }
  }

  class Panic extends Error {
    constructor(message) {
      super(message);
      this.name = "Panic";
    }
  }

  function panic(message) {
    throw new Panic(message);
  }

  function normalizeInt(value) {
    if (typeof value === "bigint") {
      if (value >= MIN_SAFE_INTEGER && value <= MAX_SAFE_INTEGER) return Number(value);
      return value;
    }
    if (value === 0) return 0;
    if (Number.isSafeInteger(value)) return value;
    return BigInt(value);
  }

  function toBigInt(value) {
    return typeof value === "bigint" ? value : BigInt(value);
  }

  function intAdd(left, right) {
    if (typeof left === "number" && typeof right === "number") {
      const sum = left + right;
      if (Number.isSafeInteger(sum)) return sum;
    }
    return normalizeInt(toBigInt(left) + toBigInt(right));
  }

  function intSubtract(left, right) {
    if (typeof left === "number" && typeof right === "number") {
      const difference = left - right;
      if (Number.isSafeInteger(difference)) return difference;
    }
    return normalizeInt(toBigInt(left) - toBigInt(right));
  }

  function intMultiply(left, right) {
    if (typeof left === "number" && typeof right === "number") {
      const product = left * right;
      if (Number.isSafeInteger(product)) return product;
    }
    return normalizeInt(toBigInt(left) * toBigInt(right));
  }

  function intDivide(left, right) {
    if (typeof left === "number" && typeof right === "number") {
      const truncated = Math.trunc(left / right);
      const remainder = left - truncated * right;
      const quotient = remainder !== 0 && (remainder < 0) !== (right < 0) ? truncated - 1 : truncated;
      if (Number.isSafeInteger(quotient)) return normalizeInt(quotient);
    }
    const dividend = toBigInt(left);
    const divisor = toBigInt(right);
    let quotient = dividend / divisor;
    const remainder = dividend % divisor;
    if (remainder !== 0n && (remainder < 0n) !== (divisor < 0n)) quotient -= 1n;
    return normalizeInt(quotient);
  }

  function intModulo(left, right) {
    return intSubtract(left, intMultiply(right, intDivide(left, right)));
  }

  function intNegate(value) {
    return normalizeInt(-value);
  }

  function intAbs(value) {
    if (typeof value === "bigint") return normalizeInt(value < 0n ? -value : value);
    return normalizeInt(value < 0 ? -value : value);
  }

  function intPower(base, exponent) {
    if (exponent < 0) panic("Int.power: negative exponent");
    if (typeof base === "number" && typeof exponent === "number") {
      const result = base ** exponent;
      if (Number.isSafeInteger(result)) return normalizeInt(result);
    }
    return normalizeInt(toBigInt(base) ** toBigInt(exponent));
  }

  function decimal(coefficient, exponent) {
    return new Decimal(BigInt(coefficient), exponent === 0 ? 0 : Number(exponent));
  }

  function powerOfTen(exponent) {
    return TEN ** BigInt(exponent);
  }

  function digitCount(value) {
    return value.toString().length;
  }

  function roundToDigits(coefficient, exponent, limit) {
    const negative = coefficient < 0n;
    const magnitude = negative ? -coefficient : coefficient;
    const digits = digitCount(magnitude);
    if (digits <= limit) return decimal(negative ? -magnitude : magnitude, exponent);
    const drop = digits - limit;
    const divisor = powerOfTen(drop);
    let quotient = magnitude / divisor;
    const remainder = magnitude % divisor;
    let resultExponent = exponent + drop;
    if (negative && remainder !== 0n) quotient += 1n;
    if (digitCount(quotient) > limit) {
      quotient /= TEN;
      resultExponent += 1;
    }
    return decimal(negative ? -quotient : quotient, resultExponent);
  }

  function decimalAdd(left, right) {
    const exponent = Math.min(left.exponent, right.exponent);
    const alignedLeft = left.coefficient * powerOfTen(left.exponent - exponent);
    const alignedRight = right.coefficient * powerOfTen(right.exponent - exponent);
    return roundToDigits(alignedLeft + alignedRight, exponent, DECIMAL_DIGITS);
  }

  function decimalSubtract(left, right) {
    return decimalAdd(left, decimalNegate(right));
  }

  function decimalMultiply(left, right) {
    return roundToDigits(left.coefficient * right.coefficient, left.exponent + right.exponent, DECIMAL_DIGITS);
  }

  function decimalNegate(value) {
    return decimal(-value.coefficient, value.exponent);
  }

  function decimalCompare(left, right) {
    const exponent = Math.min(left.exponent, right.exponent);
    const alignedLeft = left.coefficient * powerOfTen(left.exponent - exponent);
    const alignedRight = right.coefficient * powerOfTen(right.exponent - exponent);
    if (alignedLeft < alignedRight) return -1;
    if (alignedLeft > alignedRight) return 1;
    return 0;
  }

  function decimalEquals(left, right) {
    return decimalCompare(left, right) === 0;
  }

  function greatestCommonDivisor(left, right) {
    let a = left;
    let b = right;
    while (b !== 0n) {
      const remainder = a % b;
      a = b;
      b = remainder;
    }
    return a;
  }

  function exactQuotient(dividend, divisor, ideal) {
    const common = greatestCommonDivisor(dividend, divisor);
    let denominator = divisor / common;
    let twos = 0;
    let fives = 0;
    while (denominator % 2n === 0n) {
      denominator /= 2n;
      twos += 1;
    }
    while (denominator % 5n === 0n) {
      denominator /= 5n;
      fives += 1;
    }
    if (denominator !== 1n) return null;
    const scale = Math.max(twos, fives);
    const numerator = dividend / common;
    let coefficient = numerator * 2n ** BigInt(scale - twos) * 5n ** BigInt(scale - fives);
    let exponent = ideal - scale;
    while (coefficient !== 0n && coefficient % TEN === 0n) {
      coefficient /= TEN;
      exponent += 1;
    }
    const naturalDigits = digitCount(coefficient);
    if (naturalDigits > DECIMAL_DIGITS) return null;
    const smallest = exponent - (DECIMAL_DIGITS - naturalDigits);
    const chosen = Math.min(Math.max(ideal, smallest), exponent);
    return decimal(coefficient * powerOfTen(exponent - chosen), chosen);
  }

  function scaledDivision(dividend, divisor, shift) {
    if (shift >= 0) return (dividend * powerOfTen(shift)) / divisor;
    return dividend / (divisor * powerOfTen(-shift));
  }

  function scaledRemainder(dividend, divisor, shift) {
    if (shift >= 0) return (dividend * powerOfTen(shift)) % divisor;
    return dividend % (divisor * powerOfTen(-shift));
  }

  function roundedQuotient(dividend, divisor, ideal, negative) {
    let shift = DECIMAL_DIGITS - (digitCount(dividend) - digitCount(divisor));
    let quotient = scaledDivision(dividend, divisor, shift);
    while (true) {
      const digits = digitCount(quotient);
      if (digits === DECIMAL_DIGITS) break;
      shift += DECIMAL_DIGITS - digits;
      quotient = scaledDivision(dividend, divisor, shift);
    }
    let exponent = ideal - shift;
    if (negative && scaledRemainder(dividend, divisor, shift) !== 0n) quotient += 1n;
    if (digitCount(quotient) > DECIMAL_DIGITS) {
      quotient /= TEN;
      exponent += 1;
    }
    return decimal(quotient, exponent);
  }

  function decimalDivide(left, right) {
    if (right.coefficient === 0n) panic("division by zero");
    const negative = (left.coefficient < 0n) !== (right.coefficient < 0n);
    const dividend = left.coefficient < 0n ? -left.coefficient : left.coefficient;
    const divisor = right.coefficient < 0n ? -right.coefficient : right.coefficient;
    const ideal = left.exponent - right.exponent;
    if (dividend === 0n) return decimal(0n, ideal);
    const exact = exactQuotient(dividend, divisor, ideal);
    const magnitude = exact === null ? roundedQuotient(dividend, divisor, ideal, negative) : exact;
    return decimal(negative ? -magnitude.coefficient : magnitude.coefficient, magnitude.exponent);
  }

  function decimalRound(value, places, mode) {
    const target = 0 - Number(places);
    let coefficient = value.coefficient;
    if (value.exponent > target) {
      coefficient *= powerOfTen(value.exponent - target);
      return decimal(coefficient, target);
    }
    const drop = target - value.exponent;
    const divisor = powerOfTen(drop);
    const negative = coefficient < 0n;
    const magnitude = negative ? -coefficient : coefficient;
    let quotient = magnitude / divisor;
    const remainder = magnitude % divisor;
    if (mode === "down") {
      if (negative && remainder !== 0n) quotient += 1n;
    } else if (mode === "up") {
      if (!negative && remainder !== 0n) quotient += 1n;
    } else if (remainder * 2n > divisor) {
      quotient += 1n;
    } else if (remainder * 2n === divisor && quotient % 2n === 1n) {
      quotient += 1n;
    }
    return decimal(negative ? -quotient : quotient, target);
  }

  function decimalFromInt(value) {
    return decimal(toBigInt(value), 0);
  }

  function normalizeDecimal(value) {
    let coefficient = value.coefficient;
    let exponent = value.exponent;
    if (coefficient === 0n) return { coefficient: 0n, exponent: 0 };
    while (coefficient % TEN === 0n) {
      coefficient /= TEN;
      exponent += 1;
    }
    return { coefficient, exponent };
  }

  function mapEquals(left, right) {
    if (runtime.mapSize(left) !== runtime.mapSize(right)) return false;
    return runtime.mapEntries(left).every(([key, value]) => {
      const found = runtime.mapGet(right, key);
      return found !== runtime.missing && equals(value, found);
    });
  }

  function setEquals(left, right) {
    if (runtime.setSize(left) !== runtime.setSize(right)) return false;
    return runtime.setValues(left).every((value) => runtime.setHas(right, value));
  }

  function equals(left, right) {
    if (left === right) return true;
    if (typeof left !== "object" || typeof right !== "object" || left === null || right === null) return false;
    if (left instanceof Decimal || right instanceof Decimal) {
      return left instanceof Decimal && right instanceof Decimal && decimalEquals(left, right);
    }
    if (runtime.PersistentMap !== undefined && left instanceof runtime.PersistentMap) {
      return right instanceof runtime.PersistentMap && mapEquals(left, right);
    }
    if (runtime.PersistentSet !== undefined && left instanceof runtime.PersistentSet) {
      return right instanceof runtime.PersistentSet && setEquals(left, right);
    }
    if (Array.isArray(left) || Array.isArray(right)) {
      return Array.isArray(left) && Array.isArray(right) && left.length === right.length && left.every((value, index) => equals(value, right[index]));
    }
    const leftKeys = Object.keys(left);
    const rightKeys = Object.keys(right);
    return leftKeys.length === rightKeys.length && leftKeys.every((key) => Object.hasOwn(right, key) && equals(left[key], right[key]));
  }

  function hashString(text) {
    let hashValue = 2166136261;
    for (let index = 0; index < text.length; index += 1) {
      hashValue ^= text.charCodeAt(index);
      hashValue = Math.imul(hashValue, 16777619);
    }
    return hashValue | 0;
  }

  function combineHashes(seed, value) {
    return (Math.imul(seed, 31) + value) | 0;
  }

  function hashDecimal(value) {
    const normalized = normalizeDecimal(value);
    return combineHashes(hashString("decimal"), combineHashes(hashString(normalized.coefficient.toString()), normalized.exponent | 0));
  }

  function hashMap(value) {
    let result = 0x2f;
    for (const [key, entryValue] of runtime.mapEntries(value)) {
      result = (result + combineHashes(hash(key), hash(entryValue))) | 0;
    }
    return combineHashes(0x6a09e667, result);
  }

  function hashSet(value) {
    let result = 0x3c;
    for (const entry of runtime.setValues(value)) {
      result = (result + hash(entry)) | 0;
    }
    return combineHashes(0xbb67ae85, result);
  }

  function hashObject(value) {
    let result = 0x27;
    for (const key of Object.keys(value)) {
      result = (result + combineHashes(hashString(key), hash(value[key]))) | 0;
    }
    return result;
  }

  function hash(value) {
    if (value === undefined) return 0x9e3779b9 | 0;
    if (value === null) return 0x85ebca6b | 0;
    const kind = typeof value;
    if (kind === "boolean") return value ? 0x1b873593 : 0xcc9e2d51;
    if (kind === "number") return hashString("number" + value);
    if (kind === "bigint") return hashString("int" + value.toString());
    if (kind === "string") return hashString("string" + value);
    if (kind === "function") return 0;
    if (value instanceof Decimal) return hashDecimal(value);
    if (runtime.PersistentMap !== undefined && value instanceof runtime.PersistentMap) return hashMap(value);
    if (runtime.PersistentSet !== undefined && value instanceof runtime.PersistentSet) return hashSet(value);
    if (Array.isArray(value)) {
      let result = 0x5f;
      for (const element of value) result = combineHashes(result, hash(element));
      return result;
    }
    return hashObject(value);
  }

  function compareInt(left, right) {
    if (left < right) return -1;
    if (left > right) return 1;
    return 0;
  }

  function compareFloat(left, right) {
    if (left < right) return -1;
    if (left > right) return 1;
    return 0;
  }

  function compareString(left, right) {
    if (left < right) return -1;
    if (left > right) return 1;
    return 0;
  }

  function compareDecimal(left, right) {
    return decimalCompare(left, right);
  }

  function compareDescending(compare) {
    return (left, right) => compare(right.value, left.value);
  }

  function compareFields(names, comparators) {
    return (left, right) => {
      for (let index = 0; index < names.length; index += 1) {
        const outcome = comparators[index](left[names[index]], right[names[index]]);
        if (outcome !== 0) return outcome;
      }
      return 0;
    };
  }

  function printInt(value) {
    return value.toString();
  }

  function errorText(error) {
    if (error instanceof Error) return error.message;
    if (runtime.Abort !== undefined && error instanceof runtime.Abort) return "an abort";
    if (typeof error === "object" && error !== null) return "a value that is not an error";
    return String(error);
  }

  function printFloat(value) {
    const text = Object.is(value, -0) ? "-0" : String(value);
    return /^-?[0-9]+$/.test(text) ? text + ".0" : text;
  }

  function printDecimal(value) {
    const negative = value.coefficient < 0n;
    let digits = (negative ? -value.coefficient : value.coefficient).toString();
    if (value.exponent >= 0) return (negative ? "-" : "") + digits + "0".repeat(value.exponent);
    const fraction = -value.exponent;
    while (digits.length <= fraction) digits = "0" + digits;
    const whole = digits.slice(0, digits.length - fraction);
    return (negative ? "-" : "") + whole + "." + digits.slice(digits.length - fraction);
  }

  function printBool(value) {
    return value ? "true" : "false";
  }

  function printUnit() {
    return "()";
  }

  function printString(value) {
    return value;
  }

  const numberInt = {
    zero: 0,
    add(left, right) {
      return intAdd(left, right);
    },
    isZero(value) {
      return value === 0;
    },
  };

  const numberFloat = {
    zero: 0,
    add(left, right) {
      return left + right;
    },
    isZero(value) {
      return value === 0;
    },
  };

  const numberDecimal = {
    zero: decimal(0n, 0),
    add(left, right) {
      return decimalAdd(left, right);
    },
    isZero(value) {
      return value.coefficient === 0n;
    },
  };

  Object.assign(runtime, {
    Decimal, Panic, panic,
    intAdd, intSubtract, intMultiply, intDivide, intModulo, intNegate, intPower, intAbs,
    decimal, decimalAdd, decimalSubtract, decimalMultiply, decimalDivide, decimalNegate,
    decimalCompare, decimalEquals, decimalRound, decimalFromInt,
    equals, hash,
    compareInt, compareFloat, compareString, compareDecimal, compareDescending, compareFields,
    printInt, printFloat, printDecimal, printBool, printUnit, printString, errorText,
    numberInt, numberFloat, numberDecimal,
    normalizeInt,
  });
}
