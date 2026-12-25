import ReactMarkdown from "react-markdown";
import { renderToStaticMarkup } from "react-dom/server";
import rehypeKatex from "rehype-katex";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import { keepLines, normaliseMath } from "./math";
import { parseTable, shown, toCells } from "./table";

const STYLE = `
  body { margin: 0; color: #1b1b1d; background: #fff; font: 11pt/1.55 "Segoe UI", sans-serif; overflow-wrap: anywhere; }
  main { max-width: 42rem; margin: 0 auto; padding: 3rem 2.5rem; }
  h1, h2, h3, h4 { line-height: 1.25; margin: 1.5em 0 .5em; break-after: avoid; }
  h1 { font-size: 20pt; } h2 { font-size: 15pt; } h3 { font-size: 12.5pt; }
  main > :first-child { margin-top: 0; }
  p, ul, ol, table, pre, blockquote { margin: 0 0 .8em; }
  ul, ol { padding-left: 1.6em; } li { margin: .2em 0; }
  a { color: #1d4ed8; }
  blockquote { border-left: 3px solid #cfcfd6; padding-left: 1em; color: #55555c; }
  code { font: .92em Consolas, monospace; } pre { background: #f4f4f6; padding: .8em 1em; white-space: pre-wrap; }
  hr { border: 0; border-top: 1px solid #cfcfd6; margin: 1.6em 0; }
  table { border-collapse: collapse; width: 100%; } tr { break-inside: avoid; }
  th, td { border: 1px solid #cfcfd6; padding: .4em .7em; text-align: left; vertical-align: top; } th { background: #f4f4f6; }
  .number { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
  .sheet { padding: 1.5rem; max-width: none; width: max-content; min-width: 100%; box-sizing: border-box; overflow-wrap: normal; }
  .sheet td, .sheet th { max-width: 24rem; } .sheet table { width: auto; min-width: 60%; }
  @media print { main { padding: 0; max-width: none; } }
`;

const page = (body: string) => `<!doctype html><meta charset="utf-8"><style>${STYLE}</style>${body}`;

/** A document as a page to preview or print. Contains no scripts and loads nothing. */
export function documentPage(markdown: string): string {
  return page(
    renderToStaticMarkup(
      <main>
        <ReactMarkdown
          remarkPlugins={[remarkGfm, [remarkMath, { singleDollarTextMath: false }]]}
          rehypePlugins={[[rehypeKatex, { throwOnError: false, output: "mathml" }]]}
          disallowedElements={["img"]}
        >
          {keepLines(normaliseMath(markdown))}
        </ReactMarkdown>
      </main>,
    ),
  );
}

export function tablePage(csv: string): string {
  const [head = [], ...rows] = toCells(parseTable(csv));
  return page(
    renderToStaticMarkup(
      <main className="sheet">
        <table>
          <thead>
            <tr>
              {head.map((cell, i) => (
                <th key={i}>{shown(cell)}</th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((row, r) => (
              <tr key={r}>
                {row.map((cell, c) => (
                  <td key={c} className={cell.type === "text" ? undefined : "number"} title={cell.type === "formula" ? cell.formula : undefined}>
                    {shown(cell)}
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </main>,
    ),
  );
}
