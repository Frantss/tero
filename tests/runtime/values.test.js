const { test, expect } = require("bun:test");
const runtime = require("./load.js");

const {
  Decimal, Panic, intAdd, intSubtract, intMultiply, intDivide, intModulo, intNegate, intAbs, intPower,
  decimal, decimalAdd, decimalSubtract, decimalMultiply, decimalDivide, decimalNegate,
  decimalCompare, decimalEquals, decimalRound, decimalFromInt,
  equals, hash, compareInt, compareFloat, compareString, compareDecimal, compareDescending, compareFields,
  printInt, printFloat, printDecimal, printBool, printUnit, printString, errorText,
  numberInt, numberFloat, numberDecimal,
  mapEmpty, mapInsert, setEmpty, setInsert,
} = runtime;

function value(coefficient, exponent) {
  return decimal(BigInt(coefficient), exponent);
}

test("Int arithmetic promotes to BigInt and normalizes back", () => {
  const largest = Number.MAX_SAFE_INTEGER;
  const smallest = Number.MIN_SAFE_INTEGER;
  const promoted = intAdd(largest, 1);
  expect(typeof promoted).toBe("bigint");
  expect(promoted).toBe(9007199254740992n);
  const normalized = intAdd(promoted, -1);
  expect(typeof normalized).toBe("number");
  expect(normalized).toBe(largest);
  expect(intSubtract(smallest, 1)).toBe(-9007199254740992n);
  expect(intMultiply(largest, 2)).toBe(18014398509481982n);
  expect(intMultiply(promoted, 1)).toBe(9007199254740992n);
  expect(intNegate(promoted)).toBe(-9007199254740992n);
  expect(intNegate(largest)).toBe(-largest);
  expect(intAbs(-9007199254740992n)).toBe(9007199254740992n);
  expect(intAdd(0, 0)).toBe(0);
});

test("Int promotion keeps value equality with strict equality", () => {
  const boundary = 9007199254740992n;
  expect(intAdd(9007199254740991, 1) === boundary).toBe(true);
  expect(intAdd(boundary, -1) === 9007199254740991).toBe(true);
  expect(intMultiply(4503599627370496, 2) === boundary).toBe(true);
});

test("Int floor division and modulo", () => {
  expect(intDivide(7, 2)).toBe(3);
  expect(intDivide(-7, 2)).toBe(-4);
  expect(intDivide(7, -2)).toBe(-4);
  expect(intDivide(-7, -2)).toBe(3);
  expect(intDivide(6, 3)).toBe(2);
  expect(intModulo(7, 2)).toBe(1);
  expect(intModulo(-7, 2)).toBe(1);
  expect(intModulo(7, -2)).toBe(-1);
  expect(intModulo(-7, -2)).toBe(-1);
  const dividend = 2n ** 70n + 12345n;
  const divisor = -1234567;
  const quotient = intDivide(dividend, divisor);
  const modulo = intModulo(dividend, divisor);
  expect(intAdd(intMultiply(quotient, divisor), modulo)).toBe(dividend);
  expect(modulo < 0n).toBe(true);
});

test("Int power handles big results and negative exponents", () => {
  expect(intPower(2, 10)).toBe(1024);
  expect(intPower(2, 100)).toBe(1267650600228229401496703205376n);
  expect(intPower(-2, 3)).toBe(-8);
  expect(() => intPower(2, -1)).toThrow(Panic);
  expect(() => intPower(2, -1)).toThrow("Int.power: negative exponent");
});

test("Decimal literals keep their scale", () => {
  const amount = value(1250, -2);
  expect(amount).toBeInstanceOf(Decimal);
  expect(amount.coefficient).toBe(1250n);
  expect(amount.exponent).toBe(-2);
  expect(printDecimal(amount)).toBe("12.50");
});

test("Decimal addition and subtraction align exponents", () => {
  expect(printDecimal(decimalAdd(value(1, -1), value(2, -1)))).toBe("0.3");
  expect(printDecimal(decimalAdd(value(120, -2), value(23, -1)))).toBe("3.50");
  expect(printDecimal(decimalSubtract(value(150, -1), value(150, -1)))).toBe("0.0");
  expect(printDecimal(decimalSubtract(value(100, -2), value(1, -2)))).toBe("0.99");
  expect(decimalEquals(decimalAdd(value(1, -1), value(2, -1)), value(3, -1))).toBe(true);
});

test("Decimal multiplication keeps the combined scale", () => {
  expect(printDecimal(decimalMultiply(value(250, -2), value(200, -2)))).toBe("5.0000");
  expect(printDecimal(decimalMultiply(value(1, -1), value(2, -1)))).toBe("0.02");
  expect(printDecimal(decimalMultiply(value(-5, 0), value(3, 0)))).toBe("-15");
});

test("Decimal division is exact when the quotient fits", () => {
  expect(printDecimal(decimalDivide(value(100, -2), value(2, 0)))).toBe("0.50");
  expect(printDecimal(decimalDivide(value(100, -2), value(10, -1)))).toBe("1.0");
  expect(printDecimal(decimalDivide(value(10, -1), value(100, -2)))).toBe("1");
  expect(printDecimal(decimalDivide(value(1, 0), value(2, 0)))).toBe("0.5");
  expect(printDecimal(decimalDivide(value(200, -2), value(4, 0)))).toBe("0.50");
  expect(printDecimal(decimalDivide(value(-10, 0), value(2, 0)))).toBe("-5");
});

test("Decimal division keeps 34 digits and rounds down", () => {
  const third = decimalDivide(value(1, 0), value(3, 0));
  expect(third.coefficient.toString()).toBe("3".repeat(34));
  expect(third.exponent).toBe(-34);
  const negativeThird = decimalDivide(value(-1, 0), value(3, 0));
  expect(negativeThird.coefficient.toString()).toBe("-" + "3".repeat(33) + "4");
  const twoThirds = decimalDivide(value(2, 0), value(3, 0));
  expect(twoThirds.coefficient.toString()).toBe("6".repeat(34));
  expect(decimalDivide(value(-2, 0), value(3, 0)).coefficient.toString()).toBe("-" + "6".repeat(33) + "7");
});

test("Decimal results over 34 digits round toward negative infinity", () => {
  const thirtyFourNines = "9".repeat(34);
  const positive = decimalAdd(value(BigInt(thirtyFourNines), 0), value(1, 0));
  expect(positive.coefficient.toString()).toBe("1" + "0".repeat(33));
  expect(positive.exponent).toBe(1);
  expect(printDecimal(positive)).toBe("1" + "0".repeat(34));
  const negative = decimalAdd(value("-" + thirtyFourNines, 0), value(-1, 0));
  expect(negative.coefficient.toString()).toBe("-1" + "0".repeat(33));
  expect(negative.exponent).toBe(1);
});

test("Decimal rounding modes", () => {
  expect(printDecimal(decimalRound(value(255, -2), 1, "down"))).toBe("2.5");
  expect(printDecimal(decimalRound(value(255, -2), 1, "up"))).toBe("2.6");
  expect(printDecimal(decimalRound(value(255, -2), 1, "half_even"))).toBe("2.6");
  expect(printDecimal(decimalRound(value(-255, -2), 1, "down"))).toBe("-2.6");
  expect(printDecimal(decimalRound(value(-255, -2), 1, "up"))).toBe("-2.5");
  expect(printDecimal(decimalRound(value(25, -1), 0, "half_even"))).toBe("2");
  expect(printDecimal(decimalRound(value(35, -1), 0, "half_even"))).toBe("4");
  expect(printDecimal(decimalRound(value(12, -1), 3, "down"))).toBe("1.200");
});

test("Decimal comparison, equality and hashing ignore scale", () => {
  expect(decimalCompare(value(25, -1), value(250, -2))).toBe(0);
  expect(decimalCompare(value(250, -2), value(25, -1))).toBe(0);
  expect(decimalCompare(value(25, -1), value(26, -1))).toBe(-1);
  expect(decimalCompare(value(-25, -1), value(25, -1))).toBe(-1);
  expect(decimalEquals(value(25, -1), value(250, -2))).toBe(true);
  expect(equals(value(25, -1), value(250, -2))).toBe(true);
  expect(hash(value(25, -1))).toBe(hash(value(250, -2)));
  expect(decimalEquals(value(0, -3), value(0, 0))).toBe(true);
  expect(hash(decimalFromInt(5))).toBe(hash(value(50, -1)));
});

test("Decimal printing covers plain notation", () => {
  expect(printDecimal(value(1250, -2))).toBe("12.50");
  expect(printDecimal(value(-5, -2))).toBe("-0.05");
  expect(printDecimal(value(0, -3))).toBe("0.000");
  expect(printDecimal(value(12, 2))).toBe("1200");
  expect(printDecimal(value(0, 0))).toBe("0");
});

test("structural equality compares nested records, arrays, maps and sets", () => {
  const leftMap = mapInsert(mapInsert(mapEmpty, "a", value(250, -2)), "b", [1, { inner: true }]);
  const rightMap = mapInsert(mapInsert(mapEmpty, "b", [1, { inner: true }]), "a", value(25, -1));
  const left = { id: 1, tags: ["x", "y"], amounts: leftMap, seen: setInsert(setInsert(setEmpty, 2), 1) };
  const right = { id: 1, tags: ["x", "y"], amounts: rightMap, seen: setInsert(setInsert(setEmpty, 1), 2) };
  expect(equals(left, right)).toBe(true);
  expect(hash(left)).toBe(hash(right));
  expect(equals([1, 2], [2, 1])).toBe(false);
  expect(equals({ a: 1, b: 2 }, { b: 2, a: 1 })).toBe(true);
  expect(hash({ a: 1, b: 2 })).toBe(hash({ b: 2, a: 1 }));
  expect(equals(value(25, -1), value(250, -2))).toBe(true);
});

test("comparators order primitive values", () => {
  expect(compareInt(1, 2)).toBe(-1);
  expect(compareInt(2, 2)).toBe(0);
  expect(compareInt(9007199254740993n, 2)).toBe(1);
  expect(compareFloat(0.1, 0.2)).toBe(-1);
  expect(compareString("a", "b")).toBe(-1);
  expect(compareString("b", "a")).toBe(1);
  expect(compareDecimal(value(250, -2), value(26, -1))).toBe(-1);
});

test("descending and field comparators", () => {
  const descending = compareDescending(compareInt);
  expect(descending({ $tag: 0, value: 1 }, { $tag: 0, value: 2 })).toBe(1);
  expect(descending({ $tag: 0, value: 3 }, { $tag: 0, value: 3 })).toBe(0);
  const byFields = compareFields(["customer", "total"], [compareString, compareDescending(compareDecimal)]);
  const first = { customer: "a", total: { $tag: 0, value: value(100, -2) } };
  const second = { customer: "b", total: { $tag: 0, value: value(100, -2) } };
  const larger = { customer: "a", total: { $tag: 0, value: value(200, -2) } };
  expect(byFields(first, second)).toBe(-1);
  expect(byFields(first, larger)).toBe(1);
  expect(byFields(first, { ...first })).toBe(0);
});

test("printers produce the language's text", () => {
  expect(printInt(42)).toBe("42");
  expect(printInt(9007199254740992n)).toBe("9007199254740992");
  expect(printFloat(1)).toBe("1.0");
  expect(printFloat(-0)).toBe("-0.0");
  expect(printFloat(-0.5)).toBe("-0.5");
  expect(printFloat(1e21)).toBe("1e+21");
  expect(printBool(true)).toBe("true");
  expect(printBool(false)).toBe("false");
  expect(printUnit()).toBe("()");
  expect(printString("text")).toBe("text");
});

test("errorText describes errors and other thrown values", () => {
  expect(errorText(new Error("boom"))).toBe("boom");
  expect(errorText(new runtime.Abort(runtime.marker(), "stopped"))).toBe("an abort");
  expect(errorText({ marker: {} })).toBe("a value that is not an error");
  expect(errorText("plain")).toBe("plain");
});

test("numeric witnesses add and detect zero", () => {
  expect(numberInt.add(1, 2)).toBe(3);
  expect(numberInt.isZero(0)).toBe(true);
  expect(numberInt.isZero(9007199254740992n)).toBe(false);
  expect(numberFloat.add(0.5, 0.25)).toBe(0.75);
  expect(numberFloat.isZero(0)).toBe(true);
  expect(printDecimal(numberDecimal.add(value(15, -1), value(25, -1)))).toBe("4.0");
  expect(numberDecimal.isZero(value(0, -2))).toBe(true);
  expect(numberDecimal.isZero(value(1, -2))).toBe(false);
});
