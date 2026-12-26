import ReactMarkdown from "react-markdown";
import { renderToStaticMarkup } from "react-dom/server";
import rehypeKatex from "rehype-katex";
import remarkGfm from "remark-gfm";
import remarkMath from "remark-math";
import { keepLines, normaliseMath } from "./math";
import { parseSlides, pieces } from "./slides";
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
  @page { @bottom-center { content: counter(page); font: 9pt "Segoe UI", sans-serif; color: #8a8a92; } }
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

const SLIDE_STYLE = `
  @page { size: 13.333in 7.5in; margin: 0; @bottom-center { content: none; } }
  body { background: #e4e4e8; }
  .slides { max-width: none; padding: 1.25rem; display: grid; gap: 1.25rem; }
  .slide { container-type: inline-size; }
  .slide > div { aspect-ratio: 16 / 9; box-sizing: border-box; background: #fff; padding: 5cqw 5.6cqw; overflow: hidden; position: relative; font-size: 1.9cqw; line-height: 1.45; border-radius: 4px; }
  .slide h2 { font-size: 3.1cqw; margin: 0 0 1.4cqw; }
  .slide h2::after { content: ""; display: block; width: 6.5cqw; height: .45cqw; background: #2563eb; margin-top: 1.1cqw; }
  .slide p, .slide ul { margin: 0 0 .9cqw; padding: 0; } .slide li { margin: 0 0 .8cqw 1.6cqw; } .slide li.inner { margin-left: 4cqw; list-style: circle; }
  .slide .crowded { font-size: 1.5cqw; } .slide table { font-size: 1.4cqw; }
  .slide .opening { background: #0c0c0d; color: #b9c6e6; border-left: 1.6cqw solid #2563eb; display: flex; flex-direction: column; justify-content: center; }
  .slide .opening h2 { color: #fff; font-size: 4.6cqw; line-height: 1.15; } .slide .opening h2::after { display: none; }
  .slide .count { position: absolute; right: 2.4cqw; bottom: 1.5cqw; font-size: 1.1cqw; color: #8a8a92; }
  .notes { font-size: 10pt; color: #55555c; margin: .5rem .25rem 0; }
  @media print { body { background: #fff; } .slides { display: block; padding: 0; } .slide { break-after: page; width: 13.333in; height: 7.5in; } .slide > div { border-radius: 0; height: 100%; } .notes { display: none; } }
`;

export function slidesPage(source: string): string {
  const inline = (text: string) =>
    pieces(text).map((part, i) => (part.bold ? <strong key={i}>{part.text}</strong> : part.italic ? <em key={i}>{part.text}</em> : part.text));
  const slides = parseSlides(source);
  return page(
    `<style>${SLIDE_STYLE}</style>${renderToStaticMarkup(
      <main className="slides">
        {slides.map((slide, i) => {
          const opening = i === 0 && !slide.table && slide.points.length <= 2;
          const [head = [], ...rows] = slide.table ?? [];
          return (
            <section key={i} className="slide">
              <div className={opening ? "opening" : undefined}>
                <h2>{inline(slide.title)}</h2>
                <ul className={slide.points.length > 6 || slide.points.reduce((n, p) => n + p.text.length, 0) > 420 ? "crowded" : undefined}>
                  {slide.points.map((point, n) =>
                    point.bullet && !opening ? (
                      <li key={n} className={point.level ? "inner" : undefined}>
                        {inline(point.text)}
                      </li>
                    ) : (
                      <p key={n}>{inline(point.text)}</p>
                    ),
                  )}
                </ul>
                {slide.table && (
                  <table>
                    <thead>
                      <tr>{head.map((cell, n) => <th key={n}>{inline(cell)}</th>)}</tr>
                    </thead>
                    <tbody>
                      {rows.map((row, r) => (
                        <tr key={r}>{row.map((cell, n) => <td key={n}>{inline(cell)}</td>)}</tr>
                      ))}
                    </tbody>
                  </table>
                )}
                {!opening && <span className="count">{i + 1}</span>}
              </div>
              {slide.notes && <p className="notes">Notes: {slide.notes}</p>}
            </section>
          );
        })}
      </main>,
    )}`,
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
