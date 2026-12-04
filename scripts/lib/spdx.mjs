// A small evaluator for SPDX license expressions, used by the JS license check (ADR-0009).
// Grammar: expression = and ("OR" and)*; and = term ("AND" term)*; term = "(" expression ")" | id ["WITH" id].
// Operators are case-sensitive, as SPDX recommends. License identifiers are compared case-insensitively.

/**
 * @typedef {{ type: "license", id: string }
 *   | { type: "and", left: SpdxNode, right: SpdxNode }
 *   | { type: "or", left: SpdxNode, right: SpdxNode }} SpdxNode
 */

/**
 * @param {string} text
 * @returns {string[]}
 */
function tokenize(text) {
  return text.match(/\(|\)|[^\s()]+/g) ?? [];
}

/**
 * Parses an SPDX license expression. Throws on anything that is not a valid expression.
 * A `WITH` exception stays part of the identifier, for example "Apache-2.0 WITH LLVM-exception".
 * @param {string} text
 * @returns {SpdxNode}
 */
export function parseSpdx(text) {
  const tokens = tokenize(text);
  let position = 0;
  const peek = () => tokens[position];
  const next = () => tokens[position++];
  const isOperator = (/** @type {string | undefined} */ token) =>
    token === "AND" || token === "OR" || token === "WITH";

  /** @returns {SpdxNode} */
  function term() {
    const token = next();
    if (token === undefined) {
      throw new Error(`unexpected end of license expression "${text}"`);
    }
    if (token === "(") {
      const inner = expression();
      if (next() !== ")") {
        throw new Error(`missing ")" in license expression "${text}"`);
      }
      return inner;
    }
    if (token === ")" || isOperator(token)) {
      throw new Error(`unexpected "${token}" in license expression "${text}"`);
    }
    if (peek() === "WITH") {
      next();
      const exception = next();
      if (
        exception === undefined ||
        exception === "(" ||
        exception === ")" ||
        isOperator(exception)
      ) {
        throw new Error(`missing exception after WITH in license expression "${text}"`);
      }
      return { type: "license", id: `${token} WITH ${exception}` };
    }
    return { type: "license", id: token };
  }

  /** @returns {SpdxNode} */
  function and() {
    let node = term();
    while (peek() === "AND") {
      next();
      node = { type: "and", left: node, right: term() };
    }
    return node;
  }

  /** @returns {SpdxNode} */
  function expression() {
    let node = and();
    while (peek() === "OR") {
      next();
      node = { type: "or", left: node, right: and() };
    }
    return node;
  }

  const root = expression();
  if (position !== tokens.length) {
    throw new Error(`unexpected "${String(peek())}" in license expression "${text}"`);
  }
  return root;
}

/**
 * True when the expression can be satisfied with allowed licenses only:
 * one side of every OR, and both sides of every AND.
 * @param {string} expression
 * @param {Iterable<string>} allowed
 * @returns {boolean}
 */
export function isLicenseAllowed(expression, allowed) {
  const allowedIds = new Set([...allowed].map((id) => id.toLowerCase()));
  /** @param {SpdxNode} node @returns {boolean} */
  const evaluate = (node) => {
    switch (node.type) {
      case "license":
        return allowedIds.has(node.id.toLowerCase());
      case "and":
        return evaluate(node.left) && evaluate(node.right);
      case "or":
        return evaluate(node.left) || evaluate(node.right);
    }
  };
  return evaluate(parseSpdx(expression));
}
