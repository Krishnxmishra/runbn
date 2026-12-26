import {
  AlignmentType, BorderStyle, Document, ExternalHyperlink, Footer, HeadingLevel, LevelFormat, Math as Formula, MathFraction, MathRadical, MathRun,
  MathSubScript, MathSubSuperScript, MathSuperScript, Packer, PageNumber, Paragraph, Table, TableCell, TableRow, TextRun, WidthType,
  type IParagraphOptions, type IRunOptions, type MathComponent, type ParagraphChild,
} from "docx";
import katex from "katex";
import type { List, PhrasingContent, RootContent } from "mdast";
import { fromMarkdown } from "mdast-util-from-markdown";
import { gfmFromMarkdown } from "mdast-util-gfm";
import { mathFromMarkdown } from "mdast-util-math";
import { gfm } from "micromark-extension-gfm";
import { math } from "micromark-extension-math";
import { keepLines, normaliseMath } from "./math";

const HEADINGS = [HeadingLevel.HEADING_1, HeadingLevel.HEADING_2, HeadingLevel.HEADING_3, HeadingLevel.HEADING_4, HeadingLevel.HEADING_5, HeadingLevel.HEADING_6];
const LEVELS = [0, 1, 2, 3, 4, 5];
const indent = (level: number) => ({ paragraph: { indent: { left: 500 * (level + 1), hanging: 300 } } });

/** Builds a Word file with real headings, lists, tables and equations, so it can be edited as usual. */
export async function wordFile(markdown: string, title: string, letter: boolean): Promise<Uint8Array> {
  const tree = fromMarkdown(keepLines(normaliseMath(markdown)), {
    extensions: [gfm(), math({ singleDollarTextMath: false })],
    mdastExtensions: [gfmFromMarkdown(), mathFromMarkdown()],
  });
  // Every numbered list counts from its own start.
  const lists: { reference: string; start: number }[] = [];

  const blocks = (nodes: RootContent[], options: IParagraphOptions = {}): (Paragraph | Table)[] => nodes.flatMap((node) => block(node, options));

  const block = (node: RootContent, options: IParagraphOptions): (Paragraph | Table)[] => {
    switch (node.type) {
      case "heading":
        return [new Paragraph({ ...options, heading: HEADINGS[node.depth - 1], children: inline(node.children) })];
      case "paragraph":
        return [new Paragraph({ ...options, children: inline(node.children) })];
      case "list":
        return list(node, 0);
      case "blockquote":
        return blocks(node.children, { ...options, indent: { left: 400 }, border: { left: { style: BorderStyle.SINGLE, size: 18, color: "CFCFD6", space: 10 } } });
      case "code":
        return node.value.split("\n").map(
          (line, i, all) =>
            new Paragraph({
              ...options,
              spacing: { after: i === all.length - 1 ? 160 : 0 },
              shading: { fill: "F4F4F6" },
              children: [new TextRun({ text: line, font: "Consolas", size: 19 })],
            }),
        );
      case "math":
        return [new Paragraph({ ...options, alignment: AlignmentType.CENTER, children: [formula(node.value)] })];
      case "thematicBreak":
        return [new Paragraph({ border: { bottom: { style: BorderStyle.SINGLE, size: 6, color: "CFCFD6", space: 1 } } })];
      case "table":
        return [
          new Table({
            width: { size: 100, type: WidthType.PERCENTAGE },
            rows: node.children.map(
              (row, r) =>
                new TableRow({
                  tableHeader: r === 0,
                  cantSplit: true,
                  children: row.children.map(
                    (cell, c) =>
                      new TableCell({
                        shading: r === 0 ? { fill: "F4F4F6" } : undefined,
                        margins: { top: 60, bottom: 60, left: 110, right: 110 },
                        children: [new Paragraph({ spacing: { after: 0 }, alignment: node.align?.[c] ?? undefined, children: inline(cell.children, { bold: r === 0 }) })],
                      }),
                  ),
                }),
            ),
          }),
          new Paragraph({}),
        ];
      case "html":
        return [new Paragraph({ ...options, children: [new TextRun(node.value)] })];
      default:
        return "children" in node ? blocks(node.children as RootContent[], options) : [];
    }
  };

  const list = (node: List, depth: number): (Paragraph | Table)[] => {
    const level = Math.min(depth, LEVELS.length - 1);
    let numbering: IParagraphOptions = { bullet: { level } };
    if (node.ordered) {
      const reference = `list${lists.length}`;
      lists.push({ reference, start: node.start ?? 1 });
      numbering = { numbering: { reference, level } };
    }
    return node.children.flatMap((item) =>
      item.children.flatMap((child, i) => {
        if (child.type === "list") return list(child, depth + 1);
        const options = i === 0 ? { ...numbering, spacing: { after: 60 } } : { indent: { left: 500 * (level + 1) } };
        if (child.type === "paragraph" && item.checked != null && i === 0)
          return [new Paragraph({ ...options, children: [new TextRun(item.checked ? "☑ " : "☐ "), ...inline(child.children)] })];
        return block(child, options);
      }),
    );
  };

  const children = blocks(tree.children);
  const file = new Document({
    title,
    creator: "runbn",
    styles: {
      default: {
        document: { run: { font: "Calibri", size: 22 }, paragraph: { spacing: { after: 160, line: 276 } } },
        heading1: { run: { size: 36, bold: true, color: "1B1B1D" }, paragraph: { spacing: { before: 240, after: 120 }, keepNext: true } },
        heading2: { run: { size: 28, bold: true, color: "1B1B1D" }, paragraph: { spacing: { before: 240, after: 100 }, keepNext: true } },
        heading3: { run: { size: 24, bold: true, color: "1B1B1D" }, paragraph: { spacing: { before: 200, after: 80 }, keepNext: true } },
      },
    },
    numbering: {
      config: lists.map(({ reference, start }) => ({
        reference,
        levels: LEVELS.map((level) => ({ level, start, format: LevelFormat.DECIMAL, text: `%${level + 1}.`, alignment: AlignmentType.LEFT, style: indent(level) })),
      })),
    },
    sections: [
      {
        properties: { page: { size: letter ? { width: 12240, height: 15840 } : { width: 11906, height: 16838 } } },
        footers: {
          default: new Footer({ children: [new Paragraph({ alignment: AlignmentType.CENTER, children: [new TextRun({ children: [PageNumber.CURRENT], size: 18, color: "8A8A92" })] })] }),
        },
        children,
      },
    ],
  });
  return new Uint8Array(await (await Packer.toBlob(file)).arrayBuffer());
}

function inline(nodes: PhrasingContent[], style: IRunOptions = {}): ParagraphChild[] {
  return nodes.flatMap((node): ParagraphChild[] => {
    switch (node.type) {
      case "text":
        return [new TextRun({ ...style, text: node.value.replaceAll("\n", " ") })];
      case "strong":
        return inline(node.children, { ...style, bold: true });
      case "emphasis":
        return inline(node.children, { ...style, italics: true });
      case "delete":
        return inline(node.children, { ...style, strike: true });
      case "inlineCode":
        return [new TextRun({ ...style, text: node.value, font: "Consolas" })];
      case "break":
        return [new TextRun({ break: 1 })];
      case "inlineMath":
        return [formula(node.value)];
      case "link": {
        const safe = /^(https?:|mailto:)/i.test(node.url);
        const children = inline(node.children, safe ? { ...style, style: "Hyperlink" } : style);
        return safe ? [new ExternalHyperlink({ link: node.url, children })] : children;
      }
      case "html":
        return /^<br\s*\/?>$/i.test(node.value) ? [new TextRun({ break: 1 })] : [new TextRun({ ...style, text: node.value })];
      default:
        return "children" in node ? inline(node.children as PhrasingContent[], style) : [];
    }
  });
}

/** LaTeX as a Word equation. Anything unusual keeps its symbols, just laid out more simply. */
function formula(latex: string): ParagraphChild {
  try {
    const html = katex.renderToString(latex, { output: "mathml", throwOnError: true });
    const root = new DOMParser().parseFromString(html, "text/html").querySelector("math semantics > :first-child");
    if (root) return new Formula({ children: equation(root) });
  } catch {
    // Not valid LaTeX, so show what was written.
  }
  return new TextRun({ text: latex, font: "Cambria Math" });
}

function equation(node: Element): MathComponent[] {
  const parts = [...node.children];
  const part = (i: number) => (parts[i] ? equation(parts[i]) : []);
  switch (node.tagName.toLowerCase()) {
    case "mfrac":
      return [new MathFraction({ numerator: part(0), denominator: part(1) })];
    case "msup":
    case "mover":
      return [new MathSuperScript({ children: part(0), superScript: part(1) })];
    case "msub":
    case "munder":
      return [new MathSubScript({ children: part(0), subScript: part(1) })];
    case "msubsup":
    case "munderover":
      return [new MathSubSuperScript({ children: part(0), subScript: part(1), superScript: part(2) })];
    case "msqrt":
      return [new MathRadical({ children: parts.flatMap(equation) })];
    case "mroot":
      return [new MathRadical({ children: part(0), degree: part(1) })];
    case "annotation":
      return [];
    default:
      if (parts.length) return parts.flatMap(equation);
      return node.textContent ? [new MathRun(node.textContent)] : [];
  }
}
