/**
 * Elements that make content HTML. Without one of them, text like `Terms <v2> apply` is plain text, and every
 * character of it is shown.
 */
const markup = [
  "a",
  "article",
  "b",
  "blockquote",
  "br",
  "center",
  "dd",
  "div",
  "dl",
  "dt",
  "em",
  "font",
  "footer",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "header",
  "hr",
  "i",
  "li",
  "main",
  "nav",
  "ol",
  "p",
  "pre",
  "script",
  "section",
  "small",
  "span",
  "strong",
  "style",
  "sub",
  "sup",
  "table",
  "tbody",
  "td",
  "th",
  "thead",
  "tr",
  "u",
  "ul",
].join(",");

/** Code, not terms. Every other element's text is shown, hidden or not, since the user accepts all of it. */
const code = new Set(["script", "style"]);

const blocks = new Set([
  "address",
  "article",
  "aside",
  "blockquote",
  "dd",
  "details",
  "div",
  "dl",
  "dt",
  "fieldset",
  "figcaption",
  "figure",
  "footer",
  "form",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "header",
  "hr",
  "li",
  "main",
  "nav",
  "ol",
  "p",
  "pre",
  "section",
  "summary",
  "table",
  "tr",
  "ul",
]);

const TEXT = 3;
const ELEMENT = 1;
const FRAGMENT = 11;

/** The fields of a DOM node the walk reads, so tests can build trees deeper than jsdom handles in reasonable time. */
export interface TermsNode {
  readonly nodeType: number;
  readonly textContent: string | null;
  readonly childNodes: ArrayLike<TermsNode>;
  readonly localName?: string;
  getAttribute?(name: string): string | null;
  /** A `<template>`'s children, which the parser keeps out of `childNodes`. */
  readonly content?: TermsNode;
}

/** A link's address as plain text, so the user sees where Google points without anything to click. */
function address(link: TermsNode): string | null {
  const href = (link.getAttribute?.("href") ?? "").trim();
  return /^https:\/\//i.test(href) && href !== link.textContent?.trim() ? ` (${href})` : null;
}

function group(text: string, collapse: boolean): string[][] {
  const paragraphs: string[][] = [];
  let current: string[] = [];
  for (const raw of text.split("\n")) {
    const line = collapse ? raw.replace(/\s+/g, " ").trim() : raw.replace(/\r$/, "");
    if (line.trim()) {
      current.push(line);
    } else if (current.length > 0) {
      paragraphs.push(current);
      current = [];
    }
  }
  if (current.length > 0) paragraphs.push(current);
  return paragraphs;
}

/**
 * The text of a parsed tree as paragraphs of lines. Iterative with its own stack, since Google's markup decides how
 * deep the tree is. A string on the stack is output that follows an element's children.
 */
export function paragraphsOf(root: TermsNode): string[][] {
  const out: string[] = [];
  const stack: (TermsNode | string)[] = [root];
  while (stack.length > 0) {
    const step = stack.pop()!;
    if (typeof step === "string") {
      out.push(step);
      continue;
    }
    if (step.nodeType === TEXT) {
      out.push((step.textContent ?? "").replace(/\s+/g, " "));
      continue;
    }
    if (step.nodeType !== ELEMENT && step.nodeType !== FRAGMENT) continue;
    const name = step.localName ?? "";
    if (code.has(name)) continue;
    if (name === "br") {
      out.push("\n");
      continue;
    }
    const block = blocks.has(name);
    if (block) {
      out.push("\n\n");
      stack.push("\n\n");
    }
    const link = name === "a" ? address(step) : null;
    if (link) stack.push(link);
    const children = name === "template" && step.content ? step.content.childNodes : step.childNodes;
    for (let at = children.length - 1; at >= 0; at -= 1) stack.push(children[at]!);
  }
  return group(out.join(""), true);
}

/**
 * Google's terms as paragraphs of lines of plain text. Content without HTML markup is shown exactly as sent. HTML is
 * parsed with `DOMParser`, whose document has no browsing context, so its scripts never run and its images and
 * styles never load; only strings leave this function, and nothing from that document reaches the page.
 */
export function termsParagraphs(content: string): string[][] {
  const doc = new DOMParser().parseFromString(content, "text/html");
  if (doc.querySelector(markup) === null) return group(content, false);
  return paragraphsOf(doc.documentElement);
}
