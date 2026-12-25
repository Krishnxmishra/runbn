import type { Cell } from "./api";

/** Splits CSV into rows. Accepts commas, semicolons or tabs, and formulas with commas in brackets. */
export function parseTable(source: string): string[][] {
  const first = source.trimStart().split("\n")[0];
  const count = (mark: string) => first.split(mark).length;
  const mark = ["\t", ";"].find((m) => count(m) > count(",")) ?? ",";
  const rows: string[][] = [];
  let row: string[] = [];
  let field = "";
  let quoted = false;
  let brackets = 0;
  const endField = () => {
    row.push(field.trim());
    field = "";
    brackets = 0;
  };
  const endRow = () => {
    endField();
    if (row.some(Boolean)) rows.push(row);
    row = [];
  };
  for (let i = 0; i < source.length; i++) {
    const c = source[i];
    if (quoted) {
      if (c !== '"') field += c;
      else if (source[i + 1] === '"') field += source[++i];
      else quoted = false;
    } else if (c === '"' && !field.trim()) {
      quoted = true;
      field = "";
    } else if (c === "\n") endRow();
    else if (c === mark && !(brackets > 0 && field.trimStart().startsWith("="))) endField();
    else {
      if (c === "(") brackets++;
      if (c === ")") brackets--;
      field += c;
    }
  }
  endRow();
  return rows;
}

const NUMBER = /^(-?)([$€£¥₹]?)(-?)((?:\d{1,3}(?:,\d{3})+|\d+)(?:\.(\d+))?)\s?([%€]?)$/;

function plainCell(text: string): Cell {
  const date = /^(\d{4})-(\d\d)-(\d\d)$/.exec(text);
  if (date) {
    const time = Date.UTC(+date[1], +date[2] - 1, +date[3]);
    // Excel counts days from the end of 1899.
    if (+date[1] > 1900 && new Date(time).toISOString().startsWith(text)) return { type: "number", value: time / 864e5 + 25569, format: "yyyy-mm-dd" };
  }
  const found = NUMBER.exec(text);
  if (!found) return { type: "text", value: text };
  const [, minus, before, minusToo, digits, decimals, after] = found;
  const bare = digits.replaceAll(",", "");
  // Phone numbers and codes such as 007 aren't amounts.
  if (/^0\d/.test(bare) || bare.length > 15) return { type: "text", value: text };
  const value = Number(bare) * (minus || minusToo ? -1 : 1);
  const places = decimals ? `.${"0".repeat(decimals.length)}` : "";
  if (after === "%") return { type: "number", value: value / 100, format: `0${places}%` };
  if (before) return { type: "number", value, format: `"${before}"#,##0${places}` };
  if (after) return { type: "number", value, format: `#,##0${places} "${after}"` };
  return { type: "number", value, format: digits.includes(",") ? `#,##0${places}` : undefined };
}

const FUNCTIONS: Record<string, (values: number[]) => number> = {
  SUM: (v) => v.reduce((a, b) => a + b, 0),
  AVERAGE: (v) => v.reduce((a, b) => a + b, 0) / v.length,
  MIN: (v) => Math.min(...v),
  MAX: (v) => Math.max(...v),
  COUNT: (v) => v.length,
  PRODUCT: (v) => v.reduce((a, b) => a * b, 1),
  ABS: ([v]) => Math.abs(v),
  ROUND: ([v, places = 0]) => Math.round((v + Number.EPSILON) * 10 ** places) / 10 ** places,
};

/**
 * Turns text into cells. A formula only counts if it can be worked out here: the result is needed
 * for the preview, and it keeps formulas that reach the internet out of the file.
 */
export function toCells(rows: string[][]): Cell[][] {
  const done = new Map<string, Cell>();
  const busy = new Set<string>();

  const at = (row: number, column: number): Cell => {
    const key = `${row}:${column}`;
    const known = done.get(key);
    if (known) return known;
    if (busy.has(key)) throw new Error("circular");
    busy.add(key);
    let text = rows[row]?.[column] ?? "";
    let cell = plainCell(text);
    // Small models sometimes write $SUM(B2:B5). If it can't be worked out, it stays as it was.
    if (/^\$[A-Za-z]/.test(text)) text = `=${/^\$[A-Za-z]{1,2}\$?\d/.test(text) ? text : text.slice(1)}`;
    if (text.startsWith("=")) {
      try {
        const { value, format } = work(text.slice(1));
        if (Number.isFinite(value)) cell = { type: "formula", formula: text.toUpperCase(), value, format };
      } catch {
        // Shown as it was written.
      }
    }
    busy.delete(key);
    done.set(key, cell);
    return cell;
  };

  const work = (formula: string) => {
    const tokens = formula.match(/\$?[A-Za-z]{1,2}\$?\d+|[A-Za-z]+|\d+(?:\.\d+)?|\S/g) ?? [];
    let i = 0;
    let format: string | undefined;
    const take = (token: string) => tokens[i] === token && !!++i;
    const need = (token: string) => {
      if (!take(token)) throw new Error("unexpected");
    };
    const place = (token = "") => {
      const found = /^\$?([A-Za-z]{1,2})\$?(\d+)$/.exec(token);
      if (!found) throw new Error("not a cell");
      const column = [...found[1].toUpperCase()].reduce((n, c) => n * 26 + c.charCodeAt(0) - 64, 0) - 1;
      return { row: +found[2] - 1, column };
    };
    const read = (row: number, column: number) => {
      const cell = at(row, column);
      if (cell.type === "text") return undefined;
      format ??= cell.format;
      return cell.value;
    };
    const list = (): number[] => {
      const values: number[] = [];
      do {
        if (tokens[i + 1] === ":") {
          const from = place(tokens[i]);
          const to = place(tokens[i + 2]);
          i += 3;
          if (to.row >= rows.length + 1000) throw new Error("too large");
          for (let r = from.row; r <= to.row; r++) for (let c = from.column; c <= to.column; c++) values.push(...[read(r, c)].filter((v) => v !== undefined));
        } else values.push(sum());
      } while (take(","));
      return values;
    };
    const single = (): number => {
      const token = tokens[i];
      if (take("-")) return -single();
      if (take("+")) return single();
      if (take("(")) {
        const value = sum();
        need(")");
        return value;
      }
      i++;
      if (/^\d/.test(token ?? "")) return Number(token) / (take("%") ? 100 : 1);
      const call = FUNCTIONS[(token ?? "").toUpperCase()];
      if (call && take("(")) {
        const values = list();
        need(")");
        return call(values);
      }
      const { row, column } = place(token);
      const value = read(row, column);
      if (value === undefined && rows[row]?.[column]) throw new Error("not a number");
      return value ?? 0;
    };
    const power = (): number => {
      const base = single();
      return take("^") ? base ** power() : base;
    };
    const product = () => {
      let value = power();
      for (;;) {
        if (take("*")) value *= power();
        else if (take("/")) {
          // Dollars divided by dollars are a plain share.
          const before = format;
          format = undefined;
          value /= power();
          format = format ? undefined : before;
        }
        else return value;
      }
    };
    const sum = (): number => {
      let value = product();
      for (;;) {
        if (take("+")) value += product();
        else if (take("-")) value -= product();
        else return value;
      }
    };
    const value = sum();
    if (i !== tokens.length) throw new Error("unexpected");
    return { value, format };
  };

  return rows.map((row, r) => row.map((_, c) => at(r, c)));
}

/** A cell as Excel would show it. */
export function shown(cell: Cell): string {
  if (cell.type === "text") return cell.value;
  const { value, format = "" } = cell;
  if (format === "yyyy-mm-dd") return new Date((value - 25569) * 864e5).toISOString().slice(0, 10);
  const places = /\.(0+)/.exec(format)?.[1].length ?? (format ? 0 : undefined);
  const number = (n: number) =>
    n.toLocaleString("en-US", { useGrouping: format.includes(","), minimumFractionDigits: places, maximumFractionDigits: places ?? 6 });
  if (format.endsWith("%")) return `${number(value * 100)}%`;
  const [before, after] = format.split(/#,##0(?:\.0+)?/).map((part) => part.replaceAll('"', ""));
  return `${value < 0 ? "-" : ""}${before ?? ""}${number(Math.abs(value))}${after ?? ""}`;
}
