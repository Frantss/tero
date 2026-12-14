import { StreamLanguage } from "@codemirror/language";

const KEYWORDS = new Set([
  "abort", "effect", "fn", "from", "handler", "import", "let", "match", "needs", "provide", "type", "when",
]);
const ATOMS = new Set(["true", "false"]);

function tokenInString(stream, state) {
  while (!stream.eol()) {
    const character = stream.next();
    if (character === "\\") {
      stream.next();
    } else if (character === "{") {
      stream.backUp(1);
      if (stream.current().length === 0) {
        stream.next();
        stream.eatWhile(/[^}"]/);
        stream.eat("}");
        return "variableName.special";
      }
      return "string";
    } else if (character === '"') {
      state.inString = false;
      return "string";
    }
  }
  return "string";
}

export const tero = StreamLanguage.define({
  name: "tero",
  startState: () => ({ inString: false }),
  token(stream, state) {
    if (state.inString) return tokenInString(stream, state);
    if (stream.eatSpace()) return null;
    if (stream.match("//")) {
      stream.skipToEnd();
      return "comment";
    }
    if (stream.eat('"')) {
      state.inString = true;
      return tokenInString(stream, state);
    }
    if (stream.match(/^\d+/)) return "number";
    if (stream.match(/^(->|=>|\|>|==|<=|>=|\.\.)/)) return "operator";
    const word = stream.match(/^[A-Za-z_][A-Za-z0-9_]*/);
    if (word) {
      const text = word[0];
      if (KEYWORDS.has(text)) return "keyword";
      if (ATOMS.has(text)) return "atom";
      if (/^[A-Z]/.test(text)) return "typeName";
      if (stream.peek() === "(") return "function(variableName)";
      return "variableName";
    }
    stream.next();
    return null;
  },
  languageData: { commentTokens: { line: "//" } },
});