// Finds every translatable text in the source, for the test that keeps the
// dictionaries complete. Only used by tests.

import ts from "typescript";

/**
 * Texts given to `t` and `plural`, plus those kept in lists and translated
 * where they are shown: `name: "…"`, `text: "…"` and the second half of `["id", "…"]`.
 */
export function textsIn(file: string, source: string): Set<string> {
  const found = new Set<string>();
  const tree = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);

  /** What an expression can evaluate to, following `a ? "x" : "y"`. */
  const results = (e: ts.Expression | undefined): void => {
    if (!e) return;
    if (ts.isStringLiteralLike(e)) found.add(e.text);
    else if (ts.isConditionalExpression(e)) {
      results(e.whenTrue);
      results(e.whenFalse);
    } else if (ts.isParenthesizedExpression(e)) results(e.expression);
  };
  const visit = (node: ts.Node): void => {
    if (ts.isCallExpression(node) && ts.isIdentifier(node.expression)) {
      if (node.expression.text === "t") results(node.arguments[0]);
      if (node.expression.text === "plural") node.arguments.slice(1).forEach(results);
    } else if (ts.isPropertyAssignment(node) && ["name", "text"].includes(node.name.getText())) {
      results(node.initializer);
    } else if (ts.isArrayLiteralExpression(node) && node.elements.length === 2 && node.elements.every(ts.isStringLiteral)) {
      results(node.elements[1]);
    }
    ts.forEachChild(node, visit);
  };
  visit(tree);
  return found;
}

/** Texts the backend sends in English for the interface to translate. */
export function backendTexts(source: string): Set<string> {
  // Tests at the end of a file hold sample data, not interface text.
  const code = source.split("#[cfg(test)]")[0]!;
  return new Set([...code.matchAll(/(?:\bdescription: |\blabel: |\btitle: |\bshelf\(|\n        \()"([^"]+)"/g)].map((m) => m[1]!));
}
