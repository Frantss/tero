const REQUIRED_FEATURES = new Uint8Array([
  0,97,115,109,1,0,0,0,
  1,9,2,96,0,0,96,0,2,127,127,
  3,3,2,0,1,
  4,4,1,112,0,1,
  5,3,1,0,1,
  6,9,1,127,0,65,1,65,2,106,11,
  10,38,2,
  29,0,65,0,192,26,67,0,0,0,0,252,0,26,
  65,0,65,0,65,0,252,10,0,0,208,112,26,18,0,11,
  6,0,65,0,65,0,11,
]);

export function requireWasmFeatures(): void {
  if (!WebAssembly.validate(REQUIRED_FEATURES)) {
    throw new Error("Tero needs WebAssembly tail calls and extended constant expressions (Chrome 112, Firefox 121, Safari 18.2 or newer)");
  }
}
