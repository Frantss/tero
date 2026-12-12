{
  class Decimal {
    constructor(coefficient, exponent) {
      this.coefficient = coefficient;
      this.exponent = exponent;
    }
  }

  class Panic extends Error {}

  function panic() {
    throw new Error("todo: panic");
  }

  function intAdd() {
    throw new Error("todo: intAdd");
  }

  function intSubtract() {
    throw new Error("todo: intSubtract");
  }

  function intMultiply() {
    throw new Error("todo: intMultiply");
  }

  function intDivide() {
    throw new Error("todo: intDivide");
  }

  function intModulo() {
    throw new Error("todo: intModulo");
  }

  function intNegate() {
    throw new Error("todo: intNegate");
  }

  function intPower() {
    throw new Error("todo: intPower");
  }

  function intAbs() {
    throw new Error("todo: intAbs");
  }

  function decimal() {
    throw new Error("todo: decimal");
  }

  function decimalAdd() {
    throw new Error("todo: decimalAdd");
  }

  function decimalSubtract() {
    throw new Error("todo: decimalSubtract");
  }

  function decimalMultiply() {
    throw new Error("todo: decimalMultiply");
  }

  function decimalDivide() {
    throw new Error("todo: decimalDivide");
  }

  function decimalNegate() {
    throw new Error("todo: decimalNegate");
  }

  function decimalCompare() {
    throw new Error("todo: decimalCompare");
  }

  function decimalEquals() {
    throw new Error("todo: decimalEquals");
  }

  function decimalRound() {
    throw new Error("todo: decimalRound");
  }

  function decimalFromInt() {
    throw new Error("todo: decimalFromInt");
  }

  function equals() {
    throw new Error("todo: equals");
  }

  function hash() {
    throw new Error("todo: hash");
  }

  function compareInt() {
    throw new Error("todo: compareInt");
  }

  function compareFloat() {
    throw new Error("todo: compareFloat");
  }

  function compareString() {
    throw new Error("todo: compareString");
  }

  function compareDecimal() {
    throw new Error("todo: compareDecimal");
  }

  function compareDescending() {
    throw new Error("todo: compareDescending");
  }

  function compareFields() {
    throw new Error("todo: compareFields");
  }

  function printInt() {
    throw new Error("todo: printInt");
  }

  function printFloat() {
    throw new Error("todo: printFloat");
  }

  function printDecimal() {
    throw new Error("todo: printDecimal");
  }

  function printBool() {
    throw new Error("todo: printBool");
  }

  function printUnit() {
    throw new Error("todo: printUnit");
  }

  function printString() {
    throw new Error("todo: printString");
  }

  const numberInt = {};
  const numberFloat = {};
  const numberDecimal = {};

  Object.assign(runtime, {
    Decimal, Panic, panic,
    intAdd, intSubtract, intMultiply, intDivide, intModulo, intNegate, intPower, intAbs,
    decimal, decimalAdd, decimalSubtract, decimalMultiply, decimalDivide, decimalNegate,
    decimalCompare, decimalEquals, decimalRound, decimalFromInt,
    equals, hash,
    compareInt, compareFloat, compareString, compareDecimal, compareDescending, compareFields,
    printInt, printFloat, printDecimal, printBool, printUnit, printString,
    numberInt, numberFloat, numberDecimal,
  });
}
