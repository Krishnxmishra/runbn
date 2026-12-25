/**
 * Models write maths in several styles. This turns them all into the $$…$$ form that remark-math
 * reads, leaving code alone and prices ("$5 to $10") as they are.
 */
export function normaliseMath(text: string): string {
  return text
    .split(/(```[\s\S]*?(?:```|$)|`[^`\n]*`)/)
    .map((part, i) => {
      if (i % 2) return part;
      return part
        .replace(/\\\[([\s\S]+?)\\\]/g, (_, body: string) => `\n$$\n${body.trim()}\n$$\n`)
        .replace(/\\\(([\s\S]+?)\\\)/g, (_, body: string) => `$$${body.trim()}$$`)
        .replace(/(?<![\\$\w])\$(?![\s$])([^$\n]*?[^\s$\\])\$(?![\d$])/g, (_, body: string) => `$$${body}$$`);
    })
    .join("");
}

/**
 * Markdown joins lines that follow each other. In letters, addresses and signatures rely on them,
 * so documents keep them apart. Two spaces at the end of a line mean "new line".
 */
export function keepLines(markdown: string): string {
  const lines = markdown.split("\n");
  // Headings, lists, quotes, tables, formulas, code marks and rules have their own layout.
  const plain = (line?: string) => !!line?.trim() && !/^\s*(#{1,6}\s|[-*+]\s|\d+[.)]\s|>|\||\$\$|```|~~~|[-=*_]{3,}\s*$)/.test(line) && !/^(\t| {4})/.test(line);
  let closed = true;
  return lines
    .map((line, i) => {
      if (/^\s*(```|~~~|\$\$\s*$)/.test(line)) closed = !closed;
      return closed && plain(line) && plain(lines[i + 1]) && !(line.includes("|") && lines[i + 1].includes("|")) ? `${line.trimEnd()}  ` : line;
    })
    .join("\n");
}
