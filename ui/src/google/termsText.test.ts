import { describe, expect, it } from "vitest";
import { paragraphsOf, termsParagraphs, type TermsNode } from "./termsText";

describe("termsParagraphs", () => {
  it("shows content without HTML markup exactly as sent, angle brackets and entities included", () => {
    expect(termsParagraphs("Terms <v2> apply\n  indented &amp; kept  \n\n \nNext <paragraph>\n")).toEqual([
      ["Terms <v2> apply", "  indented &amp; kept  "],
      ["Next <paragraph>"],
    ]);
  });

  it("reads paragraphs, list items and <br> from markup and collapses source whitespace", () => {
    const html = "<h2>Terms</h2><p>By continuing\n  you agree.</p><p>One<br>Two</p><ul><li>A</li><li>B</li></ul>";
    expect(termsParagraphs(html)).toEqual([["Terms"], ["By continuing you agree."], ["One", "Two"], ["A"], ["B"]]);
  });

  it("decodes entities in markup as text, never as markup", () => {
    expect(termsParagraphs("<p>&lt;b&gt;bold&lt;/b&gt; &amp; more</p>")).toEqual([["<b>bold</b> & more"]]);
  });

  it("keeps the text of hidden, template, noscript and svg content, and drops only script and style", () => {
    const html = [
      "<p>Visible</p>",
      "<p hidden>Hidden clause</p>",
      "<template><p>Template clause</p></template>",
      "<noscript><p>Noscript clause</p></noscript>",
      "<p>Badge: <svg><text>Svg clause</text></svg></p>",
      "<p>Code: <script>stolen()</script><style>p { color: red }</style>none</p>",
    ].join("");

    expect(termsParagraphs(html)).toEqual([
      ["Visible"],
      ["Hidden clause"],
      ["Template clause"],
      ["Noscript clause"],
      ["Badge: Svg clause"],
      ["Code: none"],
    ]);
  });

  it("keeps https link addresses as text and drops other link targets", () => {
    const html =
      '<p>Read the <a href="https://play.google.com/about/play-terms/">Terms of Service</a>.</p>' +
      '<p><a href="javascript:stolen()">Click</a></p>';

    expect(termsParagraphs(html)).toEqual([
      ["Read the Terms of Service (https://play.google.com/about/play-terms/)."],
      ["Click"],
    ]);
  });

  it("returns no paragraphs when nothing visible remains", () => {
    expect(termsParagraphs("")).toEqual([]);
    expect(termsParagraphs(" \n\n ")).toEqual([]);
    expect(termsParagraphs("<p> </p><script>stolen()</script><style>p {}</style>")).toEqual([]);
  });

  it("walks 50,000 nested spans without overflowing the stack", () => {
    // jsdom builds deep trees in quadratic time (8,000 levels take seconds), so this tree is plain objects with the
    // node fields the walk reads.
    let node: TermsNode = { nodeType: 3, textContent: "Deep clause", childNodes: [] };
    for (let depth = 0; depth < 50_000; depth += 1) {
      node = { nodeType: 1, localName: "span", textContent: null, childNodes: [node] };
    }

    expect(paragraphsOf(node)).toEqual([["Deep clause"]]);
  });
});
